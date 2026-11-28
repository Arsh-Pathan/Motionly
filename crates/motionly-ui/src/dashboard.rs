use crate::icons::{draw_monitor_icon, draw_vu_meter, draw_window_icon};
use crate::theme::{
    BG_BASE, BG_CARD, BG_ELEVATED, BG_HOVER, BG_PANEL, BORDER_STRONG, BORDER_SUBTLE, DANGER,
    SUCCESS, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, accent_color, accent_contrast_fg,
    format_timecode,
};
use egui::{Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use motionly_capture::{AudioDeviceInfo, RecorderStats};
use motionly_core::{
    AccentTheme, CaptureSourceInfo, CaptureSourceKind, EncoderPreference, FpsPreset,
    RecordingSettings, ResolutionPreset,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFilter {
    All,
    Monitors,
    Windows,
}

pub enum DashboardAction {
    None,
    RefreshSources,
    StartRecording,
    PauseResume,
    StopRecording,
    OpenSettings,
    GoToEditor,
}

pub struct DashboardState {
    pub filter: SourceFilter,
    pub selected_source_id: Option<String>,
    pub preview_texture: Option<egui::TextureHandle>,
}

impl Default for DashboardState {
    fn default() -> Self {
        Self {
            filter: SourceFilter::All,
            selected_source_id: None,
            preview_texture: None,
        }
    }
}

/// Renders the 3-column Black & White pro capture studio dashboard using `egui::Panel` containers.
pub fn render_dashboard(
    ui: &mut egui::Ui,
    state: &mut DashboardState,
    sources: &[CaptureSourceInfo],
    sys_devices: &[AudioDeviceInfo],
    mic_devices: &[AudioDeviceInfo],
    settings: &mut RecordingSettings,
    is_recording: bool,
    stats: Option<&RecorderStats>,
    accent: AccentTheme,
    has_project_clips: bool,
) -> DashboardAction {
    let mut action = DashboardAction::None;
    let acc = accent_color(accent);
    let acc_fg = accent_contrast_fg(accent);

    if state.selected_source_id.is_none() {
        if let Some(first) = sources.first() {
            state.selected_source_id = Some(first.id.clone());
        }
    }

    let left_frame = egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .outer_margin(Margin {
            left: 0,
            right: 8,
            top: 0,
            bottom: 0,
        });

    let right_frame = egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .outer_margin(Margin {
            left: 8,
            right: 0,
            top: 0,
            bottom: 0,
        });

    let stage_frame = egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14));

    // 1. LEFT PANEL: Capture Sources
    egui::Panel::left("dash_left")
        .resizable(true)
        .default_size(300.0)
        .min_size(245.0)
        .max_size(420.0)
        .show_separator_line(false)
        .frame(left_frame)
        .show(ui, |ui| {
            render_sources_panel(ui, state, sources, is_recording, acc, acc_fg, &mut action);
        });

    // 2. RIGHT PANEL: Video Output, Smart Zoom & Audio Mixer
    egui::Panel::right("dash_right")
        .resizable(true)
        .default_size(320.0)
        .min_size(270.0)
        .max_size(430.0)
        .show_separator_line(false)
        .frame(right_frame)
        .show(ui, |ui| {
            render_settings_panel(
                ui,
                sys_devices,
                mic_devices,
                settings,
                is_recording,
                stats,
                accent,
                acc,
                acc_fg,
            );
        });

    // 3. CENTER PANEL: Capture Stage, Telemetry & Transport Controls
    egui::CentralPanel::default()
        .frame(stage_frame)
        .show(ui, |ui| {
            render_center_stage(
                ui,
                state,
                sources,
                settings,
                is_recording,
                stats,
                accent,
                acc,
                acc_fg,
                has_project_clips,
                &mut action,
            );
        });

    action
}

fn section_header(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .size(11.0)
            .strong()
            .color(TEXT_MUTED),
    );
}

fn render_sources_panel(
    ui: &mut egui::Ui,
    state: &mut DashboardState,
    sources: &[CaptureSourceInfo],
    is_recording: bool,
    acc: Color32,
    acc_fg: Color32,
    action: &mut DashboardAction,
) {
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());

        // Header Row
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            section_header(ui, "CAPTURE SOURCES");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let refresh_btn = egui::Button::new(
                    RichText::new("Refresh")
                        .size(11.5)
                        .color(if is_recording { TEXT_MUTED } else { TEXT_PRIMARY }),
                )
                .fill(BG_CARD)
                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(6))
                .min_size(Vec2::new(62.0, 24.0));

                if ui.add_enabled(!is_recording, refresh_btn).clicked() {
                    *action = DashboardAction::RefreshSources;
                }
            });
        });

        ui.add_space(10.0);

        // Segmented Filter Pill Bar
        egui::Frame::new()
            .fill(BG_BASE)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.columns(3, |cols| {
                    let filters = [
                        (SourceFilter::All, "All"),
                        (SourceFilter::Monitors, "Displays"),
                        (SourceFilter::Windows, "Windows"),
                    ];
                    for (col, (f, label)) in cols.iter_mut().zip(filters) {
                        let active = state.filter == f;
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(11.5)
                                .strong()
                                .color(if active { TEXT_PRIMARY } else { TEXT_MUTED }),
                        )
                        .fill(if active { BG_CARD } else { Color32::TRANSPARENT })
                        .stroke(if active {
                            Stroke::new(1.0, BORDER_STRONG)
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(col.available_width(), 26.0));

                        if col.add(btn).clicked() {
                            state.filter = f;
                        }
                    }
                });
            });

        ui.add_space(10.0);

        // Scrollable Source List
        egui::ScrollArea::vertical()
            .id_salt("dash_sources_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    let mut shown_count = 0usize;

                    for src in sources {
                        let match_filter = match state.filter {
                            SourceFilter::All => true,
                            SourceFilter::Monitors => {
                                matches!(src.kind, CaptureSourceKind::Monitor { .. })
                            }
                            SourceFilter::Windows => {
                                matches!(src.kind, CaptureSourceKind::Window { .. })
                            }
                        };
                        if !match_filter {
                            continue;
                        }
                        shown_count += 1;

                        let selected = state.selected_source_id.as_deref() == Some(&src.id);
                        let badge = match src.kind {
                            CaptureSourceKind::Monitor { .. } => "MON",
                            CaptureSourceKind::Window { .. } => "APP",
                        };

                        let card_fill = if selected { BG_HOVER } else { BG_CARD };
                        let card_stroke = if selected {
                            Stroke::new(1.0, BORDER_STRONG)
                        } else {
                            Stroke::new(1.0, BORDER_SUBTLE)
                        };

                        let frame_resp = egui::Frame::new()
                            .fill(card_fill)
                            .stroke(card_stroke)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin {
                                left: 12,
                                right: 10,
                                top: 9,
                                bottom: 9,
                            })
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width());

                                    // Row 1: Icon + Tag pill + truncated bold title
                                    ui.horizontal(|ui| {
                                        ui.set_width(ui.available_width());
                                        let (icon_r, _) = ui.allocate_exact_size(
                                            Vec2::new(14.0, 12.0),
                                            Sense::hover(),
                                        );
                                        let icon_col = if selected { acc } else { TEXT_SECONDARY };
                                        match src.kind {
                                            CaptureSourceKind::Monitor { .. } => {
                                                draw_monitor_icon(ui.painter(), icon_r, icon_col);
                                            }
                                            CaptureSourceKind::Window { .. } => {
                                                draw_window_icon(ui.painter(), icon_r, icon_col);
                                            }
                                        }

                                        let pill_fill = if selected { acc } else { BG_ELEVATED };
                                        let pill_fg = if selected { acc_fg } else { TEXT_SECONDARY };
                                        let pill_stroke = if selected {
                                            Stroke::NONE
                                        } else {
                                            Stroke::new(1.0, BORDER_SUBTLE)
                                        };

                                        egui::Frame::new()
                                            .fill(pill_fill)
                                            .stroke(pill_stroke)
                                            .corner_radius(CornerRadius::same(4))
                                            .inner_margin(Margin::symmetric(6, 2))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(badge)
                                                        .size(9.5)
                                                        .strong()
                                                        .monospace()
                                                        .color(pill_fg),
                                                );
                                            });

                                        ui.add_space(2.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&src.display_name)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(TEXT_PRIMARY),
                                            )
                                            .truncate(),
                                        );
                                    });

                                    ui.add_space(3.0);

                                    // Row 2: Truncated secondary detail
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&src.detail)
                                                .size(11.0)
                                                .color(TEXT_MUTED),
                                        )
                                        .truncate(),
                                    );
                                });
                            });

                        let rect = frame_resp.response.rect;
                        if selected {
                            let bar = Rect::from_min_max(
                                Pos2::new(rect.min.x + 1.5, rect.min.y + 7.0),
                                Pos2::new(rect.min.x + 3.5, rect.max.y - 7.0),
                            );
                            ui.painter().rect_filled(bar, CornerRadius::same(1), acc);
                        }

                        let mut click_resp = frame_resp.response.interact(Sense::click());
                        if !is_recording {
                            click_resp = click_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                        if click_resp.clicked() && !is_recording {
                            state.selected_source_id = Some(src.id.clone());
                        }

                        ui.add_space(6.0);
                    }

                    if shown_count == 0 {
                        egui::Frame::new()
                            .fill(BG_BASE)
                            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(16))
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new("No capture sources found")
                                            .size(12.5)
                                            .strong()
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("Switch filter or click Refresh")
                                            .size(11.0)
                                            .color(TEXT_MUTED),
                                    );
                                });
                            });
                    }
                });
            });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_center_stage(
    ui: &mut egui::Ui,
    state: &DashboardState,
    sources: &[CaptureSourceInfo],
    settings: &RecordingSettings,
    is_recording: bool,
    stats: Option<&RecorderStats>,
    accent: AccentTheme,
    acc: Color32,
    acc_fg: Color32,
    has_project_clips: bool,
    action: &mut DashboardAction,
) {
    let selected_src = sources
        .iter()
        .find(|s| Some(s.id.as_str()) == state.selected_source_id.as_deref());

    ui.vertical(|ui| {
        ui.set_width(ui.available_width());

        // Top Status Strip
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            let paused = stats.map(|s| s.paused).unwrap_or(false);

            if is_recording {
                let pulse = ((ui.input(|i| i.time) * 3.5).sin() * 0.5 + 0.5) as f32;
                let pill_stroke = if paused { BORDER_STRONG } else { DANGER };
                let pill_fill = if paused {
                    BG_CARD
                } else {
                    Color32::from_rgba_unmultiplied(244, 63, 94, 24)
                };

                egui::Frame::new()
                    .fill(pill_fill)
                    .stroke(Stroke::new(1.0, pill_stroke))
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if paused {
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                ui.painter().rect_filled(
                                    Rect::from_center_size(r.center() - Vec2::new(2.0, 0.0), Vec2::new(2.5, 8.0)),
                                    0.0,
                                    TEXT_PRIMARY,
                                );
                                ui.painter().rect_filled(
                                    Rect::from_center_size(r.center() + Vec2::new(2.0, 0.0), Vec2::new(2.5, 8.0)),
                                    0.0,
                                    TEXT_PRIMARY,
                                );
                                ui.label(
                                    RichText::new("PAUSED")
                                        .size(11.0)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                            } else {
                                let dot_col = Color32::from_rgba_unmultiplied(
                                    244,
                                    63,
                                    94,
                                    (140.0 + pulse * 115.0) as u8,
                                );
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 4.5, dot_col);
                                ui.label(
                                    RichText::new("REC LIVE")
                                        .size(11.0)
                                        .strong()
                                        .color(DANGER),
                                );
                            }
                        });
                    });
            } else {
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter().circle_filled(r.center(), 3.5, TEXT_MUTED);
                            ui.label(
                                RichText::new("STANDBY")
                                    .size(11.0)
                                    .strong()
                                    .color(TEXT_SECONDARY),
                            );
                        });
                    });

                ui.add_space(6.0);
                if let Some(src) = selected_src {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&src.display_name)
                                .size(12.0)
                                .color(TEXT_MUTED),
                        )
                        .truncate(),
                    );
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if has_project_clips && !is_recording {
                    let edit_btn = egui::Button::new(
                        RichText::new("Open Video Editor ->")
                            .size(12.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    )
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_STRONG))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(146.0, 28.0));

                    if ui.add(edit_btn).clicked() {
                        *action = DashboardAction::GoToEditor;
                    }
                }
            });
        });

        ui.add_space(10.0);

        // 16:9 Studio Stage Viewport
        let footer_reserve = 148.0;
        let stage_h = (ui.available_height() - footer_reserve).max(170.0);
        let stage_w = ui.available_width();
        let (stage_rect, _) =
            ui.allocate_exact_size(Vec2::new(stage_w, stage_h), Sense::hover());

        ui.painter()
            .rect_filled(stage_rect, CornerRadius::same(10), BG_BASE);
        ui.painter().rect_stroke(
            stage_rect,
            CornerRadius::same(10),
            Stroke::new(1.0, if is_recording { DANGER } else { BORDER_SUBTLE }),
            StrokeKind::Inside,
        );

        // Compute centered 16:9 viewport frame inside stage_rect
        let inner_pad = 16.0;
        let avail_w = (stage_rect.width() - inner_pad * 2.0).max(120.0);
        let avail_h = (stage_rect.height() - inner_pad * 2.0).max(80.0);
        let aspect_16_9 = 16.0 / 9.0;
        let (vp_w, vp_h) = if avail_w / avail_h > aspect_16_9 {
            (avail_h * aspect_16_9, avail_h)
        } else {
            (avail_w, avail_w / aspect_16_9)
        };
        let vp_rect = Rect::from_center_size(stage_rect.center(), Vec2::new(vp_w, vp_h));

        if is_recording {
            if let Some(tex) = &state.preview_texture {
                let tsize = tex.size_vec2();
                let scale = (stage_rect.width() / tsize.x.max(1.0))
                    .min(stage_rect.height() / tsize.y.max(1.0));
                let draw_size = tsize * scale;
                let draw_rect = Rect::from_center_size(stage_rect.center(), draw_size);
                ui.painter().image(
                    tex.id(),
                    draw_rect,
                    Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                ui.painter().text(
                    stage_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Capturing frames on GPU...",
                    egui::FontId::proportional(14.5),
                    TEXT_SECONDARY,
                );
            }

            // Live Corner Badge: FPS + HW/SW
            let live_fps = stats
                .map(|s| s.current_fps)
                .unwrap_or_else(|| settings.fps.as_u32() as f32);
            let enc_tag = if stats.map(|s| s.using_hardware_encoder).unwrap_or(false) {
                "HW"
            } else {
                "SW"
            };
            let badge_text = format!("{live_fps:.0} FPS • {enc_tag}");
            let badge_rect = Rect::from_min_size(
                Pos2::new(stage_rect.max.x - 112.0, stage_rect.min.y + 10.0),
                Vec2::new(100.0, 22.0),
            );
            ui.painter().rect_filled(
                badge_rect,
                CornerRadius::same(5),
                Color32::from_rgba_unmultiplied(9, 9, 11, 215),
            );
            ui.painter().rect_stroke(
                badge_rect,
                CornerRadius::same(5),
                Stroke::new(1.0, BORDER_STRONG),
                StrokeKind::Inside,
            );
            ui.painter().text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                badge_text,
                egui::FontId::monospace(10.5),
                TEXT_PRIMARY,
            );
        } else {
            // Subtle 16:9 Studio Monitor Bay + Corner Reticles
            ui.painter()
                .rect_filled(vp_rect, CornerRadius::same(8), BG_PANEL);
            ui.painter().rect_stroke(
                vp_rect,
                CornerRadius::same(8),
                Stroke::new(1.0, BORDER_SUBTLE),
                StrokeKind::Inside,
            );
            draw_corner_reticles(ui.painter(), vp_rect.shrink(8.0), 12.0, BORDER_STRONG);

            if let Some(src) = selected_src {
                let (sw, sh) = match src.kind {
                    CaptureSourceKind::Monitor { width, height, .. } => (width, height),
                    CaptureSourceKind::Window { width, height, .. } => (width, height),
                };
                let (ow, oh) = settings.resolution.dimensions(sw, sh);
                let enc_short = match settings.encoder {
                    EncoderPreference::Auto => "GPU AUTO",
                    EncoderPreference::HardwarePreferred => "GPU HW",
                    EncoderPreference::Software => "CPU SW",
                };

                let card_rect = vp_rect.shrink2(Vec2::new(22.0, 14.0));
                let mut child_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(card_rect)
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                child_ui.vertical_centered(|ui| {
                    let top_pad = ((card_rect.height() - 132.0) * 0.5).max(4.0);
                    ui.add_space(top_pad);

                    // Minimalist Wireframe Monitor / Window Silhouette
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::new(44.0, 30.0), Sense::hover());
                    match src.kind {
                        CaptureSourceKind::Monitor { .. } => {
                            draw_monitor_icon(ui.painter(), icon_rect, acc);
                        }
                        CaptureSourceKind::Window { .. } => {
                            draw_window_icon(ui.painter(), icon_rect, acc);
                        }
                    }

                    ui.add_space(10.0);

                    // Selected Source Name (cleanly truncated)
                    ui.add(
                        egui::Label::new(
                            RichText::new(&src.display_name)
                                .size(17.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                        )
                        .truncate(),
                    );

                    ui.add_space(8.0);

                    // Output Spec Badge Row
                    let res_badge = format!("{ow}×{oh}");
                    let fps_badge = format!("{} FPS", settings.fps.as_u32());
                    let br_badge = format!("{} Mbps", settings.bitrate_mbps);
                    let badges = [res_badge, fps_badge, br_badge, enc_short.to_string()];

                    let total_badges_w = badges.iter().map(|b| b.len() as f32 * 6.8 + 18.0).sum::<f32>()
                        + (badges.len().saturating_sub(1) as f32) * 6.0;
                    ui.allocate_ui(Vec2::new(total_badges_w.min(card_rect.width()), 24.0), |ui| {
                        ui.horizontal(|ui| {
                            for b in &badges {
                                egui::Frame::new()
                                    .fill(BG_CARD)
                                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(7, 3))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(b)
                                                .size(10.5)
                                                .strong()
                                                .monospace()
                                                .color(TEXT_SECONDARY),
                                        );
                                    });
                            }
                        });
                    });

                    ui.add_space(10.0);

                    // Hotkey Hint
                    ui.label(
                        RichText::new(format!(
                            "Press {} to Start Recording",
                            settings.hotkeys.start_stop.label()
                        ))
                        .size(11.5)
                        .color(TEXT_MUTED),
                    );
                });
            } else {
                ui.painter().text(
                    vp_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Select a display or window to capture",
                    egui::FontId::proportional(14.5),
                    TEXT_MUTED,
                );
            }
        }

        ui.add_space(12.0);

        // 4-Column Telemetry Strip
        ui.columns(4, |cols| {
            let elapsed = stats
                .map(|s| format_timecode(s.elapsed_sec))
                .unwrap_or_else(|| "00:00.00".into());
            let fps_str = stats
                .map(|s| format!("{:.1}", s.current_fps))
                .unwrap_or_else(|| format!("{:.1}", settings.fps.as_u32() as f32));
            let frames_str = stats
                .map(|s| format!("{} frames", s.frames_encoded))
                .unwrap_or_else(|| "0 frames".into());
            let drops = stats.map(|s| s.dropped_frames).unwrap_or(0);
            let drops_str = format!("{drops}");
            let drops_col = if drops > 0 { DANGER } else { TEXT_SECONDARY };
            let fps_col = if is_recording { SUCCESS } else { TEXT_PRIMARY };

            stat_tile(&mut cols[0], "DURATION", &elapsed, TEXT_PRIMARY);
            stat_tile(&mut cols[1], "LIVE FPS", &fps_str, fps_col);
            stat_tile(
                &mut cols[2],
                "ENCODED",
                &frames_str,
                if accent == AccentTheme::Monochrome {
                    TEXT_PRIMARY
                } else {
                    acc
                },
            );
            stat_tile(&mut cols[3], "DROPPED", &drops_str, drops_col);
        });

        ui.add_space(14.0);

        // Action Footer
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());

            if !is_recording {
                let rec_label = format!(
                    "Start Recording ({})",
                    settings.hotkeys.start_stop.label()
                );
                if primary_record_button(
                    ui,
                    selected_src.is_some(),
                    &rec_label,
                    acc,
                    acc_fg,
                )
                .clicked()
                {
                    *action = DashboardAction::StartRecording;
                }
            } else {
                let paused = stats.map(|s| s.paused).unwrap_or(false);
                let pause_label = if paused {
                    format!("Resume ({})", settings.hotkeys.pause_resume.label())
                } else {
                    format!("Pause ({})", settings.hotkeys.pause_resume.label())
                };
                let p_btn = egui::Button::new(
                    RichText::new(pause_label)
                        .size(13.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                )
                .fill(BG_CARD)
                .stroke(Stroke::new(1.0, BORDER_STRONG))
                .corner_radius(CornerRadius::same(9))
                .min_size(Vec2::new(144.0, 42.0));

                if ui.add(p_btn).clicked() {
                    *action = DashboardAction::PauseResume;
                }

                ui.add_space(4.0);

                let stop_btn = egui::Button::new(
                    RichText::new(format!(
                        "Stop & Edit ({})",
                        settings.hotkeys.start_stop.label()
                    ))
                    .size(13.5)
                    .strong()
                    .color(Color32::WHITE),
                )
                .fill(DANGER)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(9))
                .min_size(Vec2::new(186.0, 42.0));

                if ui.add(stop_btn).clicked() {
                    *action = DashboardAction::StopRecording;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let cfg_btn = egui::Button::new(
                    RichText::new("Hotkeys & Output")
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                )
                .fill(BG_CARD)
                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(132.0, 36.0));

                if ui.add(cfg_btn).clicked() {
                    *action = DashboardAction::OpenSettings;
                }
            });
        });
    });
}

fn primary_record_button(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &str,
    fill: Color32,
    fg: Color32,
) -> egui::Response {
    let desired = Vec2::new(236.0, 42.0);
    let (rect, mut resp) = ui.allocate_exact_size(
        desired,
        if enabled { Sense::click() } else { Sense::hover() },
    );
    if enabled {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }

    let bg = if !enabled {
        BG_CARD
    } else if resp.is_pointer_button_down_on() {
        Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 210)
    } else if resp.hovered() {
        Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 238)
    } else {
        fill
    };
    let text_col = if enabled { fg } else { TEXT_MUTED };

    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), bg);
    if !enabled {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, BORDER_SUBTLE),
            StrokeKind::Inside,
        );
    }

    let dot_center = Pos2::new(rect.min.x + 22.0, rect.center().y);
    ui.painter().circle_filled(
        dot_center,
        4.5,
        if enabled { DANGER } else { TEXT_MUTED },
    );

    ui.painter().text(
        Pos2::new(rect.center().x + 8.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(14.0),
        text_col,
    );

    resp
}

fn draw_corner_reticles(painter: &egui::Painter, rect: Rect, len: f32, color: Color32) {
    let s = Stroke::new(1.2, color);
    // Top-left
    painter.line_segment([rect.min, Pos2::new(rect.min.x + len, rect.min.y)], s);
    painter.line_segment([rect.min, Pos2::new(rect.min.x, rect.min.y + len)], s);
    // Top-right
    let tr = Pos2::new(rect.max.x, rect.min.y);
    painter.line_segment([tr, Pos2::new(tr.x - len, tr.y)], s);
    painter.line_segment([tr, Pos2::new(tr.x, tr.y + len)], s);
    // Bottom-left
    let bl = Pos2::new(rect.min.x, rect.max.y);
    painter.line_segment([bl, Pos2::new(bl.x + len, bl.y)], s);
    painter.line_segment([bl, Pos2::new(bl.x, bl.y - len)], s);
    // Bottom-right
    painter.line_segment([rect.max, Pos2::new(rect.max.x - len, rect.max.y)], s);
    painter.line_segment([rect.max, Pos2::new(rect.max.x, rect.max.y - len)], s);
}

fn stat_tile(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(label).size(10.0).strong().color(TEXT_MUTED));
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(value)
                            .size(14.5)
                            .strong()
                            .monospace()
                            .color(color),
                    )
                    .truncate(),
                );
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_settings_panel(
    ui: &mut egui::Ui,
    sys_devices: &[AudioDeviceInfo],
    mic_devices: &[AudioDeviceInfo],
    settings: &mut RecordingSettings,
    is_recording: bool,
    stats: Option<&RecorderStats>,
    accent: AccentTheme,
    acc: Color32,
    acc_fg: Color32,
) {
    egui::ScrollArea::vertical()
        .id_salt("dash_right_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());

                // SECTION 1: VIDEO OUTPUT
                section_header(ui, "VIDEO OUTPUT");
                ui.add_space(6.0);

                ui.add_enabled_ui(!is_recording, |ui| {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());

                                ui.label(
                                    RichText::new("Resolution")
                                        .size(11.5)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(3.0);
                                egui::ComboBox::from_id_salt("rec_res")
                                    .width(ui.available_width())
                                    .selected_text(settings.resolution.label())
                                    .show_ui(ui, |ui| {
                                        for r in [
                                            ResolutionPreset::Native,
                                            ResolutionPreset::P1080,
                                            ResolutionPreset::P1440,
                                            ResolutionPreset::P4K,
                                        ] {
                                            if ui
                                                .selectable_value(
                                                    &mut settings.resolution,
                                                    r,
                                                    r.label(),
                                                )
                                                .clicked()
                                            {
                                                settings.bitrate_mbps = r.recommended_bitrate_mbps();
                                            }
                                        }
                                    });

                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Frame Rate")
                                        .size(11.5)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(3.0);
                                egui::Frame::new()
                                    .fill(BG_BASE)
                                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(7))
                                    .inner_margin(Margin::same(3))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.columns(3, |cols| {
                                            let presets = [
                                                (FpsPreset::Fps30, "30"),
                                                (FpsPreset::Fps60, "60"),
                                                (FpsPreset::Fps120, "120"),
                                            ];
                                            for (col, (f, label)) in cols.iter_mut().zip(presets) {
                                                let active = settings.fps == f;
                                                let btn = egui::Button::new(
                                                    RichText::new(label)
                                                        .size(12.0)
                                                        .strong()
                                                        .monospace()
                                                        .color(if active {
                                                            acc_fg
                                                        } else {
                                                            TEXT_MUTED
                                                        }),
                                                )
                                                .fill(if active {
                                                    acc
                                                } else {
                                                    Color32::TRANSPARENT
                                                })
                                                .stroke(Stroke::NONE)
                                                .corner_radius(CornerRadius::same(5))
                                                .min_size(Vec2::new(col.available_width(), 24.0));

                                                if col.add(btn).clicked() {
                                                    settings.fps = f;
                                                }
                                            }
                                        });
                                    });

                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new("Bitrate")
                                            .size(11.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} Mbps",
                                                    settings.bitrate_mbps
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .monospace()
                                                .color(TEXT_PRIMARY),
                                            );
                                        },
                                    );
                                });
                                ui.spacing_mut().slider_width = ui.available_width();
                                ui.add(
                                    egui::Slider::new(&mut settings.bitrate_mbps, 8..=80)
                                        .show_value(false),
                                );

                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Hardware Encoder")
                                        .size(11.5)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(3.0);
                                egui::ComboBox::from_id_salt("rec_enc")
                                    .width(ui.available_width())
                                    .selected_text(settings.encoder.label())
                                    .show_ui(ui, |ui| {
                                        for e in [
                                            EncoderPreference::Auto,
                                            EncoderPreference::HardwarePreferred,
                                            EncoderPreference::Software,
                                        ] {
                                            ui.selectable_value(&mut settings.encoder, e, e.label());
                                        }
                                    });
                            });
                        });
                });

                ui.add_space(14.0);

                // SECTION 2: SMART MOUSE & AUTO-ZOOM
                section_header(ui, "SMART MOUSE & AUTO-ZOOM");
                ui.add_space(6.0);

                ui.add_enabled_ui(!is_recording, |ui| {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                ui.checkbox(
                                    &mut settings.auto_zoom_enabled,
                                    "Auto-Zoom on clicks & focus",
                                );
                                ui.add_space(4.0);
                                ui.checkbox(
                                    &mut settings.capture_cursor,
                                    "Show OS cursor in video",
                                );
                            });
                        });
                });

                ui.add_space(14.0);

                // SECTION 3: AUDIO MIXER
                section_header(ui, "AUDIO MIXER");
                ui.add_space(6.0);

                // System Audio Card
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());

                            ui.horizontal(|ui| {
                                ui.set_width(ui.available_width());
                                ui.add_enabled_ui(!is_recording, |ui| {
                                    ui.checkbox(&mut settings.record_system_audio, "System Audio");
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let on = settings.record_system_audio;
                                        ui.label(
                                            RichText::new(if on { "ACTIVE" } else { "MUTED" })
                                                .size(10.0)
                                                .strong()
                                                .monospace()
                                                .color(if on { SUCCESS } else { TEXT_MUTED }),
                                        );
                                    },
                                );
                            });

                            if settings.record_system_audio {
                                ui.add_space(4.0);
                                ui.add_enabled_ui(!is_recording, |ui| {
                                    let cur_name = sys_devices
                                        .iter()
                                        .find(|d| {
                                            settings.system_audio_device_id.as_deref() == Some(&d.id)
                                        })
                                        .map(|d| d.name.as_str())
                                        .unwrap_or("Default Output (Loopback)");

                                    egui::ComboBox::from_id_salt("sys_dev")
                                        .width(ui.available_width())
                                        .selected_text(cur_name)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut settings.system_audio_device_id,
                                                None,
                                                "Default Output (Loopback)",
                                            );
                                            for d in sys_devices {
                                                ui.selectable_value(
                                                    &mut settings.system_audio_device_id,
                                                    Some(d.id.clone()),
                                                    &d.name,
                                                );
                                            }
                                        });
                                });
                            }

                            ui.add_space(6.0);
                            let sys_lv = if settings.record_system_audio {
                                stats
                                    .map(|s| {
                                        (s.system_level.peak_left + s.system_level.peak_right) * 0.5
                                    })
                                    .unwrap_or(0.0)
                            } else {
                                0.0
                            };
                            let (vu_rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 10.0),
                                Sense::hover(),
                            );
                            let vu_col = if accent == AccentTheme::Monochrome {
                                TEXT_PRIMARY
                            } else {
                                acc
                            };
                            draw_vu_meter(ui.painter(), vu_rect, sys_lv, vu_col);
                        });
                    });

                ui.add_space(8.0);

                // Microphone Card
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());

                            ui.horizontal(|ui| {
                                ui.set_width(ui.available_width());
                                ui.add_enabled_ui(!is_recording, |ui| {
                                    ui.checkbox(&mut settings.record_mic_audio, "Microphone");
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let on = settings.record_mic_audio;
                                        ui.label(
                                            RichText::new(if on { "ACTIVE" } else { "MUTED" })
                                                .size(10.0)
                                                .strong()
                                                .monospace()
                                                .color(if on { SUCCESS } else { TEXT_MUTED }),
                                        );
                                    },
                                );
                            });

                            if settings.record_mic_audio {
                                ui.add_space(4.0);
                                ui.add_enabled_ui(!is_recording, |ui| {
                                    let cur_name = mic_devices
                                        .iter()
                                        .find(|d| {
                                            settings.mic_audio_device_id.as_deref() == Some(&d.id)
                                        })
                                        .map(|d| d.name.as_str())
                                        .unwrap_or("Default Microphone");

                                    egui::ComboBox::from_id_salt("mic_dev")
                                        .width(ui.available_width())
                                        .selected_text(cur_name)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut settings.mic_audio_device_id,
                                                None,
                                                "Default Microphone",
                                            );
                                            for d in mic_devices {
                                                ui.selectable_value(
                                                    &mut settings.mic_audio_device_id,
                                                    Some(d.id.clone()),
                                                    &d.name,
                                                );
                                            }
                                        });
                                });
                            }

                            ui.add_space(6.0);
                            let mic_lv = if settings.record_mic_audio {
                                stats
                                    .map(|s| (s.mic_level.peak_left + s.mic_level.peak_right) * 0.5)
                                    .unwrap_or(0.0)
                            } else {
                                0.0
                            };
                            let (vu_rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 10.0),
                                Sense::hover(),
                            );
                            draw_vu_meter(ui.painter(), vu_rect, mic_lv, SUCCESS);
                        });
                    });

                ui.add_space(8.0);

                ui.add_enabled_ui(!is_recording, |ui| {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                ui.checkbox(
                                    &mut settings.separate_audio_tracks,
                                    "Separate System & Mic tracks",
                                );
                            });
                        });
                });
            });
        });
}
