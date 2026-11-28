use crate::theme::{
    BG_BASE, BG_CARD, BG_ELEVATED, BG_HOVER, BG_PANEL, BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, accent_color, accent_contrast_fg, format_timecode,
};
use egui::{Color32, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};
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

#[derive(Clone, Copy)]
enum TransportIcon {
    JumpStart,
    StepBack,
    StepForward,
}

fn transport_icon_button(
    ui: &mut egui::Ui,
    icon: TransportIcon,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0, 26.0), Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        BG_HOVER
    } else if resp.hovered() {
        BG_HOVER
    } else {
        BG_CARD
    };
    let border = if resp.hovered() {
        BORDER_STRONG
    } else {
        BORDER_SUBTLE
    };
    let fg = if resp.hovered() {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };

    let p = ui.painter();
    p.rect_filled(rect, 5.0, bg);
    p.rect_stroke(rect, 5.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);

    let c = rect.center();
    match icon {
        TransportIcon::JumpStart => {
            p.line_segment(
                [Pos2::new(c.x - 4.5, c.y - 4.5), Pos2::new(c.x - 4.5, c.y + 4.5)],
                Stroke::new(1.6, fg),
            );
            let tri = vec![
                Pos2::new(c.x + 4.5, c.y - 4.5),
                Pos2::new(c.x + 4.5, c.y + 4.5),
                Pos2::new(c.x - 2.0, c.y),
            ];
            p.add(egui::Shape::convex_polygon(tri, fg, Stroke::NONE));
        }
        TransportIcon::StepBack => {
            p.line_segment(
                [Pos2::new(c.x - 3.5, c.y - 4.0), Pos2::new(c.x - 3.5, c.y + 4.0)],
                Stroke::new(1.4, fg),
            );
            let tri = vec![
                Pos2::new(c.x + 4.0, c.y - 4.0),
                Pos2::new(c.x + 4.0, c.y + 4.0),
                Pos2::new(c.x - 1.5, c.y),
            ];
            p.add(egui::Shape::convex_polygon(tri, fg, Stroke::NONE));
        }
        TransportIcon::StepForward => {
            let tri = vec![
                Pos2::new(c.x - 4.0, c.y - 4.0),
                Pos2::new(c.x - 4.0, c.y + 4.0),
                Pos2::new(c.x + 1.5, c.y),
            ];
            p.add(egui::Shape::convex_polygon(tri, fg, Stroke::NONE));
            p.line_segment(
                [Pos2::new(c.x + 3.5, c.y - 4.0), Pos2::new(c.x + 3.5, c.y + 4.0)],
                Stroke::new(1.4, fg),
            );
        }
    }

    resp.on_hover_text(tooltip)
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
    let acc_fg = accent_contrast_fg(accent);
    let total_dur = project.timeline.total_duration();

    egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(10.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                let avail = ui.available_size();
                let transport_h = 40.0;
                let canvas_h = (avail.y - transport_h - 8.0).max(160.0);
                let (canvas_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), canvas_h),
                    Sense::hover(),
                );

                // Matte black stage
                ui.painter().rect_filled(canvas_rect, 8.0, BG_BASE);
                ui.painter().rect_stroke(
                    canvas_rect,
                    8.0,
                    Stroke::new(1.0, BORDER_SUBTLE),
                    egui::StrokeKind::Inside,
                );

                if let Some((tex_id, tw, th)) = preview_tex {
                    let stage_inner = canvas_rect.shrink(6.0);
                    let aspect = tw as f32 / th.max(1) as f32;
                    let fit_w = stage_inner.width().min(stage_inner.height() * aspect).max(1.0);
                    let fit_h = (fit_w / aspect).max(1.0);
                    let vid_rect =
                        Rect::from_center_size(stage_inner.center(), Vec2::new(fit_w, fit_h));

                    ui.painter().image(
                        tex_id,
                        vid_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    // Crisp 1px hairline border around the 16:9 video frame
                    ui.painter().rect_stroke(
                        vid_rect,
                        1.0,
                        Stroke::new(1.0, BORDER_SUBTLE),
                        egui::StrokeKind::Outside,
                    );

                    // Sleek monochrome zoom pill in top-left when zoomed
                    if let Some(ev) = eval {
                        if ev.camera.zoom > 1.01 {
                            let badge_pos = vid_rect.min + Vec2::new(10.0, 10.0);
                            let badge_rect =
                                Rect::from_min_size(badge_pos, Vec2::new(104.0, 22.0));
                            ui.painter().rect_filled(
                                badge_rect,
                                5.0,
                                Color32::from_rgba_unmultiplied(9, 9, 11, 220),
                            );
                            ui.painter().rect_stroke(
                                badge_rect,
                                5.0,
                                Stroke::new(1.0, BORDER_STRONG),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().circle_filled(
                                Pos2::new(badge_rect.left() + 11.0, badge_rect.center().y),
                                2.5,
                                acc,
                            );
                            ui.painter().text(
                                Pos2::new(badge_rect.left() + 19.0, badge_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                format!("ZOOM {:.2}×", ev.camera.zoom),
                                egui::FontId::monospace(10.5),
                                TEXT_PRIMARY,
                            );
                        }

                        // Interactive text overlay drag handles
                        for txt in &ev.text_overlays {
                            let cx = vid_rect.left() + txt.overlay.x * vid_rect.width();
                            let cy = vid_rect.top()
                                + (txt.overlay.y + txt.offset_y) * vid_rect.height();
                            let hit_rect =
                                Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(148.0, 44.0));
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
                                    let nx = ((pos.x - vid_rect.left()) / vid_rect.width())
                                        .clamp(0.05, 0.95);
                                    let ny = ((pos.y - vid_rect.top()) / vid_rect.height())
                                        .clamp(0.05, 0.95);
                                    action = PreviewAction::MoveTextOverlay {
                                        id: txt.overlay.id,
                                        x: nx,
                                        y: ny,
                                        drag_started: resp.drag_started(),
                                    };
                                }
                            }
                            let is_sel = selected_text_id == Some(txt.overlay.id);
                            if is_sel || resp.hovered() {
                                ui.painter().rect_stroke(
                                    hit_rect,
                                    4.0,
                                    Stroke::new(if is_sel { 1.5 } else { 1.0 }, acc),
                                    egui::StrokeKind::Inside,
                                );
                                for corner in [
                                    hit_rect.left_top(),
                                    hit_rect.right_top(),
                                    hit_rect.left_bottom(),
                                    hit_rect.right_bottom(),
                                ] {
                                    ui.painter().circle_filled(corner, 2.5, acc);
                                }
                            }
                        }
                    }

                    // Interactive Zoom Target Reticle when a zoom keyframe is selected
                    if let Some(zid) = selected_zoom_id {
                        if let Some(kf) =
                            project.timeline.zoom_keyframes.iter().find(|k| k.id == zid)
                        {
                            let rx = vid_rect.left() + kf.target_x * vid_rect.width();
                            let ry = vid_rect.top() + kf.target_y * vid_rect.height();
                            let center = Pos2::new(rx, ry);
                            let reticle_rect =
                                Rect::from_center_size(center, Vec2::splat(38.0));
                            let resp = ui.interact(
                                reticle_rect,
                                ui.make_persistent_id(("zoom_reticle", zid)),
                                Sense::drag(),
                            );
                            // High-contrast dark halo + accent precision reticle
                            ui.painter().circle_stroke(
                                center,
                                15.0,
                                Stroke::new(3.0, Color32::from_black_alpha(180)),
                            );
                            ui.painter().circle_stroke(center, 15.0, Stroke::new(1.5, acc));
                            ui.painter().line_segment(
                                [Pos2::new(center.x - 20.0, center.y), Pos2::new(center.x - 8.0, center.y)],
                                Stroke::new(1.2, acc),
                            );
                            ui.painter().line_segment(
                                [Pos2::new(center.x + 8.0, center.y), Pos2::new(center.x + 20.0, center.y)],
                                Stroke::new(1.2, acc),
                            );
                            ui.painter().line_segment(
                                [Pos2::new(center.x, center.y - 20.0), Pos2::new(center.x, center.y - 8.0)],
                                Stroke::new(1.2, acc),
                            );
                            ui.painter().line_segment(
                                [Pos2::new(center.x, center.y + 8.0), Pos2::new(center.x, center.y + 20.0)],
                                Stroke::new(1.2, acc),
                            );
                            ui.painter().circle_filled(center, 3.5, acc);

                            if resp.dragged() {
                                if let Some(pos) = resp.interact_pointer_pos() {
                                    let nx = ((pos.x - vid_rect.left()) / vid_rect.width())
                                        .clamp(0.0, 1.0);
                                    let ny = ((pos.y - vid_rect.top()) / vid_rect.height())
                                        .clamp(0.0, 1.0);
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
                    let center = canvas_rect.center();
                    ui.painter().text(
                        center - Vec2::new(0.0, 12.0),
                        egui::Align2::CENTER_CENTER,
                        "NO ACTIVE SIGNAL",
                        egui::FontId::monospace(11.0),
                        TEXT_SECONDARY,
                    );
                    ui.painter().text(
                        center + Vec2::new(0.0, 10.0),
                        egui::Align2::CENTER_CENTER,
                        "Record your screen or import a video/audio file to start editing",
                        egui::FontId::proportional(13.0),
                        TEXT_MUTED,
                    );
                }

                ui.add_space(6.0);

                // Crisp Vector Transport Bar
                egui::Frame::new()
                    .fill(BG_ELEVATED)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(8.0)
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;

                            if transport_icon_button(
                                ui,
                                TransportIcon::JumpStart,
                                "Jump to Start (Home)",
                            )
                            .clicked()
                            {
                                action = PreviewAction::Seek(0.0);
                            }

                            if transport_icon_button(
                                ui,
                                TransportIcon::StepBack,
                                "Previous Frame (Left)",
                            )
                            .clicked()
                            {
                                action = PreviewAction::StepFrame(-1);
                            }

                            // Prominent filled Play/Pause button with vector glyph + contrast fg
                            let (play_rect, play_resp) = ui.allocate_exact_size(
                                Vec2::new(78.0, 26.0),
                                Sense::click(),
                            );
                            let play_fill = if play_resp.hovered() {
                                Color32::from_rgba_unmultiplied(
                                    acc.r(),
                                    acc.g(),
                                    acc.b(),
                                    230,
                                )
                            } else {
                                acc
                            };
                            ui.painter().rect_filled(play_rect, 6.0, play_fill);
                            let icon_x = play_rect.left() + 14.0;
                            let icon_y = play_rect.center().y;
                            if is_playing {
                                ui.painter().rect_filled(
                                    Rect::from_center_size(
                                        Pos2::new(icon_x - 2.5, icon_y),
                                        Vec2::new(2.8, 9.5),
                                    ),
                                    1.0,
                                    acc_fg,
                                );
                                ui.painter().rect_filled(
                                    Rect::from_center_size(
                                        Pos2::new(icon_x + 2.5, icon_y),
                                        Vec2::new(2.8, 9.5),
                                    ),
                                    1.0,
                                    acc_fg,
                                );
                            } else {
                                let tri = vec![
                                    Pos2::new(icon_x - 3.5, icon_y - 5.0),
                                    Pos2::new(icon_x - 3.5, icon_y + 5.0),
                                    Pos2::new(icon_x + 4.5, icon_y),
                                ];
                                ui.painter().add(egui::Shape::convex_polygon(
                                    tri,
                                    acc_fg,
                                    Stroke::NONE,
                                ));
                            }
                            ui.painter().text(
                                Pos2::new(play_rect.left() + 26.0, icon_y),
                                egui::Align2::LEFT_CENTER,
                                if is_playing { "Pause" } else { "Play" },
                                egui::FontId::proportional(12.0),
                                acc_fg,
                            );
                            if play_resp.on_hover_text("Play / Pause (Space)").clicked() {
                                action = PreviewAction::TogglePlay;
                            }

                            if transport_icon_button(
                                ui,
                                TransportIcon::StepForward,
                                "Next Frame (Right)",
                            )
                            .clicked()
                            {
                                action = PreviewAction::StepFrame(1);
                            }

                            let loop_btn = egui::Button::new(
                                RichText::new("Loop")
                                    .size(11.5)
                                    .strong()
                                    .color(if loop_playback { acc_fg } else { TEXT_SECONDARY }),
                            )
                            .fill(if loop_playback { acc } else { BG_CARD })
                            .stroke(Stroke::new(
                                1.0,
                                if loop_playback { acc } else { BORDER_SUBTLE },
                            ))
                            .corner_radius(5.0)
                            .min_size(Vec2::new(46.0, 26.0));
                            if ui.add(loop_btn).on_hover_text("Toggle Loop Playback").clicked() {
                                action = PreviewAction::ToggleLoop;
                            }

                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(4.0);

                            ui.label(
                                RichText::new(format_timecode(playhead_sec))
                                    .monospace()
                                    .size(12.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!("/ {}", format_timecode(total_dur)))
                                    .monospace()
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.0}%",
                                            (*master_volume * 100.0).round()
                                        ))
                                        .monospace()
                                        .size(10.5)
                                        .color(TEXT_MUTED),
                                    );
                                    ui.spacing_mut().slider_width = 76.0;
                                    ui.add(
                                        egui::Slider::new(master_volume, 0.0..=1.5)
                                            .show_value(false)
                                            .max_decimals(2),
                                    );
                                    ui.label(
                                        RichText::new("VOL")
                                            .monospace()
                                            .size(10.0)
                                            .color(TEXT_SECONDARY),
                                    );
                                },
                            );
                        });
                    });
            });
        });

    action
}
