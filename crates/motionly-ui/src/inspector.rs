use crate::theme::{
    BG_BASE, BG_CARD, BG_ELEVATED, BG_PANEL, BORDER_STRONG, BORDER_SUBTLE, DANGER, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, accent_color, accent_contrast_fg,
};
use egui::{Color32, Margin, RichText, Stroke, Vec2};
use motionly_core::{
    AccentTheme, EasingType, MotionlyProject, TextAnimation, TextTheme, TransitionKind,
    ZoomKeyframe, generate_auto_zoom_keyframes,
};
use std::ops::RangeInclusive;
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
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                let w = ui.available_width();
                ui.set_width(w);
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 7.0);
                ui.label(
                    RichText::new(title)
                        .monospace()
                        .size(10.5)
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

fn prop_slider<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Num,
    range: RangeInclusive<Num>,
    max_decimals: usize,
) -> egui::Response {
    let row_w = ui.available_width();
    let label_w = (row_w * 0.40).clamp(78.0, 118.0);
    let rem = (row_w - label_w - 6.0).max(88.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.allocate_ui_with_layout(
            Vec2::new(label_w, 20.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(label_w);
                ui.add(
                    egui::Label::new(RichText::new(label).size(12.5).color(TEXT_SECONDARY))
                        .truncate(),
                );
            },
        );
        ui.spacing_mut().slider_width = (rem - 56.0).max(38.0);
        ui.add(egui::Slider::new(value, range).max_decimals(max_decimals))
    })
    .inner
}

fn prop_combo(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    selected_text: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let row_w = ui.available_width();
    let label_w = (row_w * 0.40).clamp(78.0, 118.0);
    let combo_w = (row_w - label_w - 6.0).max(88.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.allocate_ui_with_layout(
            Vec2::new(label_w, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(label_w);
                ui.add(
                    egui::Label::new(RichText::new(label).size(12.5).color(TEXT_SECONDARY))
                        .truncate(),
                );
            },
        );
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(RichText::new(selected_text).size(12.0).color(TEXT_PRIMARY))
            .width(combo_w)
            .truncate()
            .show_ui(ui, add_contents);
    });
}

fn prop_checkbox(ui: &mut egui::Ui, checked: &mut bool, label: &str) -> egui::Response {
    ui.checkbox(
        checked,
        RichText::new(label).size(12.5).color(TEXT_PRIMARY),
    )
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

                // Sleek Top Segmented Pill Tab Bar
                egui::Frame::new()
                    .fill(BG_BASE)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(9.0)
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
                            .floor()
                            .max(32.0);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (t, label) in tabs {
                                let selected = *tab == t;
                                let btn = egui::Button::new(
                                    RichText::new(label)
                                        .size(12.0)
                                        .strong()
                                        .color(if selected { acc_fg } else { TEXT_SECONDARY }),
                                )
                                .fill(if selected { acc } else { Color32::TRANSPARENT })
                                .stroke(Stroke::NONE)
                                .corner_radius(6.0)
                                .min_size(Vec2::new(seg_w, 26.0));
                                if ui.add(btn).clicked() {
                                    *tab = t;
                                }
                            }
                        });
                    });

                ui.add_space(7.0);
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
                        ui.visuals_mut().slider_trailing_fill = true;
                        ui.visuals_mut().selection.bg_fill =
                            Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 185);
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
                    .size(12.5)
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
        if prop_slider(
            ui,
            "Trim In (s)",
            &mut in_s,
            0.0..=(out_s - 0.1).max(0.05),
            2,
        )
        .changed()
        {
            clip.source_in_sec = in_s;
        }
        if prop_slider(
            ui,
            "Trim Out (s)",
            &mut out_s,
            (in_s + 0.1).min(max_dur)..=max_dur,
            2,
        )
        .changed()
        {
            clip.source_out_sec = out_s;
        }
        prop_slider(ui, "Speed (×)", &mut clip.speed, 0.25..=4.0, 2);
    });

    property_card(ui, "CROP", |ui| {
        prop_slider(ui, "Left", &mut clip.crop.left, 0.0..=0.45, 2);
        prop_slider(ui, "Right", &mut clip.crop.right, 0.0..=0.45, 2);
        prop_slider(ui, "Top", &mut clip.crop.top, 0.0..=0.45, 2);
        prop_slider(ui, "Bottom", &mut clip.crop.bottom, 0.0..=0.45, 2);
        if secondary_button(ui, "Reset Crop").clicked() {
            clip.crop = Default::default();
        }
    });

    property_card(ui, "TRANSFORM", |ui| {
        prop_slider(ui, "Scale", &mut clip.transform.scale, 0.2..=3.0, 2);
        prop_slider(ui, "Pos X", &mut clip.transform.offset_x, -0.8..=0.8, 2);
        prop_slider(ui, "Pos Y", &mut clip.transform.offset_y, -0.8..=0.8, 2);
        prop_slider(
            ui,
            "Rotation°",
            &mut clip.transform.rotation_deg,
            -180.0..=180.0,
            1,
        );
        prop_slider(ui, "Opacity", &mut clip.transform.opacity, 0.0..=1.0, 2);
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
        prop_combo(
            ui,
            "clip_trans_in",
            "In",
            clip.transition_in.kind.label(),
            |ui| {
                for k in kinds {
                    ui.selectable_value(&mut clip.transition_in.kind, k, k.label());
                }
            },
        );
        if clip.transition_in.kind != TransitionKind::None {
            prop_slider(
                ui,
                "In Dur (s)",
                &mut clip.transition_in.duration_sec,
                0.1..=2.5,
                2,
            );
        }

        prop_combo(
            ui,
            "clip_trans_out",
            "Out",
            clip.transition_out.kind.label(),
            |ui| {
                for k in kinds {
                    ui.selectable_value(&mut clip.transition_out.kind, k, k.label());
                }
            },
        );
        if clip.transition_out.kind != TransitionKind::None {
            prop_slider(
                ui,
                "Out Dur (s)",
                &mut clip.transition_out.duration_sec,
                0.1..=2.5,
                2,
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
                    .size(12.5)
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
        prop_slider(ui, "Brightness", &mut fx.brightness, -0.5..=0.5, 2);
        prop_slider(ui, "Contrast", &mut fx.contrast, 0.3..=2.0, 2);
        prop_slider(ui, "Saturation", &mut fx.saturation, 0.0..=2.0, 2);
        prop_slider(ui, "Gaussian Blur", &mut fx.blur_radius, 0.0..=24.0, 1);
        prop_slider(ui, "Vignette", &mut fx.vignette, 0.0..=1.0, 2);
        prop_slider(ui, "Motion Blur", &mut fx.motion_blur, 0.0..=1.0, 2);
        if secondary_button(ui, "Reset Color & Blur").clicked() {
            let ck = fx.chroma_key;
            *fx = Default::default();
            fx.chroma_key = ck;
        }
    });

    property_card(ui, "CHROMA KEY", |ui| {
        prop_checkbox(ui, &mut fx.chroma_key.enabled, "Enable Chroma Key");
        if fx.chroma_key.enabled {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new("Key Color").size(12.5).color(TEXT_SECONDARY));
                ui.color_edit_button_rgb(&mut fx.chroma_key.key_color);
                if secondary_button(ui, "Green").clicked() {
                    fx.chroma_key.key_color = [0.05, 0.85, 0.18];
                }
                if secondary_button(ui, "Blue").clicked() {
                    fx.chroma_key.key_color = [0.08, 0.25, 0.90];
                }
            });
            prop_slider(
                ui,
                "Similarity",
                &mut fx.chroma_key.similarity,
                0.05..=0.85,
                2,
            );
            prop_slider(
                ui,
                "Smoothness",
                &mut fx.chroma_key.smoothness,
                0.01..=0.4,
                2,
            );
            prop_slider(
                ui,
                "Spill Reduce",
                &mut fx.chroma_key.spill_reduction,
                0.0..=1.0,
                2,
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
        prop_checkbox(
            ui,
            &mut project.auto_zoom.enabled,
            "Enable Automatic Tracking & Zoom",
        );
        prop_checkbox(
            ui,
            &mut project.auto_zoom.show_click_ripples,
            "Show Mouse Click Ripples",
        );
        prop_slider(
            ui,
            "Default Zoom",
            &mut project.auto_zoom.zoom_level,
            1.1..=3.5,
            2,
        );
        prop_slider(
            ui,
            "Track Speed",
            &mut project.auto_zoom.tracking_speed,
            1.0..=15.0,
            1,
        );
        prop_slider(
            ui,
            "Smoothing",
            &mut project.auto_zoom.smoothing,
            0.0..=0.96,
            2,
        );
        prop_slider(
            ui,
            "Hold Dur (s)",
            &mut project.auto_zoom.zoom_duration,
            0.8..=6.0,
            2,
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
                prop_slider(ui, "Start (s)", &mut kf.start_sec, 0.0..=3600.0, 2);
                prop_slider(ui, "Duration (s)", &mut kf.duration_sec, 0.4..=20.0, 2);
                prop_slider(ui, "Zoom Level", &mut kf.zoom, 1.0..=4.0, 2);
                prop_slider(ui, "Ease In (s)", &mut kf.transition_in_sec, 0.05..=2.0, 2);
                prop_slider(ui, "Ease Out (s)", &mut kf.transition_out_sec, 0.05..=2.0, 2);
                prop_checkbox(ui, &mut kf.follow_cursor, "Follow Recorded Mouse Cursor");
                if !kf.follow_cursor {
                    prop_slider(ui, "Target X", &mut kf.target_x, 0.0..=1.0, 2);
                    prop_slider(ui, "Target Y", &mut kf.target_y, 0.0..=1.0, 2);
                    ui.label(
                        RichText::new("Drag the target reticle directly on the preview stage.")
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                }
                prop_combo(
                    ui,
                    "zoom_easing",
                    "Easing Curve",
                    kf.easing.label(),
                    |ui| {
                        for e in [
                            EasingType::EaseInOut,
                            EasingType::SmoothStep,
                            EasingType::Spring,
                            EasingType::Linear,
                        ] {
                            ui.selectable_value(&mut kf.easing, e, e.label());
                        }
                    },
                );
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
                .size(12.5)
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
                    .size(11.5)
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

                prop_combo(ui, "txt_theme", "Theme", ov.theme.label(), |ui| {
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

                prop_combo(ui, "txt_anim", "Animation", ov.animation.label(), |ui| {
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

                let cur_font = ov.font_family.clone();
                prop_combo(ui, "txt_font", "Font", &cur_font, |ui| {
                    for f in available_fonts {
                        ui.selectable_value(&mut ov.font_family, f.clone(), f);
                    }
                });

                prop_checkbox(ui, &mut ov.bold, "Bold Weight");
                prop_slider(ui, "Font Size", &mut ov.font_size, 18.0..=160.0, 0);
                prop_slider(ui, "Corner Rad", &mut ov.border_radius, 0.0..=36.0, 1);

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new("Fill").size(12.5).color(TEXT_SECONDARY));
                    ui.color_edit_button_srgba_unmultiplied(&mut ov.color);
                    ui.add_space(8.0);
                    ui.label(RichText::new("Backdrop").size(12.5).color(TEXT_SECONDARY));
                    ui.color_edit_button_srgba_unmultiplied(&mut ov.bg_color);
                });
            });

            let mut delete_text = false;
            property_card(ui, "TIMING & POSITION", |ui| {
                prop_slider(ui, "Start (s)", &mut ov.start_sec, 0.0..=3600.0, 2);
                prop_slider(ui, "Duration (s)", &mut ov.duration_sec, 0.2..=60.0, 2);
                prop_slider(ui, "Pos X", &mut ov.x, 0.05..=0.95, 2);
                prop_slider(ui, "Pos Y", &mut ov.y, 0.05..=0.95, 2);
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
                .size(12.5)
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
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(line).size(12.5).color(TEXT_PRIMARY),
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
                            .size(13.0)
                            .color(TEXT_PRIMARY),
                    )
                    .truncate(),
                );
                changed |= prop_slider(ui, "Clip Volume", &mut clip.volume, 0.0..=2.0, 2).changed();
                changed |=
                    prop_slider(ui, "Fade In (s)", &mut clip.fade_in_sec, 0.0..=5.0, 2).changed();
                changed |=
                    prop_slider(ui, "Fade Out (s)", &mut clip.fade_out_sec, 0.0..=5.0, 2).changed();
                changed |= prop_slider(ui, "Speed (×)", &mut clip.speed, 0.5..=2.0, 2).changed();
                changed |= prop_checkbox(ui, &mut clip.muted, "Mute Clip").changed();
            });
        }
    }

    property_card(ui, "TRACK MIXER", |ui| {
        if project.timeline.audio_tracks.is_empty() {
            ui.label(
                RichText::new("No audio tracks in timeline.")
                    .size(12.5)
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
                                                        .size(12.5)
                                                        .color(TEXT_PRIMARY),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );
                                },
                            );
                        });
                        changed |=
                            prop_slider(ui, "Gain", &mut track.volume, 0.0..=2.0, 2).changed();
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
