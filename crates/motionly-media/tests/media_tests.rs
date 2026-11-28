use hound::{SampleFormat, WavSpec, WavWriter};
use motionly_capture::encoder::MfVideoEncoder;
use motionly_core::{
    AudioClip, EncoderPreference, ExportSettings, FpsPreset, MotionlyProject, ResolutionPreset,
    TextAnimation, TextOverlay, TextTheme, VideoClip, ZoomKeyframe,
};
use motionly_media::{
    AudioAssetCache, ExportProgress, GpuCompositor, load_audio_file, probe_video, run_export,
};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[test]
fn test_full_gpu_compositor_and_mp4_export_pipeline() {
    let dir = std::env::temp_dir().join("motionly_media_e2e");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 1. Create synthetic 1.0s input MP4 (640x360 @ 30fps)
    let src_mp4 = dir.join("input.mp4");
    let w = 640u32;
    let h = 360u32;
    let fps = 30u32;
    let enc = MfVideoEncoder::new(&src_mp4, w, h, w, h, fps, 6, EncoderPreference::Auto, None)
        .expect("Encoder init");
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let dur_100ns = 10_000_000i64 / fps as i64;
    for f in 0..30 {
        for px in bgra.chunks_exact_mut(4) {
            px[0] = 40;
            px[1] = 100;
            px[2] = ((f * 8) % 255) as u8;
            px[3] = 255;
        }
        enc.write_bgra_bytes(&bgra, w, h, f as i64 * dur_100ns, dur_100ns)
            .unwrap();
    }
    enc.finalize().unwrap();

    // 2. Create synthetic 1.0s WAV audio
    let src_wav = dir.join("audio.wav");
    {
        let spec = WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut wr = WavWriter::create(&src_wav, spec).unwrap();
        for i in 0..48_000 {
            let s = ((i as f32 * 440.0 * 2.0 * std::f32::consts::PI / 48_000.0).sin() * 8000.0) as i16;
            wr.write_sample(s).unwrap();
            wr.write_sample(s).unwrap();
        }
        wr.finalize().unwrap();
    }

    // 3. Build project with Zoom, Text Overlay, Effects, and Audio Fade
    let info = probe_video(&src_mp4).expect("Probe video");
    assert_eq!(info.width, 640);
    assert_eq!(info.height, 360);
    assert!(
        (info.duration_sec - 1.0).abs() < 0.25,
        "Expected ~1.0s duration, got {}",
        info.duration_sec
    );

    let loaded_audio = load_audio_file(&src_wav).expect("Load wav");
    assert!(!loaded_audio.peaks.is_empty());

    let mut proj = MotionlyProject::default();
    proj.canvas_width = 640;
    proj.canvas_height = 360;
    proj.fps = 30;

    let mut vclip = VideoClip::new("Clip 1", src_mp4.clone(), 640, 360, info.duration_sec, 0.0);
    vclip.effects.vignette = 0.25;
    vclip.effects.contrast = 1.1;
    proj.timeline.video_tracks[0].clips.push(vclip);

    let mut aclip = AudioClip::new(
        "Tone",
        src_wav.clone(),
        loaded_audio.duration_sec,
        0.0,
        loaded_audio.peaks.clone(),
    );
    aclip.fade_in_sec = 0.2;
    aclip.fade_out_sec = 0.2;
    proj.timeline.audio_tracks[0].clips.push(aclip);

    proj.timeline
        .zoom_keyframes
        .push(ZoomKeyframe::new(0.1, 0.8, 1.6, 0.4, 0.4));

    let mut txt = TextOverlay::new("Motionly Render Test", 0.0, 0.9, false);
    txt.theme = TextTheme::Glass;
    txt.animation = TextAnimation::PopScale;
    proj.timeline.text_overlays.push(txt);

    let mut comp = GpuCompositor::new_headless().expect("Headless wgpu compositor");
    let target = comp.create_render_target(640, 360);
    let fcache = motionly_media::VideoFrameCache::new(8);
    let eval = motionly_core::evaluate_timeline(&proj, 0.3);
    comp.render_frame(&eval, &fcache, &target, 640, 360, proj.background_color);
    let pixels = comp.readback_bgra(&target, 640, 360);
    assert_eq!(pixels.len(), 640 * 360 * 4);

    // 4. Export full MP4 with H.264 + AAC
    let export_mp4 = dir.join("exported.mp4");
    let exp_settings = ExportSettings {
        output_path: export_mp4.to_string_lossy().into_owned(),
        resolution: ResolutionPreset::Custom(640, 360),
        fps: FpsPreset::Fps30,
        bitrate_mbps: 6,
        hardware_encode: true,
        audio_bitrate_kbps: 128,
        include_click_ripples: true,
    };

    let progress = Arc::new(Mutex::new(ExportProgress::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    let audio_cache = Arc::new(AudioAssetCache::new());

    run_export(&proj, &exp_settings, &audio_cache, &progress, &cancel).expect("Export MP4");
    let out_info = probe_video(&export_mp4).expect("Probe exported MP4");
    assert_eq!(out_info.width, 640);
    assert_eq!(out_info.height, 360);
    assert!(out_info.has_audio, "Exported MP4 should include AAC audio stream");

    let _ = std::fs::remove_dir_all(&dir);
}
