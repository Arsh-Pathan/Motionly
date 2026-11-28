use crate::icons::{draw_pause_icon, draw_play_icon};
use crate::theme::{
    BG_CARD, BG_ELEVATED, BG_HOVER, BG_PANEL, BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, accent_color, accent_contrast_fg, format_timecode,
};
use egui::{Color32, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use egui_wgpu::wgpu;
use motionly_core::{AccentTheme, MotionlyProject, evaluate_timeline};
use motionly_media::{GpuCompositor, VideoFrameCache};
use uuid::Uuid;

const STAGE_BG: Color32 = Color32::from_rgb(7, 7, 9); // #070709 matte black stage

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
    let bg = if resp.is_pointer_button_down_on() || resp.hovered() {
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

fn draw_loop_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    // Top bar moving right + right hook down
    painter.line_segment(
        [Pos2::new(center.x - 4.5, center.y - 2.5), Pos2::new(center.x + 3.5, center.y - 2.5)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(center.x + 1.5, center.y - 4.5), Pos2::new(center.x + 4.0, center.y - 2.5)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(center.x + 1.5, center.y - 0.5), Pos2::new(center.x + 4.0, center.y - 2.5)],
        stroke,
    );
    // Bottom bar moving left
    painter.line_segment(
        [Pos2::new(center.x - 3.5, center.y + 2.5), Pos2::new(center.x + 4.5, center.y + 2.5)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(center.x - 1.5, center.y + 0.5), Pos2::new(center.x - 4.0, center.y + 2.5)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(center.x - 1.5, center.y + 4.5), Pos2::new(center.x - 4.0, center.y + 2.5)],
        stroke,
    );
}

fn draw_speaker_icon(painter: &egui::Painter, center: Pos2, volume: f32, color: Color32) {
    let body = vec![
        Pos2::new(center.x - 5.5, center.y - 2.2),
        Pos2::new(center.x - 3.0, center.y - 2.2),
        Pos2::new(center.x, center.y - 4.8),
        Pos2::new(center.x, center.y + 4.8),
        Pos2::new(center.x - 3.0, center.y + 2.2),
        Pos2::new(center.x - 5.5, center.y + 2.2),
    ];
    painter.add(egui::Shape::convex_polygon(body, color, Stroke::NONE));

    if volume <= 0.01 {
        let s = Stroke::new(1.3, color);
        painter.line_segment(
            [Pos2::new(center.x + 2.2, center.y - 2.4), Pos2::new(center.x + 5.8, center.y + 2.4)],
            s,
        );
        painter.line_segment(
            [Pos2::new(center.x + 5.8, center.y - 2.4), Pos2::new(center.x + 2.2, center.y + 2.4)],
            s,
        );
    } else {
        let s = Stroke::new(1.25, color);
        painter.line_segment(
            [Pos2::new(center.x + 2.3, center.y - 2.2), Pos2::new(center.x + 2.3, center.y + 2.2)],
            s,
        );
        if volume > 0.55 {
            painter.line_segment(
                [Pos2::new(center.x + 4.6, center.y - 3.8), Pos2::new(center.x + 4.6, center.y + 3.8)],
                s,
            );
        }
    }
}

fn draw_corner_reticles(painter: &egui::Painter, rect: Rect, len: f32, color: Color32) {
    let stroke = Stroke::new(1.0, color);
    let corners = [
        (rect.left_top(), Vec2::new(len, 0.0), Vec2::new(0.0, len)),
        (rect.right_top(), Vec2::new(-len, 0.0), Vec2::new(0.0, len)),
        (rect.left_bottom(), Vec2::new(len, 0.0), Vec2::new(0.0, -len)),
        (rect.right_bottom(), Vec2::new(-len, 0.0), Vec2::new(0.0, -len)),
    ];
    for (pt, dx, dy) in corners {
        painter.line_segment([pt, pt + dx], stroke);
        painter.line_segment([pt, pt + dy], stroke);
    }
}

fn resolution_badge(w: u32, h: u32) -> String {
    match h {
        2160 => "4K".to_string(),
        1440 => "1440p".to_string(),
        1080 => "1080p".to_string(),
        720 => "720p".to_string(),
        _ if h > 0 => format!("{h}p"),
        _ => format!("{w}×{h}"),
    }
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

                // Crisp #070709 matte black stage with 1px hairline border
                ui.painter().rect_filled(canvas_rect, 8.0, STAGE_BG);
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
                    // Crisp 1px hairline border around the video frame
                    ui.painter().rect_stroke(
                        vid_rect,
                        1.0,
                        Stroke::new(1.0, Color32::from_rgb(44, 44, 54)),
                        egui::StrokeKind::Outside,
                    );

                    // Top-left floating resolution & camera zoom pill
                    let res_tag = resolution_badge(project.canvas_width, project.canvas_height);
                    let zoom_val = eval.map(|e| e.camera.zoom).unwrap_or(1.0);
                    let is_zoomed = zoom_val > 1.01;
                    let pill_text = if is_zoomed {
                        format!("{res_tag}  •  ZOOM {zoom_val:.2}x")
                    } else {
                        res_tag
                    };
                    let pill_font = egui::FontId::monospace(10.5);
                    let pill_galley = ui.painter().layout_no_wrap(
                        pill_text.clone(),
                        pill_font.clone(),
                        TEXT_PRIMARY,
                    );
                    let pill_w = (pill_galley.size().x + 26.0).max(58.0);
                    let badge_pos = vid_rect.min + Vec2::new(10.0, 10.0);
                    let badge_rect = Rect::from_min_size(badge_pos, Vec2::new(pill_w, 22.0));
                    ui.painter().rect_filled(
                        badge_rect,
                        6.0,
                        Color32::from_rgba_unmultiplied(7, 7, 9, 222),
                    );
                    ui.painter().rect_stroke(
                        badge_rect,
                        6.0,
                        Stroke::new(1.0, if is_zoomed { BORDER_STRONG } else { BORDER_SUBTLE }),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().circle_filled(
                        Pos2::new(badge_rect.left() + 10.0, badge_rect.center().y),
                        2.5,
                        if is_zoomed { acc } else { TEXT_MUTED },
                    );
                    ui.painter().text(
                        Pos2::new(badge_rect.left() + 18.0, badge_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        pill_text,
                        pill_font,
                        if is_zoomed { TEXT_PRIMARY } else { TEXT_SECONDARY },
                    );

                    if let Some(ev) = eval {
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
                    draw_corner_reticles(ui.painter(), canvas_rect.shrink(14.0), 14.0, BORDER_SUBTLE);
                    let center = canvas_rect.center();
                    ui.painter().text(
                        center - Vec2::new(0.0, 11.0),
                        egui::Align2::CENTER_CENTER,
                        "NO ACTIVE SIGNAL",
                        egui::FontId::monospace(11.0),
                        TEXT_SECONDARY,
                    );
                    ui.painter().text(
                        center + Vec2::new(0.0, 11.0),
                        egui::Align2::CENTER_CENTER,
                        "Record your screen or import a video/audio file to start editing",
                        egui::FontId::proportional(12.5),
                        TEXT_MUTED,
                    );
                }

                ui.add_space(6.0);

                // Compact Vector Transport Bar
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

                            // Crisp high-contrast Play/Pause button (acc + acc_fg)
                            let (play_rect, play_resp) = ui.allocate_exact_size(
                                Vec2::new(78.0, 26.0),
                                Sense::click(),
                            );
                            let play_fill = if play_resp.hovered() {
                                Color32::from_rgba_unmultiplied(
                                    acc.r(),
                                    acc.g(),
                                    acc.b(),
                                    226,
                                )
                            } else {
                                acc
                            };
                            ui.painter().rect_filled(play_rect, 6.0, play_fill);
                            let icon_center = Pos2::new(play_rect.left() + 14.5, play_rect.center().y);
                            if is_playing {
                                draw_pause_icon(ui.painter(), icon_center, 11.5, acc_fg);
                            } else {
                                draw_play_icon(ui.painter(), icon_center, 12.0, acc_fg);
                            }
                            ui.painter().text(
                                Pos2::new(play_rect.left() + 26.0, play_rect.center().y),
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

                            // Vector Loop toggle button
                            let (loop_rect, loop_resp) = ui.allocate_exact_size(
                                Vec2::new(56.0, 26.0),
                                Sense::click(),
                            );
                            let loop_fg = if loop_playback {
                                acc_fg
                            } else if loop_resp.hovered() {
                                TEXT_PRIMARY
                            } else {
                                TEXT_SECONDARY
                            };
                            let loop_bg = if loop_playback {
                                acc
                            } else if loop_resp.hovered() {
                                BG_HOVER
                            } else {
                                BG_CARD
                            };
                            let loop_border = if loop_playback {
                                acc
                            } else if loop_resp.hovered() {
                                BORDER_STRONG
                            } else {
                                BORDER_SUBTLE
                            };
                            ui.painter().rect_filled(loop_rect, 5.0, loop_bg);
                            ui.painter().rect_stroke(
                                loop_rect,
                                5.0,
                                Stroke::new(1.0, loop_border),
                                egui::StrokeKind::Inside,
                            );
                            draw_loop_icon(
                                ui.painter(),
                                Pos2::new(loop_rect.left() + 13.0, loop_rect.center().y),
                                loop_fg,
                            );
                            ui.painter().text(
                                Pos2::new(loop_rect.left() + 22.0, loop_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                "Loop",
                                egui::FontId::proportional(11.5),
                                loop_fg,
                            );
                            if loop_resp.on_hover_text("Toggle Loop Playback").clicked() {
                                action = PreviewAction::ToggleLoop;
                            }

                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(4.0);

                            // Tabular monospace timecode
                            ui.label(
                                RichText::new(format_timecode(playhead_sec))
                                    .monospace()
                                    .size(12.5)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!("/ {}", format_timecode(total_dur)))
                                    .monospace()
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );

                            // Clean right-aligned volume control with vector mute toggle & trailing fill slider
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
                                        .color(TEXT_SECONDARY),
                                    );
                                    ui.scope(|ui| {
                                        ui.visuals_mut().slider_trailing_fill = true;
                                        ui.visuals_mut().selection.bg_fill =
                                            Color32::from_rgba_unmultiplied(
                                                acc.r(),
                                                acc.g(),
                                                acc.b(),
                                                185,
                                            );
                                        ui.spacing_mut().slider_width = 76.0;
                                        ui.add(
                                            egui::Slider::new(master_volume, 0.0..=1.5)
                                                .show_value(false)
                                                .max_decimals(2),
                                        );
                                    });
                                    let (vol_rect, vol_resp) = ui.allocate_exact_size(
                                        Vec2::new(20.0, 20.0),
                                        Sense::click(),
                                    );
                                    draw_speaker_icon(
                                        ui.painter(),
                                        vol_rect.center(),
                                        *master_volume,
                                        if vol_resp.hovered() {
                                            TEXT_PRIMARY
                                        } else {
                                            TEXT_SECONDARY
                                        },
                                    );
                                    if vol_resp.on_hover_text("Toggle Master Mute").clicked() {
                                        *master_volume = if *master_volume > 0.01 { 0.0 } else { 1.0 };
                                    }
                                },
                            );
                        });
                    });
            });
        });

    action
}
