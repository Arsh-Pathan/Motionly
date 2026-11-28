use crate::theme::{BG_ELEVATED, BORDER_STRONG, DANGER, TEXT_PRIMARY, TEXT_SECONDARY, accent_color, format_timecode};
use egui::{Color32, RichText, Stroke, Vec2};
use motionly_capture::RecorderStats;
use motionly_core::AccentTheme;

pub enum HudAction {
    None,
    PauseResume,
    Stop,
}

pub fn show_floating_hud(
    ctx: &egui::Context,
    stats: &RecorderStats,
    accent: AccentTheme,
) -> HudAction {
    let mut action = HudAction::None;
    let acc = accent_color(accent);

    let vp_id = egui::ViewportId::from_hash_of("motionly_floating_hud");
    let builder = egui::ViewportBuilder::default()
        .with_title("Motionly Recorder")
        .with_inner_size([430.0, 54.0])
        .with_always_on_top()
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(true);

    ctx.show_viewport_immediate(vp_id, builder, |ui, _class| {
        let frame = egui::Frame::new()
            .fill(BG_ELEVATED)
            .stroke(Stroke::new(1.5, if stats.paused { acc } else { DANGER }))
            .corner_radius(14.0)
            .inner_margin(egui::Margin::symmetric(14, 10));

        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                // Drag handle area
                let pulse = ((ui.input(|i| i.time) * 3.5).sin() * 0.5 + 0.5) as f32;
                let dot_col = if stats.paused {
                    acc
                } else {
                    Color32::from_rgba_unmultiplied(244, 63, 94, (130.0 + pulse * 125.0) as u8)
                };
                let (dot_r, drag_resp) =
                    ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::drag());
                ui.painter().circle_filled(dot_r.center(), 5.5, dot_col);
                if drag_resp.dragged() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                ui.label(
                    RichText::new(format_timecode(stats.elapsed_sec))
                        .monospace()
                        .strong()
                        .size(14.5)
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(format!("{:.0} fps", stats.current_fps))
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let stop_btn = egui::Button::new(
                        RichText::new("Stop").color(Color32::WHITE).strong(),
                    )
                    .fill(DANGER)
                    .corner_radius(8.0);
                    if ui.add(stop_btn).clicked() {
                        action = HudAction::Stop;
                    }

                    let pause_lbl = if stats.paused { "Resume" } else { "Pause" };
                    if ui
                        .add(
                            egui::Button::new(pause_lbl)
                                .stroke(Stroke::new(1.0, BORDER_STRONG))
                                .corner_radius(8.0),
                        )
                        .clicked()
                    {
                        action = HudAction::PauseResume;
                    }
                });
            });
        });
    });

    action
}
