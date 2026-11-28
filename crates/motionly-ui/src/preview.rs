use crate::theme::{BG_BASE, BG_CARD, BG_ELEVATED, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, accent_color, format_timecode};
use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use egui_wgpu::wgpu;
use motionly_core::{AccentTheme, MotionlyProject, evaluate_timeline};
use motionly_media::{GpuCompositor, VideoFrameCache};
use uuid::Uuid;

pub struct PreviewEngine {
    compositor: GpuCompositor,
    target_tex: wgpu::Texture,
    tex_id: egui::TextureId,
    tex_w: u32,
    tex_h: u32,
    last_render_key: Option<(u64, u32, u32)>,
}

impl PreviewEngine {
    pub fn new(render_state: &eframe::egui_wgpu::RenderState, w: u32, h: u32) -> Self {
        let device = render_state.device.clone();
        let queue = render_state.queue.clone();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let compositor = GpuCompositor::from_device(device.clone(), queue, format);
        let tex_w = w.clamp(320, 1920);
        let tex_h = h.clamp(180, 1080);
        let target_tex = compositor.create_render_target(tex_w, tex_h);
        let view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let tex_id = render_state.renderer.write().register_native_texture(
            &device,
            &view,
            wgpu::FilterMode::Linear,
        );
        Self {
            compositor,
            target_tex,
            tex_id,
            tex_w,
            tex_h,
            last_render_key: None,
        }
    }

    pub fn available_fonts(&self) -> Vec<String> {
        self.compositor.fonts.available_families()
    }

    pub fn render_if_needed(
        &mut self,
        render_state: &eframe::egui_wgpu::RenderState,
        project: &MotionlyProject,
        frame_cache: &VideoFrameCache,
        time_sec: f64,
        dirty_gen: u64,
    ) -> (egui::TextureId, motionly_core::EvaluatedFrame) {
        // Fit preview resolution up to 1280x720 for ultra-snappy 60fps scrubbing while matching project aspect ratio
        let aspect = project.canvas_width as f32 / project.canvas_height.max(1) as f32;
        let pw = 1280u32;
        let ph = ((pw as f32 / aspect).round() as u32).clamp(180, 1080) & !1;
        if pw != self.tex_w || ph != self.tex_h {
            self.tex_w = pw;
            self.tex_h = ph;
            self.target_tex = self.compositor.create_render_target(pw, ph);
            let view = self
                .target_tex
                .create_view(&wgpu::TextureViewDescriptor::default());
            render_state.renderer.write().update_egui_texture_from_wgpu_texture(
                &render_state.device,
                &view,
                wgpu::FilterMode::Linear,
                self.tex_id,
            );
            self.last_render_key = None;
        }

        let eval = evaluate_timeline(project, time_sec);
        let bucket = (time_sec * 60.0).round() as u64;
        let key = (dirty_gen ^ bucket.wrapping_mul(0x9E37_79B9_7F4A_7C15), pw, ph);
        if self.last_render_key != Some(key) {
            self.compositor.render_frame(
                &eval,
                frame_cache,
                &self.target_tex,
                pw,
                ph,
                project.background_color,
            );
            self.last_render_key = Some(key);
        }

        (self.tex_id, eval)
    }
}

pub enum PreviewAction {
    None,
    TogglePlay,
    StepFrame(i32),
    Seek(f64),
    ToggleLoop,
    MoveTextOverlay { id: Uuid, x: f32, y: f32, drag_started: bool },
    MoveZoomTarget { id: Uuid, x: f32, y: f32, drag_started: bool },
    SelectTextOverlay(Uuid),
}

pub fn render_preview_panel(
    ui: &mut egui::Ui,
    preview_tex: Option<(egui::TextureId, u32, u32)>,
    eval: Option<&motionly_core::EvaluatedFrame>,
    project: &MotionlyProject,
    playhead_sec: f64,
    is_playing: bool,
    loop_playback: bool,
    master_volume: &mut f32,
    selected_zoom_id: Option<Uuid>,
    selected_text_id: Option<Uuid>,
    accent: AccentTheme,
) -> PreviewAction {
    let mut action = PreviewAction::None;
    let acc = accent_color(accent);
    let total_dur = project.timeline.total_duration();

    egui::Frame::new()
        .fill(BG_ELEVATED)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(10.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            let avail = ui.available_size();
            let transport_h = 42.0;
            let canvas_h = (avail.y - transport_h - 10.0).max(160.0);
            let (canvas_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), canvas_h),
                Sense::hover(),
            );
            ui.painter().rect_filled(canvas_rect, 8.0, BG_BASE);

            if let Some((tex_id, tw, th)) = preview_tex {
                let aspect = tw as f32 / th.max(1) as f32;
                let fit_w = canvas_rect.width().min(canvas_rect.height() * aspect);
                let fit_h = fit_w / aspect;
                let vid_rect = Rect::from_center_size(canvas_rect.center(), Vec2::new(fit_w, fit_h));

                ui.painter().image(
                    tex_id,
                    vid_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                ui.painter().rect_stroke(
                    vid_rect,
                    2.0,
                    Stroke::new(1.0, BORDER_SUBTLE),
                    egui::StrokeKind::Outside,
                );

                // Camera zoom badge
                if let Some(ev) = eval {
                    if ev.camera.zoom > 1.01 {
                        let badge_pos = vid_rect.min + Vec2::new(10.0, 10.0);
                        let badge_rect = Rect::from_min_size(badge_pos, Vec2::new(112.0, 22.0));
                        ui.painter().rect_filled(
                            badge_rect,
                            6.0,
                            Color32::from_rgba_unmultiplied(12, 16, 26, 200),
                        );
                        ui.painter().rect_stroke(
                            badge_rect,
                            6.0,
                            Stroke::new(1.0, acc),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            badge_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("ZOOM {:.2}x", ev.camera.zoom),
                            egui::FontId::proportional(11.0),
                            acc,
                        );
                    }

                    // Interactive text overlay drag handles
                    for txt in &ev.text_overlays {
                        let cx = vid_rect.left() + txt.overlay.x * vid_rect.width();
                        let cy = vid_rect.top() + (txt.overlay.y + txt.offset_y) * vid_rect.height();
                        let hit_rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(140.0, 44.0));
                        let resp = ui.interact(
                            hit_rect,
                            ui.make_persistent_id(("prev_txt", txt.overlay.id)),
                            Sense::click_and_drag(),
                        );
                        if resp.clicked() {
                            action = PreviewAction::SelectTextOverlay(txt.overlay.id);
                        }
                        if resp.dragged() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                let nx = ((pos.x - vid_rect.left()) / vid_rect.width()).clamp(0.05, 0.95);
                                let ny = ((pos.y - vid_rect.top()) / vid_rect.height()).clamp(0.05, 0.95);
                                action = PreviewAction::MoveTextOverlay {
                                    id: txt.overlay.id,
                                    x: nx,
                                    y: ny,
                                    drag_started: resp.drag_started(),
                                };
                            }
                        }
                        if selected_text_id == Some(txt.overlay.id) || resp.hovered() {
                            ui.painter().rect_stroke(
                                hit_rect,
                                6.0,
                                Stroke::new(1.4, acc),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                }

                // Interactive Zoom Target Reticle when a zoom keyframe is selected
                if let Some(zid) = selected_zoom_id {
                    if let Some(kf) = project.timeline.zoom_keyframes.iter().find(|k| k.id == zid) {
                        let rx = vid_rect.left() + kf.target_x * vid_rect.width();
                        let ry = vid_rect.top() + kf.target_y * vid_rect.height();
                        let center = Pos2::new(rx, ry);
                        let reticle_rect = Rect::from_center_size(center, Vec2::splat(36.0));
                        let resp = ui.interact(
                            reticle_rect,
                            ui.make_persistent_id(("zoom_reticle", zid)),
                            Sense::drag(),
                        );
                        ui.painter().circle_stroke(center, 15.0, Stroke::new(2.0, acc));
                        ui.painter().circle_filled(center, 4.0, acc);
                        if resp.dragged() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                let nx = ((pos.x - vid_rect.left()) / vid_rect.width()).clamp(0.0, 1.0);
                                let ny = ((pos.y - vid_rect.top()) / vid_rect.height()).clamp(0.0, 1.0);
                                action = PreviewAction::MoveZoomTarget {
                                    id: zid,
                                    x: nx,
                                    y: ny,
                                    drag_started: resp.drag_started(),
                                };
                            }
                        }
                    }
                }
            } else {
                ui.painter().text(
                    canvas_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Record your screen or import a video/audio file to start editing",
                    egui::FontId::proportional(14.5),
                    TEXT_MUTED,
                );
            }

            ui.add_space(6.0);

            // Transport Bar
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if ui.button("|<").on_hover_text("Jump to Start (Home)").clicked() {
                    action = PreviewAction::Seek(0.0);
                }
                if ui.button("<").on_hover_text("Step Back 1 Frame (Left)").clicked() {
                    action = PreviewAction::StepFrame(-1);
                }

                let play_btn = egui::Button::new(
                    RichText::new(if is_playing { "Pause" } else { "Play" })
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(acc)
                .min_size(Vec2::new(76.0, 28.0));
                if ui.add(play_btn).on_hover_text("Play / Pause (Space)").clicked() {
                    action = PreviewAction::TogglePlay;
                }

                if ui.button(">").on_hover_text("Step Forward 1 Frame (Right)").clicked() {
                    action = PreviewAction::StepFrame(1);
                }

                let loop_btn = egui::Button::new("Loop")
                    .fill(if loop_playback { acc } else { BG_CARD });
                if ui.add(loop_btn).clicked() {
                    action = PreviewAction::ToggleLoop;
                }

                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!(
                        "{}  /  {}",
                        format_timecode(playhead_sec),
                        format_timecode(total_dur)
                    ))
                    .monospace()
                    .size(12.5)
                    .color(TEXT_PRIMARY),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Slider::new(master_volume, 0.0..=1.5)
                            .show_value(false)
                            .max_decimals(2),
                    );
                    ui.label(RichText::new("Vol").size(11.5).color(TEXT_SECONDARY));
                });
            });
        });

    action
}
