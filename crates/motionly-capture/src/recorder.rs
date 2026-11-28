use crate::audio::{AudioLevelMeter, WasapiRecorder};
use crate::d3d11::D3D11Context;
use crate::encoder::MfVideoEncoder;
use crate::mouse::MouseTracker;
use crate::wgc::WgcSession;
use anyhow::Context;
use chrono::Local;
use motionly_core::{CaptureSourceKind, MouseTrack, RecordingSettings};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;

#[derive(Debug, Clone)]
pub struct CapturePreviewFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct RecorderStats {
    pub elapsed_sec: f64,
    pub frames_encoded: u64,
    pub dropped_frames: u64,
    pub current_fps: f32,
    pub using_hardware_encoder: bool,
    pub paused: bool,
    pub system_level: AudioLevelMeter,
    pub mic_level: AudioLevelMeter,
}

#[derive(Debug, Clone)]
pub struct RecordingResult {
    pub session_dir: PathBuf,
    pub video_path: PathBuf,
    pub system_audio_path: Option<PathBuf>,
    pub mic_audio_path: Option<PathBuf>,
    pub mouse_track: MouseTrack,
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub used_hardware_encoder: bool,
}

pub struct RecorderHandle {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    stats: Arc<Mutex<RecorderStats>>,
    latest_preview: Arc<Mutex<Option<CapturePreviewFrame>>>,
    sys_audio: Option<WasapiRecorder>,
    mic_audio: Option<WasapiRecorder>,
    mouse_tracker: Option<MouseTracker>,
    video_join: Option<JoinHandle<anyhow::Result<VideoThreadOut>>>,
    session_dir: PathBuf,
    output_dims: (u32, u32),
    fps: u32,
}

struct VideoThreadOut {
    video_path: PathBuf,
    duration_sec: f64,
    used_hw: bool,
}

pub fn start_recording(
    source: CaptureSourceKind,
    settings: RecordingSettings,
) -> anyhow::Result<RecorderHandle> {
    let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let base_dir = PathBuf::from(&settings.output_dir);
    let session_dir = base_dir.join(format!("Motionly_{stamp}"));
    std::fs::create_dir_all(&session_dir).context("Failed to create recording directory")?;

    let video_path = session_dir.join("video.mp4");
    let sys_wav_path = session_dir.join("system_audio.wav");
    let mic_wav_path = session_dir.join("mic_audio.wav");

    let (src_w, src_h) = match &source {
        CaptureSourceKind::Monitor { width, height, .. } => (*width, *height),
        CaptureSourceKind::Window { width, height, .. } => (*width, *height),
    };
    let (out_w, out_h) = settings.resolution.dimensions(src_w, src_h);
    let fps = settings.fps.as_u32();

    let stop_flag = Arc::new(AtomicBool::new(false));
    let paused_flag = Arc::new(AtomicBool::new(false));
    let stats = Arc::new(Mutex::new(RecorderStats::default()));
    let latest_preview = Arc::new(Mutex::new(None));

    let start_instant = Instant::now();

    let sys_audio = if settings.record_system_audio {
        match WasapiRecorder::start(
            sys_wav_path,
            settings.system_audio_device_id.clone(),
            true,
            paused_flag.clone(),
        ) {
            Ok(rec) => Some(rec),
            Err(e) => {
                tracing::warn!("System audio capture unavailable: {e:#}");
                None
            }
        }
    } else {
        None
    };

    let mic_audio = if settings.record_mic_audio {
        match WasapiRecorder::start(
            mic_wav_path,
            settings.mic_audio_device_id.clone(),
            false,
            paused_flag.clone(),
        ) {
            Ok(rec) => Some(rec),
            Err(e) => {
                tracing::warn!("Microphone capture unavailable: {e:#}");
                None
            }
        }
    } else {
        None
    };

    let mouse_tracker = Some(MouseTracker::start(
        source.clone(),
        start_instant,
        paused_flag.clone(),
    ));

    let stop_c = stop_flag.clone();
    let pause_c = paused_flag.clone();
    let stats_c = stats.clone();
    let preview_c = latest_preview.clone();
    let vpath_c = video_path.clone();

    let video_join = std::thread::Builder::new()
        .name("motionly-video-capture".into())
        .spawn(move || {
            video_capture_loop(
                source,
                settings,
                out_w,
                out_h,
                fps,
                vpath_c,
                start_instant,
                stop_c,
                pause_c,
                stats_c,
                preview_c,
            )
        })
        .context("Failed to spawn video capture thread")?;

    Ok(RecorderHandle {
        stop_flag,
        paused_flag,
        stats,
        latest_preview,
        sys_audio,
        mic_audio,
        mouse_tracker,
        video_join: Some(video_join),
        session_dir,
        output_dims: (out_w, out_h),
        fps,
    })
}

fn video_capture_loop(
    source: CaptureSourceKind,
    settings: RecordingSettings,
    out_w: u32,
    out_h: u32,
    fps: u32,
    video_path: PathBuf,
    start_instant: Instant,
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    stats: Arc<Mutex<RecorderStats>>,
    latest_preview: Arc<Mutex<Option<CapturePreviewFrame>>>,
) -> anyhow::Result<VideoThreadOut> {
    let d3d = D3D11Context::new()?;
    let mut wgc = WgcSession::start(&d3d, &source, settings.capture_cursor)?;

    let mut cur_in_w = wgc.width;
    let mut cur_in_h = wgc.height;

    let encoder = MfVideoEncoder::new(
        &video_path,
        cur_in_w,
        cur_in_h,
        out_w,
        out_h,
        fps,
        settings.bitrate_mbps,
        settings.encoder,
        Some(&d3d),
    )?;
    let using_hw = encoder.using_hardware;
    stats.lock().using_hardware_encoder = using_hw;

    let mut retained_gpu: ID3D11Texture2D = d3d.create_gpu_texture(cur_in_w, cur_in_h)?;
    let mut staging: ID3D11Texture2D = d3d.create_staging_texture(cur_in_w, cur_in_h)?;
    let mut bgra_buf = Vec::new();
    let mut has_frame = false;

    let frame_interval = Duration::from_secs_f64(1.0 / fps as f64);
    let frame_dur_100ns = (10_000_000i64) / (fps as i64);

    let mut frame_index: u64 = 0;
    let mut dropped_frames: u64 = 0;
    let mut active_elapsed = Duration::ZERO;
    let mut last_tick = Instant::now();
    let mut fps_window_start = Instant::now();
    let mut fps_window_frames = 0u64;
    let mut measured_fps = fps as f32;
    let mut next_preview_at = Instant::now();

    // Wait briefly for initial WGC frame
    let init_deadline = Instant::now() + Duration::from_millis(750);
    while Instant::now() < init_deadline && !stop_flag.load(Ordering::Relaxed) {
        if let Ok(Some((tex, w, h))) = wgc.try_get_latest_texture(&d3d) {
            if w == cur_in_w && h == cur_in_h {
                unsafe {
                    d3d.context.CopyResource(&retained_gpu, &tex);
                }
                has_frame = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }

    let mut next_frame_due = Instant::now();

    while !stop_flag.load(Ordering::Relaxed) {
        let now = Instant::now();
        let is_paused = paused_flag.load(Ordering::Relaxed);
        if is_paused {
            last_tick = now;
            next_frame_due = now + frame_interval;
            stats.lock().paused = true;
            std::thread::sleep(Duration::from_millis(16));
            continue;
        }
        active_elapsed += now.saturating_duration_since(last_tick);
        last_tick = now;

        if let Ok(Some((tex, w, h))) = wgc.try_get_latest_texture(&d3d) {
            if w != cur_in_w || h != cur_in_h {
                cur_in_w = w;
                cur_in_h = h;
                retained_gpu = d3d.create_gpu_texture(w, h)?;
                staging = d3d.create_staging_texture(w, h)?;
            }
            unsafe {
                d3d.context.CopyResource(&retained_gpu, &tex);
            }
            has_frame = true;
        }

        if has_frame {
            let ts_100ns = (frame_index as i64) * frame_dur_100ns;
            let write_res = if using_hw && cur_in_w == wgc.width && cur_in_h == wgc.height {
                encoder
                    .write_d3d11_texture(&retained_gpu, ts_100ns, frame_dur_100ns)
                    .or_else(|_| {
                        d3d.copy_texture_to_bgra(
                            &retained_gpu,
                            &staging,
                            cur_in_w,
                            cur_in_h,
                            &mut bgra_buf,
                        )?;
                        encoder.write_bgra_bytes(
                            &bgra_buf,
                            cur_in_w,
                            cur_in_h,
                            ts_100ns,
                            frame_dur_100ns,
                        )
                    })
            } else {
                d3d.copy_texture_to_bgra(
                    &retained_gpu,
                    &staging,
                    cur_in_w,
                    cur_in_h,
                    &mut bgra_buf,
                )?;
                encoder.write_bgra_bytes(
                    &bgra_buf,
                    cur_in_w,
                    cur_in_h,
                    ts_100ns,
                    frame_dur_100ns,
                )
            };

            if write_res.is_ok() {
                frame_index += 1;
                fps_window_frames += 1;
            } else {
                dropped_frames += 1;
            }

            // Downsampled preview frame ~10 Hz for live dashboard preview
            if now >= next_preview_at {
                next_preview_at = now + Duration::from_millis(100);
                if d3d
                    .copy_texture_to_bgra(&retained_gpu, &staging, cur_in_w, cur_in_h, &mut bgra_buf)
                    .is_ok()
                {
                    let prev = downsample_bgra_to_rgba(&bgra_buf, cur_in_w, cur_in_h, 960);
                    *latest_preview.lock() = Some(prev);
                }
            }
        }

        if fps_window_start.elapsed() >= Duration::from_millis(500) {
            let secs = fps_window_start.elapsed().as_secs_f32().max(0.01);
            measured_fps = fps_window_frames as f32 / secs;
            fps_window_frames = 0;
            fps_window_start = Instant::now();
        }

        {
            let mut st = stats.lock();
            st.elapsed_sec = active_elapsed.as_secs_f64();
            st.frames_encoded = frame_index;
            st.dropped_frames = dropped_frames;
            st.current_fps = measured_fps;
            st.paused = false;
        }

        next_frame_due += frame_interval;
        let sleep_now = Instant::now();
        if next_frame_due > sleep_now {
            let rem = next_frame_due - sleep_now;
            if rem > Duration::from_millis(2) {
                std::thread::sleep(rem - Duration::from_millis(1));
            }
            while Instant::now() < next_frame_due {
                std::hint::spin_loop();
            }
        } else {
            // Catch up without spiral of death
            if sleep_now - next_frame_due > frame_interval * 3 {
                next_frame_due = sleep_now;
            }
        }
    }

    encoder.finalize()?;
    let duration_sec = (frame_index as f64 / fps as f64).max(start_instant.elapsed().as_secs_f64().min(0.1));

    Ok(VideoThreadOut {
        video_path,
        duration_sec,
        used_hw: using_hw,
    })
}

fn downsample_bgra_to_rgba(bgra: &[u8], w: u32, h: u32, target_w: u32) -> CapturePreviewFrame {
    let dst_w = target_w.min(w).max(2);
    let dst_h = ((h as f32 * (dst_w as f32 / w.max(1) as f32)) as u32).max(2);
    let mut rgba = vec![0u8; (dst_w * dst_h * 4) as usize];
    for dy in 0..dst_h {
        let sy = (dy * h / dst_h).min(h - 1);
        for dx in 0..dst_w {
            let sx = (dx * w / dst_w).min(w - 1);
            let si = ((sy * w + sx) * 4) as usize;
            let di = ((dy * dst_w + dx) * 4) as usize;
            if si + 3 < bgra.len() {
                rgba[di] = bgra[si + 2];
                rgba[di + 1] = bgra[si + 1];
                rgba[di + 2] = bgra[si];
                rgba[di + 3] = 255;
            }
        }
    }
    CapturePreviewFrame {
        width: dst_w,
        height: dst_h,
        rgba,
    }
}

impl RecorderHandle {
    pub fn toggle_pause(&self) -> bool {
        let prev = self.paused_flag.load(Ordering::Relaxed);
        let next = !prev;
        self.paused_flag.store(next, Ordering::Relaxed);
        if let Some(s) = &self.sys_audio {
            s.set_paused(next);
        }
        if let Some(m) = &self.mic_audio {
            m.set_paused(next);
        }
        next
    }

    pub fn is_paused(&self) -> bool {
        self.paused_flag.load(Ordering::Relaxed)
    }

    pub fn stats(&self) -> RecorderStats {
        let mut st = self.stats.lock().clone();
        if let Some(s) = &self.sys_audio {
            st.system_level = s.current_level();
        }
        if let Some(m) = &self.mic_audio {
            st.mic_level = m.current_level();
        }
        st
    }

    pub fn latest_preview(&self) -> Option<CapturePreviewFrame> {
        self.latest_preview.lock().clone()
    }

    pub fn stop(mut self) -> anyhow::Result<RecordingResult> {
        self.stop_flag.store(true, Ordering::Relaxed);

        let sys_path = self.sys_audio.take().and_then(|s| s.stop().ok());
        let mic_path = self.mic_audio.take().and_then(|m| m.stop().ok());
        let mouse_track = self
            .mouse_tracker
            .take()
            .map(|m| m.stop())
            .unwrap_or_default();

        let video_out = match self.video_join.take() {
            Some(j) => match j.join() {
                Ok(res) => res?,
                Err(_) => anyhow::bail!("Video capture thread panicked"),
            },
            None => anyhow::bail!("Video capture already stopped"),
        };

        let track_json = serde_json::to_string_pretty(&mouse_track)?;
        let _ = std::fs::write(self.session_dir.join("mouse_track.json"), track_json);

        Ok(RecordingResult {
            session_dir: self.session_dir,
            video_path: video_out.video_path,
            system_audio_path: sys_path,
            mic_audio_path: mic_path,
            mouse_track,
            duration_sec: video_out.duration_sec,
            width: self.output_dims.0,
            height: self.output_dims.1,
            fps: self.fps,
            used_hardware_encoder: video_out.used_hw,
        })
    }
}

/// Lightweight ~4 FPS WGC preview sampler for the pre-recording Recorder stage.
pub struct SourcePreviewer {
    stop_flag: Arc<AtomicBool>,
    latest: Arc<Mutex<Option<CapturePreviewFrame>>>,
    source_id: String,
    join: Option<JoinHandle<()>>,
}

impl SourcePreviewer {
    pub fn start(source_id: String, source: CaptureSourceKind) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(None));
        let stop_c = stop_flag.clone();
        let latest_c = latest.clone();

        let join = std::thread::Builder::new()
            .name("motionly-src-preview".into())
            .spawn(move || {
                let Ok(d3d) = D3D11Context::new() else {
                    return;
                };
                let Ok(mut wgc) = WgcSession::start(&d3d, &source, true) else {
                    return;
                };
                let mut cur_w = wgc.width;
                let mut cur_h = wgc.height;
                let Ok(mut staging) = d3d.create_staging_texture(cur_w, cur_h) else {
                    return;
                };
                let mut bgra = Vec::new();

                while !stop_c.load(Ordering::Relaxed) {
                    if let Ok(Some((tex, w, h))) = wgc.try_get_latest_texture(&d3d) {
                        if w != cur_w || h != cur_h {
                            cur_w = w;
                            cur_h = h;
                            if let Ok(st) = d3d.create_staging_texture(w, h) {
                                staging = st;
                            } else {
                                break;
                            }
                        }
                        if d3d
                            .copy_texture_to_bgra(&tex, &staging, cur_w, cur_h, &mut bgra)
                            .is_ok()
                        {
                            let frame = downsample_bgra_to_rgba(&bgra, cur_w, cur_h, 960);
                            *latest_c.lock() = Some(frame);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(220));
                }
            })
            .ok();

        Self {
            stop_flag,
            latest,
            source_id,
            join,
        }
    }

    pub fn source_id(&self) -> &str {
        &self.source_id
    }

    pub fn latest(&self) -> Option<CapturePreviewFrame> {
        self.latest.lock().clone()
    }
}

impl Drop for SourcePreviewer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
