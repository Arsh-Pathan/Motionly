use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub struct AudioPlaybackEngine {
    playing: Arc<AtomicBool>,
    cursor_frame: Arc<AtomicUsize>,
    buffer_48k_stereo: Arc<Mutex<Vec<f32>>>,
    master_volume: Arc<Mutex<f32>>,
    _stream: Option<Stream>,
    device_sample_rate: u32,
}

impl AudioPlaybackEngine {
    pub fn new() -> Self {
        let playing = Arc::new(AtomicBool::new(false));
        let cursor_frame = Arc::new(AtomicUsize::new(0));
        let buffer_48k_stereo: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
        let master_volume = Arc::new(Mutex::new(1.0f32));

        let (stream, rate) = Self::build_stream(
            playing.clone(),
            cursor_frame.clone(),
            buffer_48k_stereo.clone(),
            master_volume.clone(),
        )
        .unwrap_or((None, 48_000));

        Self {
            playing,
            cursor_frame,
            buffer_48k_stereo,
            master_volume,
            _stream: stream,
            device_sample_rate: rate,
        }
    }

    fn build_stream(
        playing: Arc<AtomicBool>,
        cursor_frame: Arc<AtomicUsize>,
        buffer: Arc<Mutex<Vec<f32>>>,
        master_vol: Arc<Mutex<f32>>,
    ) -> anyhow::Result<(Option<Stream>, u32)> {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            return Ok((None, 48_000));
        };
        let config = device.default_output_config()?;
        let rate = config.sample_rate();
        let ch = config.channels() as usize;
        let fmt = config.sample_format();

        let err_fn = |err| tracing::warn!("Audio playback error: {err}");
        let stream_cfg = config.into();

        let stream = match fmt {
            SampleFormat::F32 => device.build_output_stream(
                stream_cfg,
                move |data: &mut [f32], _| {
                    fill_audio(data, ch, rate, &playing, &cursor_frame, &buffer, *master_vol.lock());
                },
                err_fn,
                None,
            )?,
            SampleFormat::I16 => device.build_output_stream(
                stream_cfg,
                move |data: &mut [i16], _| {
                    let mut tmp = vec![0.0f32; data.len()];
                    fill_audio(&mut tmp, ch, rate, &playing, &cursor_frame, &buffer, *master_vol.lock());
                    for (d, s) in data.iter_mut().zip(tmp.iter()) {
                        *d = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                },
                err_fn,
                None,
            )?,
            _ => return Ok((None, rate)),
        };

        let _ = stream.play();
        Ok((Some(stream), rate))
    }

    pub fn set_mix_buffer(&self, samples_48k_stereo: Vec<f32>) {
        *self.buffer_48k_stereo.lock() = samples_48k_stereo;
    }

    pub fn seek_sec(&self, time_sec: f64) {
        let frame = (time_sec.max(0.0) * 48_000.0).round() as usize;
        self.cursor_frame.store(frame, Ordering::Relaxed);
    }

    pub fn set_playing(&self, play: bool) {
        self.playing.store(play, Ordering::Relaxed);
    }

    pub fn set_volume(&self, vol: f32) {
        *self.master_volume.lock() = vol.clamp(0.0, 2.0);
    }

    pub fn device_rate(&self) -> u32 {
        self.device_sample_rate
    }
}

impl Default for AudioPlaybackEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn fill_audio(
    out: &mut [f32],
    out_ch: usize,
    out_rate: u32,
    playing: &AtomicBool,
    cursor_frame: &AtomicUsize,
    buffer: &Mutex<Vec<f32>>,
    vol: f32,
) {
    if !playing.load(Ordering::Relaxed) || out_ch == 0 {
        out.fill(0.0);
        return;
    }
    let buf = buffer.lock();
    let total_48k_frames = buf.len() / 2;
    if total_48k_frames == 0 {
        out.fill(0.0);
        return;
    }

    let out_frames = out.len() / out_ch;
    let step = 48_000.0 / out_rate.max(1) as f64;
    let start_f = cursor_frame.load(Ordering::Relaxed);

    for i in 0..out_frames {
        let f_pos = start_f as f64 + i as f64 * step;
        let idx = f_pos as usize;
        let (l, r) = if idx < total_48k_frames {
            (buf[idx * 2] * vol, buf[idx * 2 + 1] * vol)
        } else {
            (0.0, 0.0)
        };
        for c in 0..out_ch {
            out[i * out_ch + c] = if c % 2 == 0 { l } else { r };
        }
    }

    let advanced = (out_frames as f64 * step).round() as usize;
    cursor_frame.store(start_f + advanced, Ordering::Relaxed);
}
