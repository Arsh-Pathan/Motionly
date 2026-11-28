use crate::theme::{BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, accent_color};
use egui::{Color32, RichText};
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

    egui::Window::new("Export Video")
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .fixed_size([480.0, 380.0])
        .show(ctx, |ui| {
            ui.add_space(4.0);
            ui.label(
                RichText::new("Render your Motionly timeline with GPU shaders & H.264/AAC")
                    .color(TEXT_SECONDARY)
                    .size(12.5),
            );
            ui.separator();

            let is_running = state
                .active_progress
                .as_ref()
                .map(|p| !p.done)
                .unwrap_or(false);

            ui.add_enabled_ui(!is_running, |ui| {
                egui::Grid::new("export_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        ui.label("Output File");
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

                        ui.label("Resolution");
                        egui::ComboBox::from_id_salt("exp_res")
                            .selected_text(settings.resolution.label())
                            .show_ui(ui, |ui| {
                                for r in [
                                    ResolutionPreset::P1080,
                                    ResolutionPreset::P1440,
                                    ResolutionPreset::P4K,
                                    ResolutionPreset::Native,
                                ] {
                                    if ui
                                        .selectable_value(&mut settings.resolution, r, r.label())
                                        .clicked()
                                    {
                                        settings.bitrate_mbps = r.recommended_bitrate_mbps();
                                    }
                                }
                            });
                        ui.end_row();

                        ui.label("Frame Rate");
                        ui.horizontal(|ui| {
                            for f in [FpsPreset::Fps30, FpsPreset::Fps60, FpsPreset::Fps120] {
                                ui.selectable_value(&mut settings.fps, f, f.label());
                            }
                        });
                        ui.end_row();

                        ui.label("Video Bitrate (Mbps)");
                        ui.add(egui::Slider::new(&mut settings.bitrate_mbps, 6..=100).suffix(" Mbps"));
                        ui.end_row();

                        ui.label("Audio Bitrate");
                        ui.horizontal(|ui| {
                            for kb in [128u32, 192, 256, 320] {
                                ui.selectable_value(
                                    &mut settings.audio_bitrate_kbps,
                                    kb,
                                    format!("{kb} kbps"),
                                );
                            }
                        });
                        ui.end_row();

                        ui.label("GPU Encoding");
                        ui.checkbox(
                            &mut settings.hardware_encode,
                            "Use Hardware H.264 Transform (NVENC/AMF/QSV)",
                        );
                        ui.end_row();

                        ui.label("Click Ripples");
                        ui.checkbox(
                            &mut settings.include_click_ripples,
                            "Render animated mouse click ripples",
                        );
                        ui.end_row();
                    });
            });

            ui.add_space(12.0);
            if let Some(prog) = &state.active_progress {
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
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Frame {}/{} • {:.1} fps • {:.1}s",
                            prog.current_frame, prog.total_frames, prog.export_fps, prog.elapsed_sec
                        ))
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                    );
                });

                if let Some(err) = &prog.error {
                    ui.colored_label(Color32::from_rgb(244, 63, 94), format!("Export Error: {err}"));
                } else if prog.done && !prog.cancelled {
                    ui.colored_label(
                        Color32::from_rgb(16, 185, 129),
                        "Export completed successfully!",
                    );
                    if let Some(out) = &prog.output_path {
                        if ui.button("Open Output Folder").clicked() {
                            action = ExportModalAction::OpenOutputFolder(out.clone());
                        }
                    }
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.horizontal(|ui| {
                if is_running {
                    if ui.button("Cancel Export").clicked() {
                        action = ExportModalAction::CancelExport;
                    }
                } else {
                    let btn = egui::Button::new(
                        RichText::new("Start Export").color(Color32::WHITE).strong(),
                    )
                    .fill(acc);
                    if ui.add(btn).clicked() {
                        action = ExportModalAction::StartExport;
                    }
                }
                if ui.button("Close").clicked() && !is_running {
                    close_clicked = true;
                }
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
        AccentTheme::Violet,
        AccentTheme::Cyan,
        AccentTheme::Emerald,
        AccentTheme::Rose,
        AccentTheme::Amber,
    ];

    egui::Window::new("Motionly Studio Settings")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .fixed_size([460.0, 390.0])
        .show(ctx, |ui| {
            ui.label(RichText::new("Appearance & Accent Color").strong().color(TEXT_PRIMARY));
            ui.horizontal_wrapped(|ui| {
                for p in presets {
                    let col = accent_color(p);
                    let selected = *accent == p;
                    let btn = egui::Button::new(RichText::new(p.name()).size(12.0))
                        .fill(if selected { col } else { Color32::from_rgb(28, 33, 48) })
                        .stroke(egui::Stroke::new(1.5, col));
                    if ui.add(btn).clicked() {
                        *accent = p;
                    }
                }
            });

            let mut rgb = accent.rgb();
            ui.horizontal(|ui| {
                ui.label("Custom Accent:");
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    *accent = AccentTheme::Custom(rgb);
                }
            });

            ui.add_space(10.0);
            ui.separator();
            ui.label(RichText::new("Global Recording Hotkeys").strong().color(TEXT_PRIMARY));
            ui.label(
                RichText::new("Works globally even inside fullscreen games")
                    .size(11.5)
                    .color(TEXT_MUTED),
            );

            egui::Grid::new("hotkey_grid")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    hotkey_picker(ui, "Start / Stop Recording", &mut rec_settings.hotkeys.start_stop);
                    hotkey_picker(ui, "Pause / Resume", &mut rec_settings.hotkeys.pause_resume);
                    hotkey_picker(ui, "Add Zoom Marker", &mut rec_settings.hotkeys.add_zoom_marker);
                });

            ui.add_space(10.0);
            ui.separator();
            ui.label(RichText::new("Output Folder").strong().color(TEXT_PRIMARY));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut rec_settings.output_dir).desired_width(300.0),
                );
                if ui.button("Browse").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        rec_settings.output_dir = dir.to_string_lossy().into_owned();
                    }
                }
            });
            ui.add_space(6.0);
            let _ = BORDER_SUBTLE;
        });
}

fn hotkey_picker(ui: &mut egui::Ui, label: &str, combo: &mut KeyCombo) {
    ui.label(label);
    egui::ComboBox::from_id_salt(label)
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
