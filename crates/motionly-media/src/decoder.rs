use anyhow::Context;
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use windows::Win32::Media::MediaFoundation::{
    IMFMediaBuffer, IMFSample, IMFSourceReader, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_PD_DURATION, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READER_MEDIASOURCE, MF_VERSION, MFCreateAttributes, MFCreateMediaType,
    MFCreateSourceReaderFromURL, MFMediaType_Video, MFSTARTUP_FULL, MFStartup,
    MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToUInt64};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::HSTRING;

#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub width: u32,
    pub height: u32,
    pub duration_sec: f64,
    pub fps: f32,
    pub has_audio: bool,
}

#[derive(Debug, Clone)]
pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    pub pts_sec: f64,
    /// BGRA8 pixel data matching MFVideoFormat_RGB32 & wgpu::TextureFormat::Bgra8Unorm
    pub bgra: Arc<Vec<u8>>,
}

pub fn probe_video(path: &Path) -> anyhow::Result<MediaInfo> {
    let dec = VideoDecoder::open(path)?;
    Ok(dec.info.clone())
}

pub struct VideoDecoder {
    reader: IMFSourceReader,
    pub info: MediaInfo,
    last_pts_sec: f64,
    last_frame: Option<DecodedFrame>,
    eof: bool,
}

unsafe impl Send for VideoDecoder {}

impl VideoDecoder {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).context("MFStartup failed")?;

            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 2)?;
            let attrs = attrs.context("MFCreateAttributes None")?;
            let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
            let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);

            let url = HSTRING::from(path.as_os_str());
            let reader = MFCreateSourceReaderFromURL(&url, Some(&attrs))
                .with_context(|| format!("Failed to open video: {}", path.display()))?;

            // Check audio stream presence
            let has_audio = reader
                .GetCurrentMediaType(
                    windows::Win32::Media::MediaFoundation::MF_SOURCE_READER_FIRST_AUDIO_STREAM
                        .0 as u32,
                )
                .is_ok();

            // Request RGB32 (BGRA8) output
            let out_type = MFCreateMediaType()?;
            out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                None,
                &out_type,
            )?;

            let cur_type =
                reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)?;
            let size = cur_type.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or((1920 << 32) | 1080);
            let width = (size >> 32) as u32;
            let height = (size & 0xFFFF_FFFF) as u32;

            let fps_u64 = cur_type
                .GetUINT64(&MF_MT_FRAME_RATE)
                .unwrap_or((60 << 32) | 1);
            let fps_num = (fps_u64 >> 32) as f32;
            let fps_den = (fps_u64 & 0xFFFF_FFFF).max(1) as f32;
            let fps = (fps_num / fps_den).clamp(1.0, 240.0);

            // Query duration via MF_PD_DURATION (GUID)
            let duration_sec = query_duration_sec(&reader).unwrap_or(10.0);

            Ok(Self {
                reader,
                info: MediaInfo {
                    width: width.max(2),
                    height: height.max(2),
                    duration_sec: duration_sec.max(0.05),
                    fps,
                    has_audio,
                },
                last_pts_sec: -1.0,
                last_frame: None,
                eof: false,
            })
        }
    }

    pub fn decode_at(&mut self, target_sec: f64) -> anyhow::Result<DecodedFrame> {
        let target_sec = target_sec.clamp(0.0, (self.info.duration_sec - 0.005).max(0.0));
        if self.eof && target_sec >= self.last_pts_sec && self.last_frame.is_some() {
            return Ok(self.last_frame.clone().unwrap());
        }
        let need_seek = self.last_pts_sec < 0.0
            || target_sec < self.last_pts_sec - 0.02
            || (target_sec - self.last_pts_sec) > 0.45
            || self.eof;

        if need_seek {
            self.seek_to(target_sec)?;
        }

        let mut best: Option<DecodedFrame> = None;
        for _ in 0..90 {
            match self.read_next_frame()? {
                Some(frame) => {
                    let pts = frame.pts_sec;
                    self.last_frame = Some(frame.clone());
                    best = Some(frame);
                    if pts + (0.5 / self.info.fps as f64) >= target_sec {
                        break;
                    }
                }
                None => {
                    self.eof = true;
                    break;
                }
            }
        }

        best.or_else(|| self.last_frame.clone())
            .context("No video frame decoded at timestamp")
    }

    fn seek_to(&mut self, time_sec: f64) -> anyhow::Result<()> {
        // Seek slightly before target so keyframe + sequential decode lands accurately
        let seek_sec = (time_sec - 0.02).max(0.0);
        let pos_100ns = (seek_sec * 10_000_000.0) as i64;
        unsafe {
            let var = PROPVARIANT::from(pos_100ns);
            self.reader
                .SetCurrentPosition(&windows::core::GUID::zeroed(), &var)?;
        }
        self.eof = false;
        self.last_pts_sec = -1.0;
        Ok(())
    }

    fn read_next_frame(&mut self) -> anyhow::Result<Option<DecodedFrame>> {
        unsafe {
            loop {
                let mut stream_idx = 0u32;
                let mut flags = 0u32;
                let mut timestamp_100ns = 0i64;
                let mut sample: Option<IMFSample> = None;

                self.reader.ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    Some(&mut stream_idx),
                    Some(&mut flags),
                    Some(&mut timestamp_100ns),
                    Some(&mut sample),
                )?;

                // MF_SOURCE_READERF_ENDOFSTREAM = 0x2
                if (flags & 0x2) != 0 {
                    return Ok(None);
                }

                let Some(sample) = sample else {
                    continue;
                };

                let buffer: IMFMediaBuffer = sample.ConvertToContiguousBuffer()?;
                let mut ptr: *mut u8 = std::ptr::null_mut();
                let mut cur_len = 0u32;
                buffer.Lock(&mut ptr, None, Some(&mut cur_len))?;

                let w = self.info.width;
                let h = self.info.height;
                let expected = (w * h * 4) as usize;
                let mut bgra = vec![0u8; expected];
                let copy_len = expected.min(cur_len as usize);
                if !ptr.is_null() && copy_len > 0 {
                    std::ptr::copy_nonoverlapping(ptr, bgra.as_mut_ptr(), copy_len);
                }
                buffer.Unlock()?;

                // Force alpha=255 for opaque RGB32 sources
                for px in bgra.chunks_exact_mut(4) {
                    px[3] = 255;
                }

                let pts_sec = (timestamp_100ns as f64) / 10_000_000.0;
                self.last_pts_sec = pts_sec;

                return Ok(Some(DecodedFrame {
                    width: w,
                    height: h,
                    pts_sec,
                    bgra: Arc::new(bgra),
                }));
            }
        }
    }
}

unsafe fn query_duration_sec(reader: &IMFSourceReader) -> Option<f64> {
    let prop = unsafe {
        reader
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()?
    };
    let val_100ns = unsafe { PropVariantToUInt64(&prop).ok()? };
    if val_100ns > 0 {
        Some(val_100ns as f64 / 10_000_000.0)
    } else {
        None
    }
}

#[derive(Hash, PartialEq, Eq, Clone)]
struct FrameKey {
    path: PathBuf,
    bucket_ms: i64,
}

/// Manages open VideoDecoders + an LRU cache for responsive timeline scrubbing & export.
pub struct VideoFrameCache {
    decoders: Mutex<HashMap<PathBuf, VideoDecoder>>,
    frames: Mutex<HashMap<FrameKey, DecodedFrame>>,
    order: Mutex<VecDeque<FrameKey>>,
    max_frames: usize,
}

impl VideoFrameCache {
    pub fn new(max_frames: usize) -> Self {
        Self {
            decoders: Mutex::new(HashMap::new()),
            frames: Mutex::new(HashMap::new()),
            order: Mutex::new(VecDeque::new()),
            max_frames: max_frames.max(8),
        }
    }

    pub fn get_frame(&self, path: &Path, time_sec: f64) -> anyhow::Result<DecodedFrame> {
        let bucket_ms = (time_sec.max(0.0) * 60.0).round() as i64;
        let key = FrameKey {
            path: path.to_path_buf(),
            bucket_ms,
        };

        if let Some(hit) = self.frames.lock().get(&key).cloned() {
            return Ok(hit);
        }

        let frame = {
            let mut decs = self.decoders.lock();
            if !decs.contains_key(path) {
                let dec = VideoDecoder::open(path)?;
                decs.insert(path.to_path_buf(), dec);
            }
            let dec = decs.get_mut(path).unwrap();
            dec.decode_at(time_sec)?
        };

        {
            let mut map = self.frames.lock();
            let mut ord = self.order.lock();
            if !map.contains_key(&key) {
                if ord.len() >= self.max_frames {
                    if let Some(old) = ord.pop_front() {
                        map.remove(&old);
                    }
                }
                ord.push_back(key.clone());
                map.insert(key, frame.clone());
            }
        }

        Ok(frame)
    }

    pub fn clear(&self) {
        self.frames.lock().clear();
        self.order.lock().clear();
        self.decoders.lock().clear();
    }
}
