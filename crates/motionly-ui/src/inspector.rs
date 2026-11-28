use crate::theme::{
    BG_BASE, BG_CARD, BG_ELEVATED, BG_PANEL, BORDER_STRONG, BORDER_SUBTLE, DANGER, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, accent_color, accent_contrast_fg,
};
use egui::{Color32, Margin, RichText, Stroke, Vec2};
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

fn property_card<R>(
    ui: &mut egui::Ui,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let resp = egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(8.0)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                let w = ui.available_width();
                ui.set_width(w);
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                ui.spacing_mut().slider_width = (w * 0.46).clamp(84.0, 148.0);
                ui.label(
                    RichText::new(title)
                        .monospace()
                        .size(10.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.add_space(1.0);
                add_contents(ui)
            })
            .inner
        });
    ui.add_space(8.0);
    resp.inner
}

fn danger_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).color(DANGER))
            .fill(Color32::from_rgba_unmultiplied(
                DANGER.r(),
                DANGER.g(),
                DANGER.b(),
                22,
            ))
            .stroke(Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(DANGER.r(), DANGER.g(), DANGER.b(), 110),
            ))
            .corner_radius(6.0),
    )
}

fn secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).color(TEXT_PRIMARY))
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_STRONG))
            .corner_radius(6.0),
    )
}

fn primary_cta_button(
    ui: &mut egui::Ui,
    label: &str,
    acc: Color32,
    acc_fg: Color32,
) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).strong().color(acc_fg))
            .fill(acc)
            .stroke(Stroke::NONE)
            .corner_radius(6.0),
    )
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
    let acc_fg = accent_contrast_fg(accent);

    egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(10.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(ui.available_height());

                // Crisp Segmented Tab Bar
                egui::Frame::new()
                    .fill(BG_BASE)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(7.0)
                    .inner_margin(Margin::same(3))
                    .show(ui, |ui| {
                        let inner_w = ui.available_width();
                        ui.set_width(inner_w);
                        let tabs = [
                            (InspectorTab::Clip, "Clip"),
                            (InspectorTab::Effects, "Effects"),
                            (InspectorTab::Zoom, "Zoom"),
                            (InspectorTab::Text, "Text"),
                            (InspectorTab::Audio, "Audio"),
                        ];
                        let gap = 3.0;
                        let seg_w = ((inner_w - gap * (tabs.len() as f32 - 1.0))
                            / tabs.len() as f32)
                            .max(36.0);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (t, label) in tabs {
                                let selected = *tab == t;
                                let btn = egui::Button::new(
                                    RichText::new(label)
                                        .size(11.5)
                                        .strong()
                                        .color(if selected { acc_fg } else { TEXT_SECONDARY }),
                                )
                                .fill(if selected { acc } else { Color32::TRANSPARENT })
                                .stroke(Stroke::NONE)
                                .corner_radius(5.0)
                                .min_size(Vec2::new(seg_w, 26.0));
                                if ui.add(btn).clicked() {
                                    *tab = t;
                                }
                            }
                        });
                    });

                ui.add_space(6.0);
                // 1px bottom divider below segmented tab bar
                let (div_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 1.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(div_rect, 0.0, BORDER_SUBTLE);
                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            match *tab {
                                InspectorTab::Clip => {
                                    action = render_clip_tab(ui, selection, project);
                                }
                                InspectorTab::Effects => {
                                    action = render_effects_tab(ui, selection, project);
                                }
                                InspectorTab::Zoom => {
                                    action = render_zoom_tab(
                                        ui,
                                        selection,
                                        project,
                                        playhead_sec,
                                        acc,
                                        acc_fg,
                                    );
                                }
                                InspectorTab::Text => {
                                    action = render_text_tab(
                                        ui,
                                        selection,
                                        project,
                                        playhead_sec,
                                        available_fonts,
                                        acc,
                                        acc_fg,
                                    );
                                }
                                InspectorTab::Audio => {
                                    action = render_audio_tab(ui, selection, project, acc, acc_fg);
                                }
                            }
                        });
                    });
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
) -> InspectorAction {
    let mut action = InspectorAction::None;
    let Some(cid) = active_video_clip_id(selection, project) else {
        property_card(ui, "CLIP INSPECTOR", |ui| {
            ui.label(
                RichText::new("Select a video clip on the timeline to inspect properties.")
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
        });
        return action;
    };

    let Some(clip) = project.timeline.find_video_clip_mut(cid) else {
        return action;
    };

    property_card(ui, "SELECTED CLIP", |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(&clip.name)
                    .strong()
                    .size(13.0)
                    .color(TEXT_PRIMARY),
            )
            .truncate(),
        );
        ui.label(
            RichText::new(format!(
                "{}×{}  •  {:.2}s",
                clip.source_width,
                clip.source_height,
                clip.timeline_duration()
            ))
            .monospace()
            .size(11.0)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if secondary_button(ui, "Split").clicked() {
                action = InspectorAction::SplitSelected;
            }
            if secondary_button(ui, "Merge Next").clicked() {
                action = InspectorAction::MergeSelected;
            }
            if danger_button(ui, "Delete").clicked() {
                action = InspectorAction::DeleteSelected;
            }
        });
    });

    property_card(ui, "TRIM & SPEED", |ui| {
        let max_dur = clip.source_duration_sec.max(0.1);
        let mut in_s = clip.source_in_sec;
        let mut out_s = clip.source_out_sec;
        if ui
            .add(
                egui::Slider::new(&mut in_s, 0.0..=(out_s - 0.1).max(0.05))
                    .text("Trim In (s)")
                    .max_decimals(2),
            )
            .changed()
        {
            clip.source_in_sec = in_s;
        }
        if ui
            .add(
                egui::Slider::new(&mut out_s, (in_s + 0.1).min(max_dur)..=max_dur)
                    .text("Trim Out (s)")
                    .max_decimals(2),
            )
            .changed()
        {
            clip.source_out_sec = out_s;
        }
        ui.add(
            egui::Slider::new(&mut clip.speed, 0.25..=4.0)
                .text("Speed (×)")
                .max_decimals(2),
        );
    });

    property_card(ui, "CROP", |ui| {
        ui.add(egui::Slider::new(&mut clip.crop.left, 0.0..=0.45).text("Left"));
        ui.add(egui::Slider::new(&mut clip.crop.right, 0.0..=0.45).text("Right"));
        ui.add(egui::Slider::new(&mut clip.crop.top, 0.0..=0.45).text("Top"));
        ui.add(egui::Slider::new(&mut clip.crop.bottom, 0.0..=0.45).text("Bottom"));
        if secondary_button(ui, "Reset Crop").clicked() {
            clip.crop = Default::default();
        }
    });

    property_card(ui, "TRANSFORM", |ui| {
        ui.add(egui::Slider::new(&mut clip.transform.scale, 0.2..=3.0).text("Scale"));
        ui.add(egui::Slider::new(&mut clip.transform.offset_x, -0.8..=0.8).text("Pos X"));
        ui.add(egui::Slider::new(&mut clip.transform.offset_y, -0.8..=0.8).text("Pos Y"));
        ui.add(egui::Slider::new(&mut clip.transform.rotation_deg, -180.0..=180.0).text("Rotation°"));
        ui.add(egui::Slider::new(&mut clip.transform.opacity, 0.0..=1.0).text("Opacity"));
    });

    property_card(ui, "TRANSITIONS", |ui| {
        let kinds = [
            TransitionKind::None,
            TransitionKind::Fade,
            TransitionKind::CrossDissolve,
            TransitionKind::SlideLeft,
            TransitionKind::SlideRight,
            TransitionKind::WipeLeft,
            TransitionKind::ZoomIn,
        ];
        egui::ComboBox::from_label("In")
            .selected_text(clip.transition_in.kind.label())
            .show_ui(ui, |ui| {
                for k in kinds {
                    ui.selectable_value(&mut clip.transition_in.kind, k, k.label());
                }
            });
        if clip.transition_in.kind != TransitionKind::None {
            ui.add(
                egui::Slider::new(&mut clip.transition_in.duration_sec, 0.1..=2.5)
                    .text("In Dur (s)"),
            );
        }

        egui::ComboBox::from_label("Out")
            .selected_text(clip.transition_out.kind.label())
            .show_ui(ui, |ui| {
                for k in kinds {
                    ui.selectable_value(&mut clip.transition_out.kind, k, k.label());
                }
            });
        if clip.transition_out.kind != TransitionKind::None {
            ui.add(
                egui::Slider::new(&mut clip.transition_out.duration_sec, 0.1..=2.5)
                    .text("Out Dur (s)"),
            );
        }
    });

    action
}

fn render_effects_tab(
    ui: &mut egui::Ui,
    selection: &TimelineSelection,
    project: &mut MotionlyProject,
) -> InspectorAction {
    let Some(cid) = active_video_clip_id(selection, project) else {
        property_card(ui, "EFFECTS", |ui| {
            ui.label(
                RichText::new("Select a video clip to apply color and visual effects.")
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
        });
        return InspectorAction::None;
    };
    let Some(clip) = project.timeline.find_video_clip_mut(cid) else {
        return InspectorAction::None;
    };

    let fx = &mut clip.effects;

    property_card(ui, "COLOR & BLUR", |ui| {
        ui.add(egui::Slider::new(&mut fx.brightness, -0.5..=0.5).text("Brightness"));
        ui.add(egui::Slider::new(&mut fx.contrast, 0.3..=2.0).text("Contrast"));
        ui.add(egui::Slider::new(&mut fx.saturation, 0.0..=2.0).text("Saturation"));
        ui.add(egui::Slider::new(&mut fx.blur_radius, 0.0..=24.0).text("Gaussian Blur"));
        ui.add(egui::Slider::new(&mut fx.vignette, 0.0..=1.0).text("Vignette"));
        ui.add(egui::Slider::new(&mut fx.motion_blur, 0.0..=1.0).text("Motion Blur"));
        if secondary_button(ui, "Reset Color & Blur").clicked() {
            let ck = fx.chroma_key;
            *fx = Default::default();
            fx.chroma_key = ck;
        }
    });

    property_card(ui, "CHROMA KEY", |ui| {
        ui.checkbox(&mut fx.chroma_key.enabled, "Enable Chroma Key");
        if fx.chroma_key.enabled {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Key Color").size(11.5).color(TEXT_SECONDARY));
                ui.color_edit_button_rgb(&mut fx.chroma_key.key_color);
                if secondary_button(ui, "Green").clicked() {
                    fx.chroma_key.key_color = [0.05, 0.85, 0.18];
                }
                if secondary_button(ui, "Blue").clicked() {
                    fx.chroma_key.key_color = [0.08, 0.25, 0.90];
                }
            });
            ui.add(egui::Slider::new(&mut fx.chroma_key.similarity, 0.05..=0.85).text("Similarity"));
            ui.add(egui::Slider::new(&mut fx.chroma_key.smoothness, 0.01..=0.4).text("Smoothness"));
            ui.add(
                egui::Slider::new(&mut fx.chroma_key.spill_reduction, 0.0..=1.0)
                    .text("Spill Reduction"),
            );
        }
    });

    InspectorAction::None
}

fn render_zoom_tab(
    ui: &mut egui::Ui,
    selection: &mut TimelineSelection,
    project: &mut MotionlyProject,
    _playhead_sec: f64,
    acc: Color32,
    acc_fg: Color32,
) -> InspectorAction {
    let mut action = InspectorAction::None;

    property_card(ui, "CAMERA & TRACKING", |ui| {
        ui.checkbox(
            &mut project.auto_zoom.enabled,
            "Enable Automatic Tracking & Zoom",
        );
        ui.checkbox(&mut project.auto_zoom.show_click_ripples, "Show Mouse Click Ripples");
        ui.add(
            egui::Slider::new(&mut project.auto_zoom.zoom_level, 1.1..=3.5)
                .text("Default Zoom"),
        );
        ui.add(
            egui::Slider::new(&mut project.auto_zoom.tracking_speed, 1.0..=15.0)
                .text("Tracking Speed"),
        );
        ui.add(egui::Slider::new(&mut project.auto_zoom.smoothing, 0.0..=0.96).text("Smoothing"));
        ui.add(
            egui::Slider::new(&mut project.auto_zoom.zoom_duration, 0.8..=6.0)
                .text("Hold Duration (s)"),
        );

        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if primary_cta_button(ui, "Regenerate Auto-Zoom", acc, acc_fg).clicked() {
                action = InspectorAction::PushUndo("Regenerate Auto-Zoom".into());
                project.timeline.zoom_keyframes.retain(|k| !k.is_auto);
                let dur = project.timeline.total_duration().max(1.0);
                let generated =
                    generate_auto_zoom_keyframes(&project.mouse_track, &project.auto_zoom, dur);
                project.timeline.zoom_keyframes.extend(generated);
            }
            if secondary_button(ui, "+ Manual Zoom").clicked() {
                action = InspectorAction::AddZoomKeyframe;
            }
        });
    });

    let kf_header = format!("ZOOM KEYFRAMES ({})", project.timeline.zoom_keyframes.len());
    property_card(ui, &kf_header, |ui| {
        if let TimelineSelection::ZoomKeyframe(zid) = *selection {
            if let Some(kf) = project.timeline.zoom_keyframes.iter_mut().find(|k| k.id == zid) {
                ui.label(
                    RichText::new(if kf.is_auto {
                        "AUTO KEYFRAME"
                    } else {
                        "MANUAL KEYFRAME"
                    })
                    .monospace()
                    .size(10.5)
                    .color(acc),
                );
                ui.add(egui::Slider::new(&mut kf.start_sec, 0.0..=3600.0).text("Start (s)"));
                ui.add(egui::Slider::new(&mut kf.duration_sec, 0.4..=20.0).text("Duration (s)"));
                ui.add(egui::Slider::new(&mut kf.zoom, 1.0..=4.0).text("Zoom Level"));
                ui.add(
                    egui::Slider::new(&mut kf.transition_in_sec, 0.05..=2.0).text("Ease In (s)"),
                );
                ui.add(
                    egui::Slider::new(&mut kf.transition_out_sec, 0.05..=2.0).text("Ease Out (s)"),
                );
                ui.checkbox(&mut kf.follow_cursor, "Follow Recorded Mouse Cursor");
                if !kf.follow_cursor {
                    ui.add(egui::Slider::new(&mut kf.target_x, 0.0..=1.0).text("Target X"));
                    ui.add(egui::Slider::new(&mut kf.target_y, 0.0..=1.0).text("Target Y"));
                    ui.label(
                        RichText::new("Drag the target reticle directly on the preview stage.")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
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
                ui.add_space(2.0);
                if danger_button(ui, "Remove Keyframe").clicked() {
                    project.timeline.zoom_keyframes.retain(|k| k.id != zid);
                    *selection = TimelineSelection::None;
                }
                return;
            }
        }

        ui.label(
            RichText::new("Select a zoom keyframe on the timeline or below to edit.")
                .size(11.5)
                .color(TEXT_MUTED),
        );
        let list: Vec<(Uuid, f64, f32, bool)> = project
            .timeline
            .zoom_keyframes
            .iter()
            .map(|k| (k.id, k.start_sec, k.zoom, k.is_auto))
            .collect();
        for (id, st, z, is_auto) in list {
            let lbl = format!(
                "{:.2}s  •  {:.2}×  ({})",
                st,
                z,
                if is_auto { "Auto" } else { "Manual" }
            );
            let row_btn = egui::Button::new(
                RichText::new(lbl)
                    .monospace()
                    .size(11.0)
                    .color(TEXT_PRIMARY),
            )
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(5.0)
            .min_size(Vec2::new(ui.available_width(), 24.0));
            if ui.add(row_btn).clicked() {
                *selection = TimelineSelection::ZoomKeyframe(id);
            }
        }
    });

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
    acc_fg: Color32,
) -> InspectorAction {
    let mut action = InspectorAction::None;

    property_card(ui, "CREATE TEXT", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if primary_cta_button(ui, "+ Title", acc, acc_fg).clicked() {
                action = InspectorAction::AddTitle;
            }
            if secondary_button(ui, "+ Subtitle").clicked() {
                action = InspectorAction::AddSubtitle;
            }
            if secondary_button(ui, "Import .SRT").clicked() {
                action = InspectorAction::ImportSrt;
            }
        });
    });

    if let TimelineSelection::TextOverlay(tid) = *selection {
        if let Some(ov) = project.timeline.text_overlays.iter_mut().find(|t| t.id == tid) {
            property_card(ui, "TYPOGRAPHY & ANIMATION", |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut ov.text)
                        .desired_rows(3)
                        .desired_width(ui.available_width()),
                );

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

                ui.checkbox(&mut ov.bold, "Bold Weight");
                ui.add(egui::Slider::new(&mut ov.font_size, 18.0..=160.0).text("Font Size"));
                ui.add(
                    egui::Slider::new(&mut ov.border_radius, 0.0..=36.0).text("Corner Radius"),
                );

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Fill").size(11.5).color(TEXT_SECONDARY));
                    ui.color_edit_button_srgba_unmultiplied(&mut ov.color);
                    ui.add_space(8.0);
                    ui.label(RichText::new("Backdrop").size(11.5).color(TEXT_SECONDARY));
                    ui.color_edit_button_srgba_unmultiplied(&mut ov.bg_color);
                });
            });

            let mut delete_text = false;
            property_card(ui, "TIMING & POSITION", |ui| {
                ui.add(egui::Slider::new(&mut ov.start_sec, 0.0..=3600.0).text("Start (s)"));
                ui.add(egui::Slider::new(&mut ov.duration_sec, 0.2..=60.0).text("Duration (s)"));
                ui.add(egui::Slider::new(&mut ov.x, 0.05..=0.95).text("Pos X"));
                ui.add(egui::Slider::new(&mut ov.y, 0.05..=0.95).text("Pos Y"));
                ui.add_space(2.0);
                if danger_button(ui, "Delete Text").clicked() {
                    delete_text = true;
                }
            });

            if delete_text {
                project.timeline.text_overlays.retain(|t| t.id != tid);
                *selection = TimelineSelection::None;
            }

            return action;
        }
    }

    property_card(ui, "TEXT LAYERS", |ui| {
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
            let line = txt.lines().next().unwrap_or("Text");
            let row = egui::Frame::new()
                .fill(BG_ELEVATED)
                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                .corner_radius(5.0)
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{st:.1}s"))
                                .monospace()
                                .size(10.5)
                                .color(TEXT_MUTED),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(line).size(11.5).color(TEXT_PRIMARY),
                            )
                            .truncate(),
                        );
                    });
                });
            if ui
                .interact(
                    row.response.rect,
                    ui.make_persistent_id(("txt_layer", id)),
                    egui::Sense::click(),
                )
                .clicked()
            {
                *selection = TimelineSelection::TextOverlay(id);
            }
        }
    });

    action
}

fn render_audio_tab(
    ui: &mut egui::Ui,
    selection: &TimelineSelection,
    project: &mut MotionlyProject,
    acc: Color32,
    acc_fg: Color32,
) -> InspectorAction {
    let mut changed = false;

    if let TimelineSelection::AudioClip(aid) = *selection {
        if let Some(clip) = project.timeline.find_audio_clip_mut(aid) {
            property_card(ui, "CLIP AUDIO", |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&clip.name)
                            .strong()
                            .size(12.5)
                            .color(TEXT_PRIMARY),
                    )
                    .truncate(),
                );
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
                    .add(egui::Slider::new(&mut clip.speed, 0.5..=2.0).text("Speed (×)"))
                    .changed();
                changed |= ui.checkbox(&mut clip.muted, "Mute Clip").changed();
            });
        }
    }

    property_card(ui, "TRACK MIXER", |ui| {
        if project.timeline.audio_tracks.is_empty() {
            ui.label(
                RichText::new("No audio tracks in timeline.")
                    .size(11.5)
                    .color(TEXT_MUTED),
            );
        }
        for track in &mut project.timeline.audio_tracks {
            egui::Frame::new()
                .fill(BG_ELEVATED)
                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                .corner_radius(6.0)
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        let w = ui.available_width();
                        ui.set_width(w);
                        ui.spacing_mut().slider_width = (w * 0.58).clamp(84.0, 160.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let solo_col = Color32::from_rgb(245, 158, 11);
                                    let s_btn = egui::Button::new(
                                        RichText::new("S")
                                            .monospace()
                                            .size(10.5)
                                            .strong()
                                            .color(if track.solo {
                                                Color32::from_rgb(9, 9, 11)
                                            } else {
                                                TEXT_SECONDARY
                                            }),
                                    )
                                    .fill(if track.solo { solo_col } else { BG_CARD })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if track.solo { solo_col } else { BORDER_SUBTLE },
                                    ))
                                    .corner_radius(4.0)
                                    .min_size(Vec2::new(22.0, 20.0));
                                    if ui.add(s_btn).on_hover_text("Solo Track").clicked() {
                                        track.solo = !track.solo;
                                        changed = true;
                                    }

                                    let m_btn = egui::Button::new(
                                        RichText::new("M")
                                            .monospace()
                                            .size(10.5)
                                            .strong()
                                            .color(if track.muted {
                                                Color32::WHITE
                                            } else {
                                                TEXT_SECONDARY
                                            }),
                                    )
                                    .fill(if track.muted { DANGER } else { BG_CARD })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if track.muted { DANGER } else { BORDER_SUBTLE },
                                    ))
                                    .corner_radius(4.0)
                                    .min_size(Vec2::new(22.0, 20.0));
                                    if ui.add(m_btn).on_hover_text("Mute Track").clicked() {
                                        track.muted = !track.muted;
                                        changed = true;
                                    }

                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&track.name)
                                                        .strong()
                                                        .size(12.0)
                                                        .color(TEXT_PRIMARY),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );
                                },
                            );
                        });
                        changed |= ui
                            .add(egui::Slider::new(&mut track.volume, 0.0..=2.0).text("Gain"))
                            .changed();
                    });
                });
            ui.add_space(4.0);
        }
    });

    let _ = (acc, acc_fg);
    if changed {
        InspectorAction::AudioChanged
    } else {
        InspectorAction::None
    }
}
