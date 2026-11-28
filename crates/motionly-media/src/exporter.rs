use crate::audio_decode::{AudioAssetCache, TARGET_CHANNELS, TARGET_SAMPLE_RATE, mix_timeline_audio};
use crate::compositor::GpuCompositor;
use crate::decoder::VideoFrameCache;
use anyhow::Context;
use motionly_core::{ExportSettings, MotionlyProject, evaluate_timeline};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use windows::Win32::Media::MediaFoundation::{
    IMFSample, IMFSinkWriter, MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE,
    MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE,
    MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
    MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_VERSION, MFAudioFormat_AAC, MFAudioFormat_PCM,
    MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
    MFCreateSinkWriterFromURL, MFMediaType_Audio, MFMediaType_Video, MFSTARTUP_FULL, MFShutdown,
    MFStartup, MFVideoFormat_H264, MFVideoFormat_RGB32, MFVideoInterlace_Progressive,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::HSTRING;

#[derive(Debug, Clone, Default)]
pub struct ExportProgress {
    pub current_frame: u64,
    pub total_frames: u64,
    pub elapsed_sec: f64,
    pub export_fps: f32,
    pub done: bool,
    pub cancelled: bool,
    pub output_path: Option<PathBuf>,
    pub error: Option<String>,
}

pub struct ExportHandle {
    pub progress: Arc<Mutex<ExportProgress>>,
    pub cancel_flag: Arc<AtomicBool>,
}

fn pack_u64(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

pub fn start_export(
    project: MotionlyProject,
    settings: ExportSettings,
    audio_cache: Arc<AudioAssetCache>,
) -> ExportHandle {
    let progress = Arc::new(Mutex::new(ExportProgress::default()));
    let cancel_flag = Arc::new(AtomicBool::new(false));

    let prog_c = progress.clone();
    let cancel_c = cancel_flag.clone();

    std::thread::Builder::new()
        .name("motionly-exporter".into())
        .spawn(move || {
            if let Err(e) = run_export(&project, &settings, &audio_cache, &prog_c, &cancel_c) {
                let mut p = prog_c.lock();
                p.error = Some(format!("{e:#}"));
                p.done = true;
            }
        })
        .ok();

    ExportHandle {
        progress,
        cancel_flag,
    }
}

pub fn run_export(
    project: &MotionlyProject,
    settings: &ExportSettings,
    audio_cache: &AudioAssetCache,
    progress: &Arc<Mutex<ExportProgress>>,
    cancel: &Arc<AtomicBool>,
) -> anyhow::Result<PathBuf> {
    let total_dur = project.timeline.total_duration().max(0.1);
    let fps = settings.fps.as_u32();
    let total_frames = ((total_dur * fps as f64).ceil() as u64).max(1);
    let (out_w, out_h) = settings
        .resolution
        .dimensions(project.canvas_width, project.canvas_height);
    let out_path = PathBuf::from(&settings.output_path);
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    {
        let mut p = progress.lock();
        p.total_frames = total_frames;
        p.output_path = Some(out_path.clone());
    }

    let mut compositor = GpuCompositor::new_headless()?;
    let target = compositor.create_render_target(out_w, out_h);
    let frame_cache = VideoFrameCache::new(24);

    // Pre-mix timeline audio at 48kHz stereo
    let mixed_audio = mix_timeline_audio(&project.timeline, audio_cache, 0.0, total_dur);
    let has_audio = mixed_audio.iter().any(|&s| s.abs() > 1e-5);

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).context("MFStartup failed")?;

        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 2)?;
        let attrs = attrs.context("MFCreateAttributes None")?;
        let _ = attrs.SetUINT32(
            &MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
            if settings.hardware_encode { 1 } else { 0 },
        );

        let url = HSTRING::from(out_path.as_os_str());
        let writer: IMFSinkWriter = MFCreateSinkWriterFromURL(&url, None, Some(&attrs))
            .context("MFCreateSinkWriterFromURL failed for export")?;

        // Video stream (H.264)
        let v_out = MFCreateMediaType()?;
        v_out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        v_out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
        v_out.SetUINT32(&MF_MT_AVG_BITRATE, settings.bitrate_mbps.max(2) * 1_000_000)?;
        v_out.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        v_out.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(out_w, out_h))?;
        v_out.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1))?;
        v_out.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))?;
        let _ = v_out.SetUINT32(&MF_MT_MPEG2_PROFILE, 100);
        let v_stream = writer.AddStream(&v_out)?;

        let v_in = MFCreateMediaType()?;
        v_in.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        v_in.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        v_in.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        v_in.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(out_w, out_h))?;
        v_in.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1))?;
        v_in.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))?;
        let _ = v_in.SetUINT32(&MF_MT_DEFAULT_STRIDE, out_w * 4);
        writer.SetInputMediaType(v_stream, &v_in, None)?;

        // Audio stream (AAC 48kHz stereo)
        let a_stream = if has_audio {
            let a_out = MFCreateMediaType()?;
            a_out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            a_out.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            a_out.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, TARGET_SAMPLE_RATE)?;
            a_out.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, TARGET_CHANNELS as u32)?;
            a_out.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            a_out.SetUINT32(
                &MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                (settings.audio_bitrate_kbps.clamp(96, 320) * 1000) / 8,
            )?;

            if let Ok(stream_idx) = writer.AddStream(&a_out) {
                let a_in = MFCreateMediaType()?;
                a_in.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                a_in.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
                a_in.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, TARGET_SAMPLE_RATE)?;
                a_in.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, TARGET_CHANNELS as u32)?;
                a_in.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                if writer.SetInputMediaType(stream_idx, &a_in, None).is_ok() {
                    Some(stream_idx)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        writer.BeginWriting()?;
        let res = write_export_samples(
            project,
            settings,
            &writer,
            v_stream,
            a_stream,
            &mut compositor,
            &target,
            &frame_cache,
            &mixed_audio,
            out_w,
            out_h,
            fps,
            total_frames,
            progress,
            cancel,
        );
        if res.is_ok() && !cancel.load(Ordering::Relaxed) {
            writer.Finalize()?;
        }
        drop(writer);
        let _ = MFShutdown();
        res?;
    }

    progress.lock().done = true;
    Ok(out_path)
}

#[allow(clippy::too_many_arguments)]
unsafe fn write_export_samples(
    project: &MotionlyProject,
    settings: &ExportSettings,
    writer: &IMFSinkWriter,
    v_stream: u32,
    a_stream: Option<u32>,
    compositor: &mut GpuCompositor,
    target: &egui_wgpu::wgpu::Texture,
    frame_cache: &VideoFrameCache,
    mixed_audio: &[f32],
    out_w: u32,
    out_h: u32,
    fps: u32,
    total_frames: u64,
    progress: &Arc<Mutex<ExportProgress>>,
    cancel: &Arc<AtomicBool>,
) -> anyhow::Result<()> {
    let start = Instant::now();
    let frame_dur_100ns = 10_000_000i64 / fps as i64;
    let expected_bytes = (out_w * out_h * 4) as usize;

    for f_idx in 0..total_frames {
        if cancel.load(Ordering::Relaxed) {
            progress.lock().cancelled = true;
            return Ok(());
        }

        let t = f_idx as f64 / fps as f64;
        let mut eval = evaluate_timeline(project, t);
        if !settings.include_click_ripples {
            eval.active_ripples.clear();
        }

        compositor.render_frame(
            &eval,
            frame_cache,
            target,
            out_w,
            out_h,
            project.background_color,
        );
        let bgra = compositor.readback_bgra(target, out_w, out_h);

        unsafe {
            let buffer = MFCreateMemoryBuffer(expected_bytes as u32)?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            buffer.Lock(&mut ptr, None, None)?;
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), ptr, expected_bytes.min(bgra.len()));
            buffer.Unlock()?;
            buffer.SetCurrentLength(expected_bytes as u32)?;

            let sample: IMFSample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(f_idx as i64 * frame_dur_100ns)?;
            sample.SetSampleDuration(frame_dur_100ns)?;
            writer.WriteSample(v_stream, &sample)?;
        }

        let elapsed = start.elapsed().as_secs_f64();
        let mut p = progress.lock();
        p.current_frame = f_idx + 1;
        p.elapsed_sec = elapsed;
        p.export_fps = if elapsed > 0.05 {
            (f_idx + 1) as f32 / elapsed as f32
        } else {
            0.0
        };
    }

    if let Some(a_idx) = a_stream {
        let chunk_frames = 1024usize;
        let total_audio_frames = mixed_audio.len() / 2;
        let mut offset_f = 0usize;
        while offset_f < total_audio_frames {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let n = (total_audio_frames - offset_f).min(chunk_frames);
            let byte_len = (n * 4) as u32;
            unsafe {
                let buf = MFCreateMemoryBuffer(byte_len)?;
                let mut ptr: *mut u8 = std::ptr::null_mut();
                buf.Lock(&mut ptr, None, None)?;
                let out_i16 = std::slice::from_raw_parts_mut(ptr as *mut i16, n * 2);
                for i in 0..(n * 2) {
                    let s = mixed_audio[offset_f * 2 + i];
                    out_i16[i] = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                }
                buf.Unlock()?;
                buf.SetCurrentLength(byte_len)?;

                let sample: IMFSample = MFCreateSample()?;
                sample.AddBuffer(&buf)?;
                let ts_100ns = (offset_f as i64 * 10_000_000) / TARGET_SAMPLE_RATE as i64;
                let dur_100ns = (n as i64 * 10_000_000) / TARGET_SAMPLE_RATE as i64;
                sample.SetSampleTime(ts_100ns)?;
                sample.SetSampleDuration(dur_100ns)?;
                writer.WriteSample(a_idx, &sample)?;
            }
            offset_f += n;
        }
    }
    Ok(())
}
