#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod dashboard;
mod hud;
mod icons;
mod inspector;
mod modals;
mod preview;
mod theme;
mod timeline_ui;

use app::MotionlyApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter("info,wgpu=warn,naga=warn")
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Motionly — Screen Recorder & Video Editor")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1100.0, 720.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "Motionly",
        options,
        Box::new(|cc| Ok(Box::new(MotionlyApp::new(cc)))),
    )
}
