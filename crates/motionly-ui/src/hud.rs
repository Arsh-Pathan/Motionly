use crate::theme::{
    BG_CARD, BG_ELEVATED, BG_PANEL, BORDER_STRONG, BORDER_SUBTLE, DANGER, TEXT_PRIMARY,
    TEXT_SECONDARY, accent_color, format_timecode,
};
use egui::{Color32, CornerRadius, RichText, Stroke, Vec2};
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
        .with_position([24.0, 24.0])
        .with_always_on_top()
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(false);

    ctx.show_viewport_immediate(vp_id, builder, |ui, _class| {
        let frame = egui::Frame::new()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0, BORDER_STRONG))
            .corner_radius(0.0)
            .inner_margin(egui::Margin::symmetric(14, 9));

        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                // Drag handle & live recording indicator dot
                let pulse = ((ui.input(|i| i.time) * 3.5).sin() * 0.5 + 0.5) as f32;
                let dot_col = if stats.paused {
                    acc
                } else {
                    Color32::from_rgba_unmultiplied(
                        DANGER.r(),
                        DANGER.g(),
                        DANGER.b(),
                        (135.0 + pulse * 120.0) as u8,
                    )
                };
                let (dot_rect, drag_resp) =
                    ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::drag());
                let drag_resp = drag_resp.on_hover_cursor(egui::CursorIcon::Grab);
                if !stats.paused {
                    ui.painter().circle_filled(
                        dot_rect.center(),
                        7.0,
                        Color32::from_rgba_unmultiplied(
                            DANGER.r(),
                            DANGER.g(),
                            DANGER.b(),
                            (25.0 + pulse * 35.0) as u8,
                        ),
                    );
                }
                ui.painter().circle_filled(dot_rect.center(), 4.5, dot_col);
                if drag_resp.dragged() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                // Crisp tabular timecode
                ui.label(
                    RichText::new(format_timecode(stats.elapsed_sec))
                        .monospace()
                        .strong()
                        .size(14.5)
                        .color(TEXT_PRIMARY),
                );

                // Live FPS pill
                egui::Frame::new()
                    .fill(BG_ELEVATED)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{:.0} FPS", stats.current_fps))
                                .monospace()
                                .size(11.0)
                                .color(TEXT_SECONDARY),
                        );
                    });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let stop_btn = egui::Button::new(
                        RichText::new("Stop")
                            .size(12.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(DANGER)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6));
                    if ui.add(stop_btn).clicked() {
                        action = HudAction::Stop;
                    }

                    let pause_lbl = if stats.paused { "Resume" } else { "Pause" };
                    let pause_btn = egui::Button::new(
                        RichText::new(pause_lbl).size(12.0).color(TEXT_PRIMARY),
                    )
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_STRONG))
                    .corner_radius(CornerRadius::same(6));
                    if ui.add(pause_btn).clicked() {
                        action = HudAction::PauseResume;
                    }
                });
            });
        });
    });

    action
}
