use crate::theme::{
    BG_CARD, BG_ELEVATED, BORDER_STRONG, BORDER_SUBTLE, DANGER, SUCCESS, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, accent_color, accent_contrast_fg, pill_button, section_header,
};
use egui::{Color32, CornerRadius, Margin, RichText, Stroke};
use motionly_core::{
    AccentTheme, ExportSettings, FpsPreset, KeyCombo, RecordingSettings, ResolutionPreset, vk_name,
};
use motionly_media::ExportProgress;

pub struct ExportModalState {
    pub open: bool,
    pub active_progress: Option<ExportProgress>,
}

impl Default for ExportModalState {
    fn default() -> Self {
        Self {
            open: false,
            active_progress: None,
        }
    }
}

pub enum ExportModalAction {
    None,
    StartExport,
    CancelExport,
    BrowseOutput,
    OpenOutputFolder(std::path::PathBuf),
}

pub fn show_export_modal(
    ctx: &egui::Context,
    state: &mut ExportModalState,
    settings: &mut ExportSettings,
    accent: AccentTheme,
) -> ExportModalAction {
    if !state.open {
        return ExportModalAction::None;
    }

    let mut action = ExportModalAction::None;
    let mut keep_open = state.open;
    let mut close_clicked = false;
    let acc = accent_color(accent);
    let cta_fg = accent_contrast_fg(accent);

    egui::Window::new("Export Video")
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(520.0)
        .show(ctx, |ui| {
            ui.set_width(492.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Render timeline with GPU shaders & H.264 / AAC")
                        .color(TEXT_SECONDARY)
                        .size(12.0),
                );
                ui.add_space(10.0);

                let is_running = state
                    .active_progress
                    .as_ref()
                    .map(|p| !p.done)
                    .unwrap_or(false);

                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(464.0);
                        ui.vertical(|ui| {
                            ui.add_enabled_ui(!is_running, |ui| {
                                section_header(ui, "Output & Encoding");
                                ui.add_space(4.0);
                                egui::Grid::new("export_grid")
                                    .num_columns(2)
                                    .spacing([16.0, 12.0])
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("Output File").color(TEXT_SECONDARY));
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(&mut settings.output_path)
                                                    .desired_width(240.0),
                                            );
                                            if ui.button("Browse...").clicked() {
                                                action = ExportModalAction::BrowseOutput;
                                            }
                                        });
                                        ui.end_row();

                                        ui.label(RichText::new("Resolution").color(TEXT_SECONDARY));
                                        egui::ComboBox::from_id_salt("exp_res")
                                            .width(190.0)
                                            .selected_text(settings.resolution.label())
                                            .show_ui(ui, |ui| {
                                                for r in [
                                                    ResolutionPreset::P1080,
                                                    ResolutionPreset::P1440,
                                                    ResolutionPreset::P4K,
                                                    ResolutionPreset::Native,
                                                ] {
                                                    if ui
                                                        .selectable_value(
                                                            &mut settings.resolution,
                                                            r,
                                                            r.label(),
                                                        )
                                                        .clicked()
                                                    {
                                                        settings.bitrate_mbps =
                                                            r.recommended_bitrate_mbps();
                                                    }
                                                }
                                            });
                                        ui.end_row();

                                        ui.label(RichText::new("Frame Rate").color(TEXT_SECONDARY));
                                        ui.horizontal(|ui| {
                                            for f in
                                                [FpsPreset::Fps30, FpsPreset::Fps60, FpsPreset::Fps120]
                                            {
                                                if ui
                                                    .add(pill_button(
                                                        f.label(),
                                                        settings.fps == f,
                                                        accent,
                                                    ))
                                                    .clicked()
                                                {
                                                    settings.fps = f;
                                                }
                                            }
                                        });
                                        ui.end_row();

                                        ui.label(
                                            RichText::new("Video Bitrate").color(TEXT_SECONDARY),
                                        );
                                        ui.add(
                                            egui::Slider::new(&mut settings.bitrate_mbps, 6..=100)
                                                .suffix(" Mbps"),
                                        );
                                        ui.end_row();

                                        ui.label(
                                            RichText::new("Audio Bitrate").color(TEXT_SECONDARY),
                                        );
                                        ui.horizontal(|ui| {
                                            for kb in [128u32, 192, 256, 320] {
                                                if ui
                                                    .add(pill_button(
                                                        format!("{kb} kbps"),
                                                        settings.audio_bitrate_kbps == kb,
                                                        accent,
                                                    ))
                                                    .clicked()
                                                {
                                                    settings.audio_bitrate_kbps = kb;
                                                }
                                            }
                                        });
                                        ui.end_row();

                                        ui.label(RichText::new("Hardware GPU").color(TEXT_SECONDARY));
                                        ui.checkbox(
                                            &mut settings.hardware_encode,
                                            "Hardware H.264 (NVENC / AMF / QSV)",
                                        );
                                        ui.end_row();

                                        ui.label(
                                            RichText::new("Click Ripples").color(TEXT_SECONDARY),
                                        );
                                        ui.checkbox(
                                            &mut settings.include_click_ripples,
                                            "Render animated mouse click ripples",
                                        );
                                        ui.end_row();
                                    });
                            });
                        });
                    });

                if let Some(prog) = &state.active_progress {
                    ui.add_space(10.0);
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(464.0);
                            ui.vertical(|ui| {
                                let frac = if prog.total_frames > 0 {
                                    prog.current_frame as f32 / prog.total_frames as f32
                                } else {
                                    0.0
                                };
                                ui.add(
                                    egui::ProgressBar::new(frac)
                                        .show_percentage()
                                        .animate(!prog.done)
                                        .fill(acc),
                                );
                                ui.add_space(6.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "Frame {}/{} • {:.1} fps • {:.1}s",
                                            prog.current_frame,
                                            prog.total_frames,
                                            prog.export_fps,
                                            prog.elapsed_sec
                                        ))
                                        .monospace()
                                        .size(11.5)
                                        .color(TEXT_SECONDARY),
                                    )
                                    .truncate(),
                                );

                                if let Some(err) = &prog.error {
                                    ui.add_space(6.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("Export Error: {err}"))
                                                .size(12.0)
                                                .color(DANGER),
                                        )
                                        .truncate(),
                                    );
                                } else if prog.done && !prog.cancelled {
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Export completed successfully")
                                                .size(12.0)
                                                .strong()
                                                .color(SUCCESS),
                                        );
                                        if let Some(out) = &prog.output_path {
                                            let folder_btn = egui::Button::new(
                                                RichText::new("Open Output Folder")
                                                    .size(12.0)
                                                    .color(TEXT_PRIMARY),
                                            )
                                            .fill(BG_ELEVATED)
                                            .stroke(Stroke::new(1.0, BORDER_STRONG))
                                            .corner_radius(CornerRadius::same(6));
                                            if ui.add(folder_btn).clicked() {
                                                action =
                                                    ExportModalAction::OpenOutputFolder(out.clone());
                                            }
                                        }
                                    });
                                }
                            });
                        });
                }

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_running {
                        let cancel_btn = egui::Button::new(
                            RichText::new("Cancel Export").color(Color32::WHITE).strong(),
                        )
                        .fill(DANGER)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(6));
                        if ui.add(cancel_btn).clicked() {
                            action = ExportModalAction::CancelExport;
                        }
                    } else {
                        let start_btn = egui::Button::new(
                            RichText::new("Start Export").color(cta_fg).strong(),
                        )
                        .fill(acc)
                        .stroke(Stroke::new(1.0, acc))
                        .corner_radius(CornerRadius::same(6));
                        if ui.add(start_btn).clicked() {
                            action = ExportModalAction::StartExport;
                        }
                    }

                    ui.add_enabled_ui(!is_running, |ui| {
                        let close_btn = egui::Button::new(
                            RichText::new("Close").color(TEXT_SECONDARY),
                        )
                        .fill(BG_ELEVATED)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6));
                        if ui.add(close_btn).clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });
        });

    if close_clicked {
        keep_open = false;
    }
    state.open = keep_open;
    action
}

pub fn show_settings_modal(
    ctx: &egui::Context,
    open: &mut bool,
    rec_settings: &mut RecordingSettings,
    accent: &mut AccentTheme,
) {
    if !*open {
        return;
    }

    let presets = [
        AccentTheme::Monochrome,
        AccentTheme::Violet,
        AccentTheme::Cyan,
        AccentTheme::Emerald,
        AccentTheme::Rose,
        AccentTheme::Amber,
    ];
    let mut done_clicked = false;
    let active_acc = accent_color(*accent);
    let active_cta_fg = accent_contrast_fg(*accent);

    egui::Window::new("Motionly Studio Settings")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(500.0)
        .show(ctx, |ui| {
            ui.set_width(472.0);
            ui.vertical(|ui| {
                section_header(ui, "Appearance & Studio Accent");
                ui.add_space(4.0);

                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(444.0);
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                for p in presets {
                                    let col = accent_color(p);
                                    let selected = *accent == p;
                                    let fg = if selected {
                                        accent_contrast_fg(p)
                                    } else {
                                        TEXT_PRIMARY
                                    };
                                    let btn = egui::Button::new(
                                        RichText::new(p.name()).size(12.0).color(fg).strong(),
                                    )
                                    .fill(if selected { col } else { BG_ELEVATED })
                                    .stroke(Stroke::new(
                                        if selected { 1.5 } else { 1.0 },
                                        if selected { col } else { BORDER_STRONG },
                                    ))
                                    .corner_radius(CornerRadius::same(14));
                                    if ui.add(btn).clicked() {
                                        *accent = p;
                                    }
                                }
                            });

                            ui.add_space(10.0);
                            let mut rgb = accent.rgb();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Custom Accent").color(TEXT_SECONDARY));
                                if ui.color_edit_button_srgb(&mut rgb).changed() {
                                    *accent = AccentTheme::Custom(rgb);
                                }
                            });
                        });
                    });

                ui.add_space(12.0);
                section_header(ui, "Global Recording Hotkeys");
                ui.label(
                    RichText::new("Works globally even inside fullscreen applications")
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
                ui.add_space(4.0);

                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(444.0);
                        ui.vertical(|ui| {
                            egui::Grid::new("hotkey_grid")
                                .num_columns(2)
                                .spacing([18.0, 10.0])
                                .show(ui, |ui| {
                                    hotkey_picker(
                                        ui,
                                        "Start / Stop Recording",
                                        &mut rec_settings.hotkeys.start_stop,
                                    );
                                    hotkey_picker(
                                        ui,
                                        "Pause / Resume",
                                        &mut rec_settings.hotkeys.pause_resume,
                                    );
                                    hotkey_picker(
                                        ui,
                                        "Add Zoom Marker",
                                        &mut rec_settings.hotkeys.add_zoom_marker,
                                    );
                                });
                        });
                    });

                ui.add_space(12.0);
                section_header(ui, "Output Folder");
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(444.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut rec_settings.output_dir)
                                    .desired_width(348.0),
                            );
                            if ui.button("Browse").clicked() {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    rec_settings.output_dir = dir.to_string_lossy().into_owned();
                                }
                            }
                        });
                    });

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let done_btn = egui::Button::new(
                        RichText::new("Done").color(active_cta_fg).strong(),
                    )
                    .fill(active_acc)
                    .stroke(Stroke::new(1.0, active_acc))
                    .corner_radius(CornerRadius::same(6));
                    if ui.add(done_btn).clicked() {
                        done_clicked = true;
                    }
                });
            });
        });

    if done_clicked {
        *open = false;
    }
}

fn hotkey_picker(ui: &mut egui::Ui, label: &str, combo: &mut KeyCombo) {
    ui.label(RichText::new(label).color(TEXT_SECONDARY));
    egui::ComboBox::from_id_salt(label)
        .width(170.0)
        .selected_text(combo.label())
        .show_ui(ui, |ui| {
            for vk in 0x70u16..=0x7Bu16 {
                let candidate = KeyCombo::new(vk, false, false, false);
                ui.selectable_value(combo, candidate, vk_name(vk));
            }
            for vk in [0x52u16, 0x50, 0x5A] {
                let candidate = KeyCombo::new(vk, true, true, false);
                ui.selectable_value(combo, candidate, candidate.label());
            }
        });
    ui.end_row();
}
