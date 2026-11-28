use crate::project::MotionlyProject;
use crate::timeline::{TextAnimation, TextOverlay, TransitionKind, VideoClip};
use crate::zoom::{CameraState, evaluate_camera};

#[derive(Debug, Clone)]
pub struct EvaluatedVideoLayer {
    pub clip: VideoClip,
    pub source_time_sec: f64,
    pub effective_opacity: f32,
    pub slide_offset: [f32; 2],
    pub wipe_progress: f32,
    pub transition_scale: f32,
}

#[derive(Debug, Clone)]
pub struct EvaluatedTextOverlay {
    pub overlay: TextOverlay,
    pub progress: f32,
    pub opacity: f32,
    pub scale: f32,
    pub offset_y: f32,
    pub visible_chars: usize,
}

#[derive(Debug, Clone)]
pub struct EvaluatedFrame {
    pub time_sec: f64,
    pub camera: CameraState,
    pub video_layers: Vec<EvaluatedVideoLayer>,
    pub text_overlays: Vec<EvaluatedTextOverlay>,
    pub active_ripples: Vec<(f32, f32, f32)>,
}

pub fn evaluate_timeline(project: &MotionlyProject, time_sec: f64) -> EvaluatedFrame {
    let camera = evaluate_camera(
        time_sec,
        &project.timeline.zoom_keyframes,
        &project.mouse_track,
        &project.auto_zoom,
    );

    let mut video_layers = Vec::new();
    for track in &project.timeline.video_tracks {
        if !track.visible {
            continue;
        }
        for clip in &track.clips {
            if let Some(src_t) = clip.source_time_at(time_sec) {
                let dur = clip.timeline_duration();
                let elapsed = time_sec - clip.timeline_start_sec;
                let remaining = clip.timeline_end() - time_sec;

                let mut opacity = clip.transform.opacity.clamp(0.0, 1.0);
                let mut slide_offset = [0.0f32, 0.0f32];
                let mut wipe_progress = 1.0f32;
                let mut transition_scale = 1.0f32;

                // Apply transition_in
                if clip.transition_in.kind != TransitionKind::None
                    && clip.transition_in.duration_sec > 0.01
                    && elapsed < clip.transition_in.duration_sec
                {
                    let p = (elapsed / clip.transition_in.duration_sec).clamp(0.0, 1.0) as f32;
                    let ease = p * p * (3.0 - 2.0 * p);
                    match clip.transition_in.kind {
                        TransitionKind::None => {}
                        TransitionKind::Fade | TransitionKind::CrossDissolve => {
                            opacity *= ease;
                        }
                        TransitionKind::SlideLeft => {
                            slide_offset[0] += 1.0 - ease;
                        }
                        TransitionKind::SlideRight => {
                            slide_offset[0] -= 1.0 - ease;
                        }
                        TransitionKind::WipeLeft => {
                            wipe_progress = ease;
                        }
                        TransitionKind::ZoomIn => {
                            transition_scale *= 0.8 + 0.2 * ease;
                            opacity *= ease;
                        }
                    }
                }

                // Apply transition_out
                if clip.transition_out.kind != TransitionKind::None
                    && clip.transition_out.duration_sec > 0.01
                    && remaining < clip.transition_out.duration_sec
                    && dur > 0.05
                {
                    let p = (remaining / clip.transition_out.duration_sec).clamp(0.0, 1.0) as f32;
                    let ease = p * p * (3.0 - 2.0 * p);
                    match clip.transition_out.kind {
                        TransitionKind::None => {}
                        TransitionKind::Fade | TransitionKind::CrossDissolve => {
                            opacity *= ease;
                        }
                        TransitionKind::SlideLeft => {
                            slide_offset[0] -= 1.0 - ease;
                        }
                        TransitionKind::SlideRight => {
                            slide_offset[0] += 1.0 - ease;
                        }
                        TransitionKind::WipeLeft => {
                            wipe_progress = wipe_progress.min(ease);
                        }
                        TransitionKind::ZoomIn => {
                            transition_scale *= 1.0 + 0.2 * (1.0 - ease);
                            opacity *= ease;
                        }
                    }
                }

                video_layers.push(EvaluatedVideoLayer {
                    clip: clip.clone(),
                    source_time_sec: src_t,
                    effective_opacity: opacity,
                    slide_offset,
                    wipe_progress,
                    transition_scale,
                });
            }
        }
    }

    let mut text_overlays = Vec::new();
    for ov in &project.timeline.text_overlays {
        if time_sec >= ov.start_sec && time_sec <= ov.end_sec() {
            let elapsed = time_sec - ov.start_sec;
            let remaining = ov.end_sec() - time_sec;
            let progress = (elapsed / ov.duration_sec.max(0.01)).clamp(0.0, 1.0) as f32;

            let fade_dur = (ov.duration_sec * 0.2).min(0.28).max(0.05);
            let in_p = (elapsed / fade_dur).clamp(0.0, 1.0) as f32;
            let out_p = (remaining / fade_dur).clamp(0.0, 1.0) as f32;

            let (opacity, scale, offset_y, visible_chars) = match ov.animation {
                TextAnimation::None => (1.0, 1.0, 0.0, ov.text.chars().count()),
                TextAnimation::FadeInOut => (in_p.min(out_p), 1.0, 0.0, ov.text.chars().count()),
                TextAnimation::PopScale => {
                    let s = if in_p < 1.0 {
                        0.75 + 0.25 * (1.0 - (1.0 - in_p).powi(3))
                    } else {
                        1.0
                    };
                    (in_p.min(out_p), s, 0.0, ov.text.chars().count())
                }
                TextAnimation::SlideUp => {
                    let y = (1.0 - in_p).powi(2) * 0.04;
                    (in_p.min(out_p), 1.0, y, ov.text.chars().count())
                }
                TextAnimation::Typewriter => {
                    let total = ov.text.chars().count();
                    let typed = ((progress * 1.45).clamp(0.0, 1.0) * total as f32).ceil() as usize;
                    (out_p, 1.0, 0.0, typed.min(total))
                }
                TextAnimation::Bounce => {
                    let b = if in_p < 1.0 {
                        let s = 1.0 + (in_p * std::f32::consts::PI).sin() * 0.16;
                        s
                    } else {
                        1.0
                    };
                    (in_p.min(out_p), b, 0.0, ov.text.chars().count())
                }
            };

            text_overlays.push(EvaluatedTextOverlay {
                overlay: ov.clone(),
                progress,
                opacity,
                scale,
                offset_y,
                visible_chars,
            });
        }
    }

    let active_ripples = if project.auto_zoom.show_click_ripples {
        project.mouse_track.active_ripples(time_sec, 0.45)
    } else {
        Vec::new()
    };

    EvaluatedFrame {
        time_sec,
        camera,
        video_layers,
        text_overlays,
        active_ripples,
    }
}
