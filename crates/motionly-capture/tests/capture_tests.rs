use motionly_capture::d3d11::D3D11Context;
use motionly_capture::encoder::MfVideoEncoder;
use motionly_capture::{
    enumerate_audio_devices, enumerate_monitors, enumerate_windows, start_recording,
};
use motionly_core::{CaptureSourceKind, EncoderPreference, FpsPreset, RecordingSettings, ResolutionPreset};

#[test]
fn test_device_enumeration() {
    let monitors = enumerate_monitors();
    assert!(!monitors.is_empty(), "Expected at least one monitor");
    let _windows = enumerate_windows();
    let _sys = enumerate_audio_devices(true);
    let _mic = enumerate_audio_devices(false);
}

#[test]
fn test_mf_encoder_writes_valid_mp4() {
    let dir = std::env::temp_dir().join("motionly_cap_test");
    let _ = std::fs::create_dir_all(&dir);
    let out_mp4 = dir.join("synth_test.mp4");
    let _ = std::fs::remove_file(&out_mp4);

    let d3d = D3D11Context::new().ok();
    let w = 640u32;
    let h = 360u32;
    let fps = 30u32;
    let enc = MfVideoEncoder::new(
        &out_mp4,
        w,
        h,
        w,
        h,
        fps,
        8,
        EncoderPreference::Auto,
        d3d.as_ref(),
    )
    .expect("Create MfVideoEncoder");

    let mut frame = vec![0u8; (w * h * 4) as usize];
    let dur_100ns = 10_000_000i64 / fps as i64;
    for i in 0..30 {
        for px in frame.chunks_exact_mut(4) {
            px[0] = ((i * 8) % 255) as u8;
            px[1] = 120;
            px[2] = 200;
            px[3] = 255;
        }
        enc.write_bgra_bytes(&frame, w, h, i as i64 * dur_100ns, dur_100ns)
            .expect("Write frame");
    }
    enc.finalize().expect("Finalize MP4");

    let meta = std::fs::metadata(&out_mp4).expect("MP4 created");
    assert!(meta.len() > 2048, "MP4 should be non-trivial size");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_live_wgc_monitor_recording_60fps() {
    let monitors = enumerate_monitors();
    let primary = monitors
        .into_iter()
        .find(|m| matches!(m.kind, CaptureSourceKind::Monitor { is_primary: true, .. }))
        .expect("Primary monitor");

    let dir = std::env::temp_dir().join("motionly_live_wgc_test");
    let _ = std::fs::remove_dir_all(&dir);

    let settings = RecordingSettings {
        resolution: ResolutionPreset::P1080,
        fps: FpsPreset::Fps60,
        bitrate_mbps: 16,
        encoder: EncoderPreference::Auto,
        capture_cursor: true,
        record_system_audio: false,
        record_mic_audio: false,
        output_dir: dir.to_string_lossy().into_owned(),
        ..Default::default()
    };

    let handle = start_recording(primary.kind, settings).expect("Start WGC recording");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        if handle.stats().frames_encoded >= 12 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let res = handle.stop().expect("Stop WGC recording");

    let meta = std::fs::metadata(&res.video_path).expect("Recorded video.mp4 exists");
    assert!(meta.len() > 4096, "Recorded MP4 should be > 4KB, got {}", meta.len());
    assert!(res.duration_sec >= 0.1, "Recorded duration should be >= 0.1s, got {}", res.duration_sec);
    // Mouse samples are captured whenever an interactive desktop cursor is accessible
    let mut pt = windows::Win32::Foundation::POINT::default();
    if unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt) }.is_ok() {
        assert!(
            !res.mouse_track.samples.is_empty(),
            "Expected mouse samples during recording"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
