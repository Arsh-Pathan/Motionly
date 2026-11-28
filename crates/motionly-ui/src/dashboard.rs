use crate::icons::draw_vu_meter;
use crate::theme::{
    BG_BASE, BG_CARD, BG_ELEVATED, BORDER_SUBTLE, DANGER, SUCCESS, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, accent_color, accent_soft, format_timecode,
};
use egui::{Color32, RichText, Stroke, Vec2};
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

    if state.selected_source_id.is_none() {
        if let Some(first) = sources.first() {
            state.selected_source_id = Some(first.id.clone());
        }
    }

    let avail = ui.available_size();
    let left_w = (avail.x * 0.27).clamp(250.0, 340.0);
    let right_w = (avail.x * 0.28).clamp(260.0, 360.0);
    let center_w = (avail.x - left_w - right_w - 24.0).max(320.0);

    ui.horizontal_top(|ui| {
        // LEFT COLUMN: Capture Sources
        egui::Frame::new()
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(12.0)
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(left_w);
                ui.set_min_height((avail.y - 20.0).max(400.0));

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Capture Sources")
                            .size(14.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(!is_recording, egui::Button::new("Refresh")).clicked() {
                            action = DashboardAction::RefreshSources;
                        }
                    });
                });
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.selectable_value(&mut state.filter, SourceFilter::All, "All");
                    ui.selectable_value(&mut state.filter, SourceFilter::Monitors, "Displays");
                    ui.selectable_value(&mut state.filter, SourceFilter::Windows, "Windows / Games");
                });
                ui.add_space(6.0);

                egui::ScrollArea::vertical()
                    .max_height((avail.y - 120.0).max(260.0))
                    .show(ui, |ui| {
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

                            let selected = state.selected_source_id.as_deref() == Some(&src.id);
                            let badge = match src.kind {
                                CaptureSourceKind::Monitor { .. } => "DISPLAY",
                                CaptureSourceKind::Window { .. } => "WINDOW",
                            };

                            let card_fill = if selected {
                                accent_soft(accent, 36)
                            } else {
                                BG_CARD
                            };
                            let card_stroke = if selected {
                                Stroke::new(1.5, acc)
                            } else {
                                Stroke::new(1.0, BORDER_SUBTLE)
                            };

                            let resp = egui::Frame::new()
                                .fill(card_fill)
                                .stroke(card_stroke)
                                .corner_radius(9.0)
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        egui::Frame::new()
                                            .fill(if selected { acc } else { Color32::from_rgb(42, 49, 70) })
                                            .corner_radius(4.0)
                                            .inner_margin(egui::Margin::symmetric(6, 2))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(badge)
                                                        .size(9.5)
                                                        .strong()
                                                        .color(Color32::WHITE),
                                                );
                                            });
                                        ui.label(
                                            RichText::new(&src.display_name)
                                                .strong()
                                                .size(12.5)
                                                .color(TEXT_PRIMARY),
                                        );
                                    });
                                    ui.label(
                                        RichText::new(&src.detail)
                                            .size(11.0)
                                            .color(TEXT_MUTED),
                                    );
                                })
                                .response
                                .interact(egui::Sense::click());

                            if resp.clicked() && !is_recording {
                                state.selected_source_id = Some(src.id.clone());
                            }
                            ui.add_space(4.0);
                        }
                    });
            });

        ui.add_space(8.0);

        // CENTER STAGE: Live Preview + Record Controls + Telemetry
        egui::Frame::new()
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(12.0)
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.set_width(center_w);
                ui.set_min_height((avail.y - 20.0).max(400.0));

                let selected_src = sources
                    .iter()
                    .find(|s| Some(s.id.as_str()) == state.selected_source_id.as_deref());

                // Header bar
                ui.horizontal(|ui| {
                    if is_recording {
                        let pulse = ((ui.input(|i| i.time) * 3.0).sin() * 0.5 + 0.5) as f32;
                        let dot_col = Color32::from_rgba_unmultiplied(
                            244,
                            63,
                            94,
                            (130.0 + pulse * 125.0) as u8,
                        );
                        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 5.5, dot_col);
                        ui.label(
                            RichText::new(if stats.map(|s| s.paused).unwrap_or(false) {
                                "PAUSED"
                            } else {
                                "RECORDING LIVE"
                            })
                            .strong()
                            .color(DANGER),
                        );
                    } else {
                        ui.label(
                            RichText::new("Ready to Capture")
                                .size(15.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if has_project_clips && !is_recording {
                            if ui.button("Open Timeline Editor ->").clicked() {
                                action = DashboardAction::GoToEditor;
                            }
                        }
                    });
                });

                ui.add_space(8.0);

                // Stage Preview Canvas
                let stage_h = (avail.y - 255.0).clamp(200.0, 440.0);
                let (stage_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), stage_h), egui::Sense::hover());
                ui.painter().rect_filled(stage_rect, 10.0, BG_BASE);
                ui.painter().rect_stroke(
                    stage_rect,
                    10.0,
                    Stroke::new(1.0, if is_recording { DANGER } else { BORDER_SUBTLE }),
                    egui::StrokeKind::Inside,
                );

                if is_recording {
                    if let Some(tex) = &state.preview_texture {
                        let tsize = tex.size_vec2();
                        let scale = (stage_rect.width() / tsize.x.max(1.0))
                            .min(stage_rect.height() / tsize.y.max(1.0));
                        let draw_size = tsize * scale;
                        let draw_rect = egui::Rect::from_center_size(stage_rect.center(), draw_size);
                        ui.painter().image(
                            tex.id(),
                            draw_rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter().text(
                            stage_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Capturing frames on GPU...",
                            egui::FontId::proportional(15.0),
                            TEXT_SECONDARY,
                        );
                    }
                } else if let Some(src) = selected_src {
                    let (sw, sh) = match src.kind {
                        CaptureSourceKind::Monitor { width, height, .. } => (width, height),
                        CaptureSourceKind::Window { width, height, .. } => (width, height),
                    };
                    let (ow, oh) = settings.resolution.dimensions(sw, sh);
                    let center = stage_rect.center();
                    ui.painter().text(
                        center - Vec2::new(0.0, 26.0),
                        egui::Align2::CENTER_CENTER,
                        &src.display_name,
                        egui::FontId::proportional(20.0),
                        TEXT_PRIMARY,
                    );
                    ui.painter().text(
                        center + Vec2::new(0.0, 2.0),
                        egui::Align2::CENTER_CENTER,
                        format!(
                            "Source: {sw}×{sh}  ->  Output: {ow}×{oh} @ {} FPS",
                            settings.fps.as_u32()
                        ),
                        egui::FontId::proportional(13.5),
                        acc,
                    );
                    ui.painter().text(
                        center + Vec2::new(0.0, 28.0),
                        egui::Align2::CENTER_CENTER,
                        format!(
                            "WGC Direct3D11 Capture • {} • Hotkey: {}",
                            settings.encoder.label(),
                            settings.hotkeys.start_stop.label()
                        ),
                        egui::FontId::proportional(12.0),
                        TEXT_MUTED,
                    );
                } else {
                    ui.painter().text(
                        stage_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Select a display or window to capture",
                        egui::FontId::proportional(15.0),
                        TEXT_MUTED,
                    );
                }

                ui.add_space(12.0);

                // Telemetry Cards Row
                ui.columns(4, |cols| {
                    let elapsed = stats.map(|s| format_timecode(s.elapsed_sec)).unwrap_or_else(|| "00:00.00".into());
                    let fps_str = stats.map(|s| format!("{:.1}", s.current_fps)).unwrap_or_else(|| format!("{}", settings.fps.as_u32()));
                    let frames_str = stats.map(|s| format!("{}", s.frames_encoded)).unwrap_or_else(|| "0".into());
                    let drops_str = stats.map(|s| format!("{}", s.dropped_frames)).unwrap_or_else(|| "0".into());

                    stat_tile(&mut cols[0], "Elapsed", &elapsed, TEXT_PRIMARY);
                    stat_tile(&mut cols[1], "Live FPS", &fps_str, SUCCESS);
                    stat_tile(&mut cols[2], "Frames", &frames_str, acc);
                    stat_tile(&mut cols[3], "Dropped", &drops_str, TEXT_SECONDARY);
                });

                ui.add_space(14.0);

                // Primary Action Buttons
                ui.horizontal(|ui| {
                    if !is_recording {
                        let rec_btn = egui::Button::new(
                            RichText::new(format!(
                                "Start Recording ({})",
                                settings.hotkeys.start_stop.label()
                            ))
                            .size(15.0)
                            .strong()
                            .color(Color32::WHITE),
                        )
                        .fill(acc)
                        .min_size(Vec2::new(220.0, 42.0))
                        .corner_radius(10.0);

                        if ui.add_enabled(selected_src.is_some(), rec_btn).clicked() {
                            action = DashboardAction::StartRecording;
                        }
                    } else {
                        let paused = stats.map(|s| s.paused).unwrap_or(false);
                        let p_btn = egui::Button::new(
                            RichText::new(if paused {
                                format!("Resume ({})", settings.hotkeys.pause_resume.label())
                            } else {
                                format!("Pause ({})", settings.hotkeys.pause_resume.label())
                            })
                            .size(14.0)
                            .strong(),
                        )
                        .min_size(Vec2::new(140.0, 42.0))
                        .corner_radius(10.0);
                        if ui.add(p_btn).clicked() {
                            action = DashboardAction::PauseResume;
                        }

                        let stop_btn = egui::Button::new(
                            RichText::new(format!(
                                "Stop & Edit ({})",
                                settings.hotkeys.start_stop.label()
                            ))
                            .size(14.5)
                            .strong()
                            .color(Color32::WHITE),
                        )
                        .fill(DANGER)
                        .min_size(Vec2::new(190.0, 42.0))
                        .corner_radius(10.0);
                        if ui.add(stop_btn).clicked() {
                            action = DashboardAction::StopRecording;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Hotkeys & Output...").clicked() {
                            action = DashboardAction::OpenSettings;
                        }
                    });
                });
            });

        ui.add_space(8.0);

        // RIGHT COLUMN: Video, Audio & Smart Auto-Zoom Config
        egui::Frame::new()
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(12.0)
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(right_w);
                ui.set_min_height((avail.y - 20.0).max(400.0));

                egui::ScrollArea::vertical()
                    .max_height((avail.y - 40.0).max(360.0))
                    .show(ui, |ui| {
                        ui.add_enabled_ui(!is_recording, |ui| {
                            ui.label(
                                RichText::new("Video Output")
                                    .size(14.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(4.0);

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
                                        if ui.selectable_value(&mut settings.resolution, r, r.label()).clicked() {
                                            settings.bitrate_mbps = r.recommended_bitrate_mbps();
                                        }
                                    }
                                });

                            ui.horizontal(|ui| {
                                for f in [FpsPreset::Fps30, FpsPreset::Fps60, FpsPreset::Fps120] {
                                    ui.selectable_value(&mut settings.fps, f, f.label());
                                }
                            });

                            ui.add(
                                egui::Slider::new(&mut settings.bitrate_mbps, 8..=80)
                                    .text("Bitrate (Mbps)"),
                            );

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

                            ui.add_space(10.0);
                            ui.separator();
                            ui.label(
                                RichText::new("Smart Mouse & Auto-Zoom")
                                    .size(14.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.checkbox(
                                &mut settings.auto_zoom_enabled,
                                "Auto-generate cinematic cursor zoom",
                            );
                            ui.checkbox(
                                &mut settings.capture_cursor,
                                "Show OS cursor in video",
                            );

                            ui.add_space(10.0);
                            ui.separator();
                            ui.label(
                                RichText::new("Audio Tracks (Separate)")
                                    .size(14.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );

                            ui.checkbox(&mut settings.record_system_audio, "Capture System Audio");
                            if settings.record_system_audio {
                                let cur_name = sys_devices
                                    .iter()
                                    .find(|d| settings.system_audio_device_id.as_deref() == Some(&d.id))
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
                            }
                        });

                        // Live VU Meters remain visible while recording!
                        let sys_lv = stats
                            .map(|s| (s.system_level.peak_left + s.system_level.peak_right) * 0.5)
                            .unwrap_or(0.0);
                        let (r1, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), egui::Sense::hover());
                        draw_vu_meter(ui.painter(), r1, sys_lv, acc);

                        ui.add_space(6.0);
                        ui.add_enabled_ui(!is_recording, |ui| {
                            ui.checkbox(&mut settings.record_mic_audio, "Capture Microphone");
                            if settings.record_mic_audio {
                                let cur_name = mic_devices
                                    .iter()
                                    .find(|d| settings.mic_audio_device_id.as_deref() == Some(&d.id))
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
                            }
                        });
                        let mic_lv = stats
                            .map(|s| (s.mic_level.peak_left + s.mic_level.peak_right) * 0.5)
                            .unwrap_or(0.0);
                        let (r2, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), egui::Sense::hover());
                        draw_vu_meter(ui.painter(), r2, mic_lv, SUCCESS);

                        ui.add_space(6.0);
                        ui.add_enabled_ui(!is_recording, |ui| {
                            ui.checkbox(
                                &mut settings.separate_audio_tracks,
                                "Keep System & Mic on separate timeline tracks",
                            );
                        });
                    });
            });
    });

    action
}

fn stat_tile(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(label).size(11.0).color(TEXT_MUTED));
            ui.label(RichText::new(value).size(15.5).strong().monospace().color(color));
        });
}
