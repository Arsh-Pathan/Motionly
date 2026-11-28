use anyhow::Context;
use hound::{SampleFormat, WavReader};
use motionly_core::Timeline;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use windows::Win32::Media::MediaFoundation::{
    IMFMediaBuffer, IMFSample, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_VERSION, MFAudioFormat_PCM, MFCreateMediaType,
    MFCreateSourceReaderFromURL, MFMediaType_Audio, MFSTARTUP_FULL, MFStartup,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::HSTRING;

pub const TARGET_SAMPLE_RATE: u32 = 48_000;
pub const TARGET_CHANNELS: u16 = 2;

#[derive(Debug, Clone)]
pub struct LoadedAudio {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved stereo f32 at 48kHz
    pub samples: Arc<Vec<f32>>,
    pub duration_sec: f64,
    pub peaks: Vec<f32>,
}

pub fn load_audio_file(path: &Path) -> anyhow::Result<LoadedAudio> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let (raw_samples, src_rate, src_ch) = if ext == "wav" {
        read_wav_f32(path)?
    } else {
        read_mf_audio_f32(path)?
    };

    let stereo_48k = normalize_to_48k_stereo(&raw_samples, src_rate, src_ch);
    let total_frames = stereo_48k.len() / 2;
    let duration_sec = total_frames as f64 / TARGET_SAMPLE_RATE as f64;
    let peaks = compute_waveform_peaks(&stereo_48k, 2, 240);

    Ok(LoadedAudio {
        sample_rate: TARGET_SAMPLE_RATE,
        channels: TARGET_CHANNELS,
        samples: Arc::new(stereo_48k),
        duration_sec: duration_sec.max(0.05),
        peaks,
    })
}

fn read_wav_f32(path: &Path) -> anyhow::Result<(Vec<f32>, u32, u16)> {
    let mut reader = WavReader::open(path).with_context(|| format!("Open WAV {}", path.display()))?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => reader.samples::<f32>().filter_map(Result::ok).collect(),
        SampleFormat::Int => {
            let max_val = ((1i64 << (spec.bits_per_sample.saturating_sub(1))) as f32).max(1.0);
            reader
                .samples::<i32>()
                .filter_map(Result::ok)
                .map(|s| (s as f32 / max_val).clamp(-1.0, 1.0))
                .collect()
        }
    };
    Ok((samples, spec.sample_rate, spec.channels))
}

fn read_mf_audio_f32(path: &Path) -> anyhow::Result<(Vec<f32>, u32, u16)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).context("MFStartup failed")?;

        let url = HSTRING::from(path.as_os_str());
        let reader = MFCreateSourceReaderFromURL(&url, None)
            .with_context(|| format!("Open audio {}", path.display()))?;

        let out_type = MFCreateMediaType()?;
        out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        out_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        out_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, TARGET_SAMPLE_RATE)?;
        out_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, TARGET_CHANNELS as u32)?;
        out_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;

        reader.SetCurrentMediaType(
            MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
            None,
            &out_type,
        )?;

        let mut samples = Vec::new();
        loop {
            let mut flags = 0u32;
            let mut sample: Option<IMFSample> = None;
            reader.ReadSample(
                MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                0,
                None,
                Some(&mut flags),
                None,
                Some(&mut sample),
            )?;
            if (flags & 0x2) != 0 {
                break;
            }
            let Some(sample) = sample else {
                continue;
            };
            let buf: IMFMediaBuffer = sample.ConvertToContiguousBuffer()?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let mut len = 0u32;
            buf.Lock(&mut ptr, None, Some(&mut len))?;
            if !ptr.is_null() && len >= 2 {
                let i16_slice = std::slice::from_raw_parts(ptr as *const i16, (len / 2) as usize);
                samples.extend(i16_slice.iter().map(|&s| s as f32 / 32768.0));
            }
            buf.Unlock()?;
        }
        Ok((samples, TARGET_SAMPLE_RATE, TARGET_CHANNELS))
    }
}

fn normalize_to_48k_stereo(samples: &[f32], src_rate: u32, src_ch: u16) -> Vec<f32> {
    if samples.is_empty() || src_ch == 0 || src_rate == 0 {
        return Vec::new();
    }
    let ch = src_ch as usize;
    let src_frames = samples.len() / ch;
    let ratio = TARGET_SAMPLE_RATE as f64 / src_rate as f64;
    let dst_frames = ((src_frames as f64) * ratio).round() as usize;
    let mut out = vec![0.0f32; dst_frames * 2];

    for i in 0..dst_frames {
        let src_pos = (i as f64 / ratio).min((src_frames.saturating_sub(1)) as f64);
        let i0 = src_pos.floor() as usize;
        let i1 = (i0 + 1).min(src_frames.saturating_sub(1));
        let frac = (src_pos - i0 as f64) as f32;

        let (l0, r0) = if ch == 1 {
            (samples[i0], samples[i0])
        } else {
            (samples[i0 * ch], samples[i0 * ch + 1])
        };
        let (l1, r1) = if ch == 1 {
            (samples[i1], samples[i1])
        } else {
            (samples[i1 * ch], samples[i1 * ch + 1])
        };

        out[i * 2] = l0 + (l1 - l0) * frac;
        out[i * 2 + 1] = r0 + (r1 - r0) * frac;
    }

    out
}

pub fn compute_waveform_peaks(samples: &[f32], channels: u16, num_buckets: usize) -> Vec<f32> {
    if samples.is_empty() || channels == 0 || num_buckets == 0 {
        return vec![0.0; num_buckets];
    }
    let ch = channels as usize;
    let total_frames = samples.len() / ch;
    if total_frames == 0 {
        return vec![0.0; num_buckets];
    }
    let mut peaks = vec![0.0f32; num_buckets];
    for b in 0..num_buckets {
        let start = b * total_frames / num_buckets;
        let end = ((b + 1) * total_frames / num_buckets).max(start + 1).min(total_frames);
        let mut peak = 0.0f32;
        let step = ((end - start) / 64).max(1);
        let mut f = start;
        while f < end {
            for c in 0..ch {
                peak = peak.max(samples[f * ch + c].abs());
            }
            f += step;
        }
        peaks[b] = peak.clamp(0.0, 1.0);
    }
    peaks
}

pub struct AudioAssetCache {
    assets: Mutex<HashMap<PathBuf, LoadedAudio>>,
}

impl AudioAssetCache {
    pub fn new() -> Self {
        Self {
            assets: Mutex::new(HashMap::new()),
        }
    }

    pub fn get_or_load(&self, path: &Path) -> anyhow::Result<LoadedAudio> {
        if let Some(hit) = self.assets.lock().get(path).cloned() {
            return Ok(hit);
        }
        let loaded = load_audio_file(path)?;
        self.assets.lock().insert(path.to_path_buf(), loaded.clone());
        Ok(loaded)
    }
}

impl Default for AudioAssetCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Mixes all active audio tracks over `[start_sec, start_sec + duration_sec)` into interleaved 48kHz stereo f32.
pub fn mix_timeline_audio(
    timeline: &Timeline,
    cache: &AudioAssetCache,
    start_sec: f64,
    duration_sec: f64,
) -> Vec<f32> {
    let total_frames = (duration_sec.max(0.0) * TARGET_SAMPLE_RATE as f64).round() as usize;
    let mut mix = vec![0.0f32; total_frames * 2];
    if total_frames == 0 {
        return mix;
    }

    let any_solo = timeline.audio_tracks.iter().any(|t| t.solo);

    for track in &timeline.audio_tracks {
        if track.muted || (any_solo && !track.solo) {
            continue;
        }
        let track_vol = track.volume.clamp(0.0, 2.0);
        if track_vol <= 0.001 {
            continue;
        }

        for clip in &track.clips {
            if clip.muted || clip.timeline_end() <= start_sec || clip.timeline_start_sec >= start_sec + duration_sec {
                continue;
            }
            let Ok(asset) = cache.get_or_load(&clip.source_path) else {
                continue;
            };
            let asset_frames = asset.samples.len() / 2;
            if asset_frames == 0 {
                continue;
            }

            let clip_start_f = (((clip.timeline_start_sec - start_sec).max(0.0)) * TARGET_SAMPLE_RATE as f64) as usize;
            let clip_end_f = (((clip.timeline_end() - start_sec).min(duration_sec)) * TARGET_SAMPLE_RATE as f64) as usize;

            for out_f in clip_start_f..clip_end_f.min(total_frames) {
                let t = start_sec + (out_f as f64 / TARGET_SAMPLE_RATE as f64);
                let gain = clip.gain_at(t) * track_vol;
                if gain <= 0.0001 {
                    continue;
                }
                let src_t = clip.source_in_sec
                    + (t - clip.timeline_start_sec) * (clip.speed.max(0.1) as f64);
                let src_idx = (src_t * TARGET_SAMPLE_RATE as f64) as usize;
                if src_idx < asset_frames {
                    mix[out_f * 2] += asset.samples[src_idx * 2] * gain;
                    mix[out_f * 2 + 1] += asset.samples[src_idx * 2 + 1] * gain;
                }
            }
        }
    }

    // Soft-clip limiter to prevent harsh digital distortion
    for s in &mut mix {
        *s = (*s).tanh();
    }
    mix
}
