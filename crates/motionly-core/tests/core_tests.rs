#[cfg(test)]
mod tests {
    use motionly_core::*;
    use std::path::PathBuf;

    #[test]
    fn test_auto_zoom_and_camera_clamping() {
        let mut mouse = MouseTrack::default();
        for i in 0..120 {
            let t = i as f64 * 0.05;
            mouse.samples.push(MouseSample {
                time_sec: t,
                x: 0.95,
                y: 0.95,
                left_down: false,
                right_down: false,
            });
        }
        mouse.clicks.push(MouseClickEvent {
            time_sec: 1.5,
            x: 0.95,
            y: 0.95,
            button: MouseButton::Left,
        });

        let cfg = AutoZoomConfig {
            enabled: true,
            zoom_level: 2.0,
            ..Default::default()
        };
        let kfs = generate_auto_zoom_keyframes(&mouse, &cfg, 6.0);
        assert_eq!(kfs.len(), 1);
        let cam = evaluate_camera(2.0, &kfs, &mouse, &cfg);
        assert!(cam.zoom > 1.8);
        // With zoom=2.0, half-span=0.25 so center_x/y must clamp <= 0.75
        assert!(cam.center_x <= 0.75 + 1e-4);
        assert!(cam.center_y <= 0.75 + 1e-4);
    }

    #[test]
    fn test_timeline_split_merge_and_history() {
        let mut proj = MotionlyProject::default();
        let clip = VideoClip::new(
            "rec.mp4",
            PathBuf::from("rec.mp4"),
            1920,
            1080,
            10.0,
            0.0,
        );
        let cid = clip.id;
        proj.timeline.video_tracks[0].clips.push(clip);

        let mut hist = CommandHistory::new(50);
        hist.push("Split clip", proj.timeline.clone());
        let (left, right) = proj.timeline.split_video_clip(cid, 4.0).expect("split ok");
        assert_eq!(proj.timeline.video_tracks[0].clips.len(), 2);
        assert!((proj.timeline.video_tracks[0].clips[0].timeline_duration() - 4.0).abs() < 1e-4);
        assert!((proj.timeline.video_tracks[0].clips[1].timeline_duration() - 6.0).abs() < 1e-4);

        // Merge back
        assert!(proj.timeline.merge_video_clip_with_next(left));
        assert_eq!(proj.timeline.video_tracks[0].clips.len(), 1);
        assert!((proj.timeline.video_tracks[0].clips[0].timeline_duration() - 10.0).abs() < 1e-4);
        let _ = right;

        // Undo
        let (_, prev) = hist.undo(proj.timeline.clone()).unwrap();
        assert_eq!(prev.video_tracks[0].clips.len(), 1);
    }

    #[test]
    fn test_srt_import_and_eval() {
        let mut proj = MotionlyProject::default();
        let srt = "1\n00:00:01,000 --> 00:00:03,500\nHello Motionly\n\n2\n00:00:04,000 --> 00:00:06,000\nSecond Line\n";
        let n = proj.timeline.import_srt(srt);
        assert_eq!(n, 2);
        let eval = evaluate_timeline(&proj, 2.0);
        assert_eq!(eval.text_overlays.len(), 1);
        assert_eq!(eval.text_overlays[0].overlay.text, "Hello Motionly");
    }
}
