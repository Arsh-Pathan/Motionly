use anyhow::Context;
use hound::{SampleFormat, WavSpec, WavWriter};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE, IAudioCaptureClient,
    IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX,
    WAVE_FORMAT_PCM, eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::core::GUID;

const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

#[derive(Debug, Clone)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_loopback: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AudioLevelMeter {
    pub peak_left: f32,
    pub peak_right: f32,
}

pub fn enumerate_audio_devices(is_loopback: bool) -> Vec<AudioDeviceInfo> {
    let mut devices = Vec::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        {
            let flow = if is_loopback { eRender } else { eCapture };
            if let Ok(collection) = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) {
                let count = collection.GetCount().unwrap_or(0);
                for i in 0..count {
                    if let Ok(dev) = collection.Item(i) {
                        if let (Ok(id_pw), name) = (dev.GetId(), read_device_name(&dev)) {
                            let id = id_pw.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(id_pw.0 as *const _));
                            devices.push(AudioDeviceInfo {
                                id,
                                name,
                                is_loopback,
                            });
                        }
                    }
                }
            }
        }
        CoUninitialize();
    }
    devices
}

unsafe fn read_device_name(dev: &IMMDevice) -> String {
    if let Ok(store) = unsafe { dev.OpenPropertyStore(STGM_READ) } {
        if let Ok(prop) = unsafe { store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME) } {
            if let Ok(pwstr) = unsafe { PropVariantToStringAlloc(&prop) } {
                let s = unsafe { pwstr.to_string() }.unwrap_or_else(|_| "Audio Device".to_string());
                unsafe { CoTaskMemFree(Some(pwstr.0 as *const _)) };
                return s;
            }
        }
    }
    "Audio Device".to_string()
}

pub struct WasapiRecorder {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    level: Arc<Mutex<AudioLevelMeter>>,
    join: Option<JoinHandle<anyhow::Result<PathBuf>>>,
}

impl WasapiRecorder {
    pub fn start(
        output_wav: PathBuf,
        device_id: Option<String>,
        is_loopback: bool,
        paused_flag: Arc<AtomicBool>,
    ) -> anyhow::Result<Self> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let level = Arc::new(Mutex::new(AudioLevelMeter::default()));

        let stop_c = stop_flag.clone();
        let pause_c = paused_flag.clone();
        let level_c = level.clone();

        let join = std::thread::Builder::new()
            .name(if is_loopback {
                "motionly-wasapi-sys".into()
            } else {
                "motionly-wasapi-mic".into()
            })
            .spawn(move || {
                record_loop(&output_wav, device_id.as_deref(), is_loopback, stop_c, pause_c, level_c)
            })
            .context("Failed to spawn WASAPI audio thread")?;

        Ok(Self {
            stop_flag,
            paused_flag,
            level,
            join: Some(join),
        })
    }

    pub fn current_level(&self) -> AudioLevelMeter {
        self.level.lock().clone()
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused_flag.store(paused, Ordering::Relaxed);
    }

    pub fn stop(mut self) -> anyhow::Result<PathBuf> {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            match j.join() {
                Ok(res) => res,
                Err(_) => anyhow::bail!("WASAPI audio thread panicked"),
            }
        } else {
            anyhow::bail!("Audio recorder already stopped")
        }
    }
}

fn record_loop(
    output_wav: &Path,
    device_id: Option<&str>,
    is_loopback: bool,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    level: Arc<Mutex<AudioLevelMeter>>,
) -> anyhow::Result<PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .context("CoCreateInstance IMMDeviceEnumerator failed")?;

        let flow = if is_loopback { eRender } else { eCapture };
        let device: IMMDevice = if let Some(id) = device_id {
            let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
            enumerator
                .GetDevice(windows::core::PCWSTR(wide.as_ptr()))
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(flow, eConsole))?
        } else {
            enumerator
                .GetDefaultAudioEndpoint(flow, eConsole)
                .context("No default audio device found")?
        };

        let audio_client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;

        let sample_rate = 48_000u32;
        let channels = 2u16;
        let bits = 16u16;
        let block_align = channels * (bits / 8);
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * block_align as u32,
            nBlockAlign: block_align,
            wBitsPerSample: bits,
            cbSize: 0,
        };

        let mut flags =
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if is_loopback {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }

        // 100ms buffer in 100ns units
        let buffer_duration = 1_000_000i64;
        audio_client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                buffer_duration,
                0,
                &format,
                None,
            )
            .context("IAudioClient::Initialize failed")?;

        let capture_client: IAudioCaptureClient = audio_client.GetService()?;

        let spec = WavSpec {
            channels,
            sample_rate,
            bits_per_sample: bits,
            sample_format: SampleFormat::Int,
        };
        let mut writer = WavWriter::create(output_wav, spec)?;

        audio_client.Start()?;

        while !stop.load(Ordering::Relaxed) {
            let mut packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            if packet_len == 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            }

            while packet_len > 0 {
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut buf_flags = 0u32;

                if capture_client
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut buf_flags, None, None)
                    .is_ok()
                {
                    let is_silent = (buf_flags & 0x2) != 0; // AUDCLNT_BUFFERFLAGS_SILENT
                    let is_paused = paused.load(Ordering::Relaxed);

                    let mut peak_l = 0.0f32;
                    let mut peak_r = 0.0f32;

                    if !is_paused {
                        let sample_count = (num_frames * channels as u32) as usize;
                        if is_silent || data_ptr.is_null() {
                            for _ in 0..sample_count {
                                let _ = writer.write_sample(0i16);
                            }
                        } else {
                            let samples = std::slice::from_raw_parts(
                                data_ptr as *const i16,
                                sample_count,
                            );
                            for frame_idx in 0..num_frames as usize {
                                let l = samples[frame_idx * 2];
                                let r = samples[frame_idx * 2 + 1];
                                let _ = writer.write_sample(l);
                                let _ = writer.write_sample(r);
                                peak_l = peak_l.max((l as f32).abs() / 32768.0);
                                peak_r = peak_r.max((r as f32).abs() / 32768.0);
                            }
                        }
                    }

                    {
                        let mut lv = level.lock();
                        lv.peak_left = lv.peak_left * 0.65 + peak_l * 0.35;
                        lv.peak_right = lv.peak_right * 0.65 + peak_r * 0.35;
                    }

                    let _ = capture_client.ReleaseBuffer(num_frames);
                }

                packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            }
        }

        let _ = audio_client.Stop();
        writer.finalize()?;
        CoUninitialize();
    }

    Ok(output_wav.to_path_buf())
}
