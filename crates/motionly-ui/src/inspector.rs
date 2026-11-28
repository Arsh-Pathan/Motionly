use crate::theme::{BG_CARD, BG_ELEVATED, BORDER_SUBTLE, DANGER, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, accent_color};
use egui::{Color32, RichText, Stroke};
use motionly_core::{
    AccentTheme, EasingType, MotionlyProject, TextAnimation, TextTheme, TransitionKind,
    ZoomKeyframe, generate_auto_zoom_keyframes,
};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Clip,
    Effects,
    Zoom,
    Text,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineSelection {
    None,
    VideoClip(Uuid),
    AudioClip(Uuid),
    TextOverlay(Uuid),
    ZoomKeyframe(Uuid),
}

pub enum InspectorAction {
    None,
    PushUndo(String),
    SplitSelected,
    MergeSelected,
    DeleteSelected,
    AddTitle,
    AddSubtitle,
    ImportSrt,
    AddZoomKeyframe,
    AudioChanged,
}

pub fn render_inspector(
    ui: &mut egui::Ui,
    tab: &mut InspectorTab,
    selection: &mut TimelineSelection,
    project: &mut MotionlyProject,
    playhead_sec: f64,
    available_fonts: &[String],
    accent: AccentTheme,
) -> InspectorAction {
    let mut action = InspectorAction::None;
    let acc = accent_color(accent);

    egui::Frame::new()
        .fill(BG_ELEVATED)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(10.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_min_height(ui.available_height());

            // Tab Strip
            ui.horizontal_wrapped(|ui| {
                for (t, label) in [
                    (InspectorTab::Clip, "Clip"),
                    (InspectorTab::Effects, "Effects"),
                    (InspectorTab::Zoom, "Smart Zoom"),
                    (InspectorTab::Text, "Text"),
                    (InspectorTab::Audio, "Audio"),
                ] {
                    let selected = *tab == t;
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .size(12.0)
                            .color(if selected { Color32::WHITE } else { TEXT_SECONDARY }),
                    )
                    .fill(if selected { acc } else { BG_CARD });
                    if ui.add(btn).clicked() {
                        *tab = t;
                    }
                }
            });

            ui.separator();

            egui::ScrollArea::vertical().show(ui, |ui| {
                match *tab {
                    InspectorTab::Clip => {
                        action = render_clip_tab(ui, selection, project, acc);
                    }
                    InspectorTab::Effects => {
                        action = render_effects_tab(ui, selection, project);
                    }
                    InspectorTab::Zoom => {
                        action = render_zoom_tab(ui, selection, project, playhead_sec, acc);
                    }
                    InspectorTab::Text => {
                        action = render_text_tab(
                            ui,
                            selection,
                            project,
                            playhead_sec,
                            available_fonts,
                            acc,
                        );
                    }
                    InspectorTab::Audio => {
                        action = render_audio_tab(ui, selection, project);
                    }
                }
            });
        });

    action
}

fn active_video_clip_id(selection: &TimelineSelection, project: &MotionlyProject) -> Option<Uuid> {
    if let TimelineSelection::VideoClip(id) = selection {
        return Some(*id);
    }
    project
        .timeline
        .video_tracks
        .first()
        .and_then(|t| t.clips.first())
        .map(|c| c.id)
}

fn render_clip_tab(
    ui: &mut egui::Ui,
    selection: &TimelineSelection,
    project: &mut MotionlyProject,
    acc: Color32,
) -> InspectorAction {
    let mut action = InspectorAction::None;
    let Some(cid) = active_video_clip_id(selection, project) else {
        ui.label(RichText::new("Select a video clip on the timeline.").color(TEXT_MUTED));
        return action;
    };

    let snapshot = project.timeline.clone();
    let Some(clip) = project.timeline.find_video_clip_mut(cid) else {
        return action;
    };

    ui.label(RichText::new(&clip.name).strong().size(13.5).color(TEXT_PRIMARY));
    ui.label(
        RichText::new(format!(
            "{}×{} • Duration: {:.2}s",
            clip.source_width,
            clip.source_height,
            clip.timeline_duration()
        ))
        .size(11.5)
        .color(TEXT_MUTED),
    );
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        if ui.button("Split at Playhead").clicked() {
            action = InspectorAction::SplitSelected;
        }
        if ui.button("Merge Next").clicked() {
            action = InspectorAction::MergeSelected;
        }
        if ui
            .add(egui::Button::new(RichText::new("Delete").color(DANGER)))
            .clicked()
        {
            action = InspectorAction::DeleteSelected;
        }
    });

    ui.separator();
    ui.label(RichText::new("Trim & Speed").strong().color(TEXT_PRIMARY));
    let mut changed = false;

    let max_dur = clip.source_duration_sec.max(0.1);
    let mut in_s = clip.source_in_sec;
    let mut out_s = clip.source_out_sec;
    if ui
        .add(egui::Slider::new(&mut in_s, 0.0..=(out_s - 0.1).max(0.05)).text("Trim In (s)"))
        .changed()
    {
        clip.source_in_sec = in_s;
        changed = true;
    }
    if ui
        .add(egui::Slider::new(&mut out_s, (in_s + 0.1).min(max_dur)..=max_dur).text("Trim Out (s)"))
        .changed()
    {
        clip.source_out_sec = out_s;
        changed = true;
    }
    changed |= ui
        .add(egui::Slider::new(&mut clip.speed, 0.25..=4.0).text("Speed (x)"))
        .changed();

    ui.separator();
    ui.label(RichText::new("Crop").strong().color(TEXT_PRIMARY));
    changed |= ui.add(egui::Slider::new(&mut clip.crop.left, 0.0..=0.45).text("Left")).changed();
    changed |= ui.add(egui::Slider::new(&mut clip.crop.right, 0.0..=0.45).text("Right")).changed();
    changed |= ui.add(egui::Slider::new(&mut clip.crop.top, 0.0..=0.45).text("Top")).changed();
    changed |= ui.add(egui::Slider::new(&mut clip.crop.bottom, 0.0..=0.45).text("Bottom")).changed();
    if ui.button("Reset Crop").clicked() {
        clip.crop = Default::default();
        changed = true;
    }

    ui.separator();
    ui.label(RichText::new("Transform & Opacity").strong().color(TEXT_PRIMARY));
    changed |= ui
        .add(egui::Slider::new(&mut clip.transform.scale, 0.2..=3.0).text("Scale"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut clip.transform.offset_x, -0.8..=0.8).text("Pos X"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut clip.transform.offset_y, -0.8..=0.8).text("Pos Y"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut clip.transform.rotation_deg, -180.0..=180.0).text("Rotation°"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut clip.transform.opacity, 0.0..=1.0).text("Opacity"))
        .changed();

    ui.separator();
    ui.label(RichText::new("Transitions").strong().color(TEXT_PRIMARY));
    let kinds = [
        TransitionKind::None,
        TransitionKind::Fade,
        TransitionKind::CrossDissolve,
        TransitionKind::SlideLeft,
        TransitionKind::SlideRight,
        TransitionKind::WipeLeft,
        TransitionKind::ZoomIn,
    ];
    egui::ComboBox::from_label("Transition In")
        .selected_text(clip.transition_in.kind.label())
        .show_ui(ui, |ui| {
            for k in kinds {
                if ui
                    .selectable_value(&mut clip.transition_in.kind, k, k.label())
                    .changed()
                {
                    changed = true;
                }
            }
        });
    if clip.transition_in.kind != TransitionKind::None {
        changed |= ui
            .add(egui::Slider::new(&mut clip.transition_in.duration_sec, 0.1..=2.5).text("In Dur (s)"))
            .changed();
    }

    egui::ComboBox::from_label("Transition Out")
        .selected_text(clip.transition_out.kind.label())
        .show_ui(ui, |ui| {
            for k in kinds {
                if ui
                    .selectable_value(&mut clip.transition_out.kind, k, k.label())
                    .changed()
                {
                    changed = true;
                }
            }
        });
    if clip.transition_out.kind != TransitionKind::None {
        changed |= ui
            .add(egui::Slider::new(&mut clip.transition_out.duration_sec, 0.1..=2.5).text("Out Dur (s)"))
            .changed();
    }

    if changed && matches!(action, InspectorAction::None) {
        let _ = acc;
        // Undo snapshot on discrete or start of change
        let _ = snapshot;
    }
    action
}

fn render_effects_tab(
    ui: &mut egui::Ui,
    selection: &TimelineSelection,
    project: &mut MotionlyProject,
) -> InspectorAction {
    let Some(cid) = active_video_clip_id(selection, project) else {
        ui.label(RichText::new("Select a video clip to apply effects.").color(TEXT_MUTED));
        return InspectorAction::None;
    };
    let Some(clip) = project.timeline.find_video_clip_mut(cid) else {
        return InspectorAction::None;
    };

    ui.label(RichText::new("Color & Visual FX").strong().color(TEXT_PRIMARY));
    let fx = &mut clip.effects;
    ui.add(egui::Slider::new(&mut fx.brightness, -0.5..=0.5).text("Brightness"));
    ui.add(egui::Slider::new(&mut fx.contrast, 0.3..=2.0).text("Contrast"));
    ui.add(egui::Slider::new(&mut fx.saturation, 0.0..=2.0).text("Saturation"));
    ui.add(egui::Slider::new(&mut fx.blur_radius, 0.0..=24.0).text("Gaussian Blur"));
    ui.add(egui::Slider::new(&mut fx.vignette, 0.0..=1.0).text("Vignette"));
    ui.add(egui::Slider::new(&mut fx.motion_blur, 0.0..=1.0).text("Camera Motion Blur"));

    if ui.button("Reset Visual FX").clicked() {
        let ck = fx.chroma_key;
        *fx = Default::default();
        fx.chroma_key = ck;
    }

    ui.separator();
    ui.label(RichText::new("Green Screen / Chroma Key").strong().color(TEXT_PRIMARY));
    ui.checkbox(&mut fx.chroma_key.enabled, "Enable Chroma Key");
    if fx.chroma_key.enabled {
        ui.horizontal(|ui| {
            ui.label("Key Color:");
            ui.color_edit_button_rgb(&mut fx.chroma_key.key_color);
            if ui.button("Green").clicked() {
                fx.chroma_key.key_color = [0.05, 0.85, 0.18];
            }
            if ui.button("Blue").clicked() {
                fx.chroma_key.key_color = [0.08, 0.25, 0.90];
            }
        });
        ui.add(egui::Slider::new(&mut fx.chroma_key.similarity, 0.05..=0.85).text("Similarity"));
        ui.add(egui::Slider::new(&mut fx.chroma_key.smoothness, 0.01..=0.4).text("Smoothness"));
        ui.add(egui::Slider::new(&mut fx.chroma_key.spill_reduction, 0.0..=1.0).text("Spill Reduction"));
    }

    InspectorAction::None
}

fn render_zoom_tab(
    ui: &mut egui::Ui,
    selection: &mut TimelineSelection,
    project: &mut MotionlyProject,
    playhead_sec: f64,
    acc: Color32,
) -> InspectorAction {
    let mut action = InspectorAction::None;

    ui.label(RichText::new("Smart Mouse & Auto-Zoom").strong().color(TEXT_PRIMARY));
    ui.checkbox(&mut project.auto_zoom.enabled, "Enable Automatic Tracking & Zoom");
    ui.checkbox(&mut project.auto_zoom.show_click_ripples, "Show Mouse Click Ripples");
    ui.add(egui::Slider::new(&mut project.auto_zoom.zoom_level, 1.1..=3.5).text("Default Zoom"));
    ui.add(egui::Slider::new(&mut project.auto_zoom.tracking_speed, 1.0..=15.0).text("Tracking Speed"));
    ui.add(egui::Slider::new(&mut project.auto_zoom.smoothing, 0.0..=0.96).text("Smoothing"));
    ui.add(egui::Slider::new(&mut project.auto_zoom.zoom_duration, 0.8..=6.0).text("Hold Duration (s)"));

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui
            .add(egui::Button::new(RichText::new("Regenerate Auto-Zoom").color(Color32::WHITE)).fill(acc))
            .clicked()
        {
            action = InspectorAction::PushUndo("Regenerate Auto-Zoom".into());
            // Keep manual keyframes, replace auto keyframes
            project.timeline.zoom_keyframes.retain(|k| !k.is_auto);
            let dur = project.timeline.total_duration().max(1.0);
            let generated = generate_auto_zoom_keyframes(&project.mouse_track, &project.auto_zoom, dur);
            project.timeline.zoom_keyframes.extend(generated);
        }
        if ui.button("+ Manual Zoom").clicked() {
            action = InspectorAction::AddZoomKeyframe;
        }
    });

    ui.separator();
    ui.label(
        RichText::new(format!(
            "Zoom Keyframes ({})",
            project.timeline.zoom_keyframes.len()
        ))
        .strong()
        .color(TEXT_PRIMARY),
    );

    if let TimelineSelection::ZoomKeyframe(zid) = *selection {
        if let Some(kf) = project.timeline.zoom_keyframes.iter_mut().find(|k| k.id == zid) {
            ui.label(
                RichText::new(if kf.is_auto { "Auto-Generated Keyframe" } else { "Manual Keyframe" })
                    .size(11.5)
                    .color(acc),
            );
            ui.add(egui::Slider::new(&mut kf.start_sec, 0.0..=3600.0).text("Start (s)"));
            ui.add(egui::Slider::new(&mut kf.duration_sec, 0.4..=20.0).text("Duration (s)"));
            ui.add(egui::Slider::new(&mut kf.zoom, 1.0..=4.0).text("Zoom Level"));
            ui.add(egui::Slider::new(&mut kf.transition_in_sec, 0.05..=2.0).text("Ease In (s)"));
            ui.add(egui::Slider::new(&mut kf.transition_out_sec, 0.05..=2.0).text("Ease Out (s)"));
            ui.checkbox(&mut kf.follow_cursor, "Follow Recorded Mouse Cursor");
            if !kf.follow_cursor {
                ui.add(egui::Slider::new(&mut kf.target_x, 0.0..=1.0).text("Target X"));
                ui.add(egui::Slider::new(&mut kf.target_y, 0.0..=1.0).text("Target Y"));
                ui.label(RichText::new("Tip: drag the reticle on preview").size(11.0).color(TEXT_MUTED));
            }
            egui::ComboBox::from_label("Easing Curve")
                .selected_text(kf.easing.label())
                .show_ui(ui, |ui| {
                    for e in [
                        EasingType::EaseInOut,
                        EasingType::SmoothStep,
                        EasingType::Spring,
                        EasingType::Linear,
                    ] {
                        ui.selectable_value(&mut kf.easing, e, e.label());
                    }
                });
            if ui
                .add(egui::Button::new(RichText::new("Remove Keyframe").color(DANGER)))
                .clicked()
            {
                project.timeline.zoom_keyframes.retain(|k| k.id != zid);
                *selection = TimelineSelection::None;
            }
        }
    } else {
        ui.label(
            RichText::new("Click any zoom keyframe on the timeline (or add one at playhead) to edit.")
                .size(11.5)
                .color(TEXT_MUTED),
        );
        let _ = playhead_sec;
        // List keyframes for quick jump
        let list: Vec<(Uuid, f64, f32, bool)> = project
            .timeline
            .zoom_keyframes
            .iter()
            .map(|k| (k.id, k.start_sec, k.zoom, k.is_auto))
            .collect();
        for (id, st, z, is_auto) in list {
            if ui
                .selectable_label(
                    false,
                    format!("{:.2}s • {:.2}x ({})", st, z, if is_auto { "Auto" } else { "Manual" }),
                )
                .clicked()
            {
                *selection = TimelineSelection::ZoomKeyframe(id);
            }
        }
    }

    let _ = ZoomKeyframe::new;
    action
}

fn render_text_tab(
    ui: &mut egui::Ui,
    selection: &mut TimelineSelection,
    project: &mut MotionlyProject,
    _playhead_sec: f64,
    available_fonts: &[String],
    acc: Color32,
) -> InspectorAction {
    let mut action = InspectorAction::None;

    ui.horizontal(|ui| {
        if ui
            .add(egui::Button::new(RichText::new("+ Title").color(Color32::WHITE)).fill(acc))
            .clicked()
        {
            action = InspectorAction::AddTitle;
        }
        if ui.button("+ Subtitle").clicked() {
            action = InspectorAction::AddSubtitle;
        }
        if ui.button("Import .SRT").clicked() {
            action = InspectorAction::ImportSrt;
        }
    });

    ui.separator();

    if let TimelineSelection::TextOverlay(tid) = *selection {
        if let Some(ov) = project.timeline.text_overlays.iter_mut().find(|t| t.id == tid) {
            ui.label(RichText::new("Text & Caption Properties").strong().color(TEXT_PRIMARY));
            ui.add(egui::TextEdit::multiline(&mut ov.text).desired_rows(3));

            egui::ComboBox::from_label("Theme")
                .selected_text(ov.theme.label())
                .show_ui(ui, |ui| {
                    for th in [
                        TextTheme::Clean,
                        TextTheme::Glass,
                        TextTheme::Cinematic,
                        TextTheme::Neon,
                        TextTheme::Boxed,
                        TextTheme::Karaoke,
                    ] {
                        ui.selectable_value(&mut ov.theme, th, th.label());
                    }
                });

            egui::ComboBox::from_label("Animation")
                .selected_text(ov.animation.label())
                .show_ui(ui, |ui| {
                    for an in [
                        TextAnimation::None,
                        TextAnimation::FadeInOut,
                        TextAnimation::PopScale,
                        TextAnimation::SlideUp,
                        TextAnimation::Typewriter,
                        TextAnimation::Bounce,
                    ] {
                        ui.selectable_value(&mut ov.animation, an, an.label());
                    }
                });

            egui::ComboBox::from_label("Font")
                .selected_text(&ov.font_family)
                .show_ui(ui, |ui| {
                    for f in available_fonts {
                        ui.selectable_value(&mut ov.font_family, f.clone(), f);
                    }
                });

            ui.checkbox(&mut ov.bold, "Bold");
            ui.add(egui::Slider::new(&mut ov.font_size, 18.0..=160.0).text("Font Size"));
            ui.add(egui::Slider::new(&mut ov.border_radius, 0.0..=36.0).text("Corner Radius"));
            ui.add(egui::Slider::new(&mut ov.start_sec, 0.0..=3600.0).text("Start (s)"));
            ui.add(egui::Slider::new(&mut ov.duration_sec, 0.2..=60.0).text("Duration (s)"));
            ui.add(egui::Slider::new(&mut ov.x, 0.05..=0.95).text("Pos X"));
            ui.add(egui::Slider::new(&mut ov.y, 0.05..=0.95).text("Pos Y"));

            ui.horizontal(|ui| {
                ui.label("Text Color:");
                ui.color_edit_button_srgba_unmultiplied(&mut ov.color);
                ui.label("Bg:");
                ui.color_edit_button_srgba_unmultiplied(&mut ov.bg_color);
            });

            if ui
                .add(egui::Button::new(RichText::new("Delete Text").color(DANGER)))
                .clicked()
            {
                project.timeline.text_overlays.retain(|t| t.id != tid);
                *selection = TimelineSelection::None;
            }
            return action;
        }
    }

    ui.label(
        RichText::new("Select a text block on the timeline or add a new Title / Subtitle.")
            .size(11.5)
            .color(TEXT_MUTED),
    );
    let items: Vec<(Uuid, String, f64)> = project
        .timeline
        .text_overlays
        .iter()
        .map(|t| (t.id, t.text.clone(), t.start_sec))
        .collect();
    for (id, txt, st) in items {
        if ui
            .selectable_label(false, format!("{:.1}s • {}", st, txt.lines().next().unwrap_or("")))
            .clicked()
        {
            *selection = TimelineSelection::TextOverlay(id);
        }
    }

    action
}

fn render_audio_tab(
    ui: &mut egui::Ui,
    selection: &TimelineSelection,
    project: &mut MotionlyProject,
) -> InspectorAction {
    let mut changed = false;

    if let TimelineSelection::AudioClip(aid) = *selection {
        if let Some(clip) = project.timeline.find_audio_clip_mut(aid) {
            ui.label(RichText::new(&clip.name).strong().size(13.5).color(TEXT_PRIMARY));
            changed |= ui
                .add(egui::Slider::new(&mut clip.volume, 0.0..=2.0).text("Clip Volume"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(&mut clip.fade_in_sec, 0.0..=5.0).text("Fade In (s)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(&mut clip.fade_out_sec, 0.0..=5.0).text("Fade Out (s)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(&mut clip.speed, 0.5..=2.0).text("Speed"))
                .changed();
            changed |= ui.checkbox(&mut clip.muted, "Mute Clip").changed();
            ui.separator();
        }
    }

    ui.label(RichText::new("Audio Track Mixer").strong().color(TEXT_PRIMARY));
    for track in &mut project.timeline.audio_tracks {
        egui::Frame::new()
            .fill(BG_CARD)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(8.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&track.name).strong().color(TEXT_PRIMARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        changed |= ui.toggle_value(&mut track.solo, "S").changed();
                        changed |= ui.toggle_value(&mut track.muted, "M").changed();
                    });
                });
                changed |= ui
                    .add(egui::Slider::new(&mut track.volume, 0.0..=2.0).text("Gain"))
                    .changed();
            });
        ui.add_space(4.0);
    }

    let _ = TEXT_SECONDARY;
    if changed {
        InspectorAction::AudioChanged
    } else {
        InspectorAction::None
    }
}
