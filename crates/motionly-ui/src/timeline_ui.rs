use crate::inspector::TimelineSelection;
use crate::theme::{
    BG_BASE, BG_CARD, BG_ELEVATED, BG_HOVER, BG_PANEL, BORDER_STRONG, BORDER_SUBTLE, DANGER,
    SUCCESS, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, accent_color, accent_contrast_fg,
    format_timecode,
};
use egui::{Color32, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use motionly_core::{AccentTheme, MotionlyProject, Timeline, ZoomKeyframe};
use uuid::Uuid;

const CYAN_TRACK: Color32 = Color32::from_rgb(6, 182, 212);
const AMBER_TRACK: Color32 = Color32::from_rgb(245, 158, 11);
const EMERALD_WAVE: Color32 = Color32::from_rgb(52, 211, 153);
const VIDEO_CLIP_BG: Color32 = Color32::from_rgb(31, 32, 40); // #1F2028
const VIDEO_CLIP_BG_SEL: Color32 = Color32::from_rgb(42, 44, 55);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineTool {
    Select,
    Razor,
}

#[derive(Debug, Clone)]
pub enum DragMode {
    None,
    ScrubPlayhead,
    MoveVideo { id: Uuid, grab_dt: f64 },
    TrimVideoLeft { id: Uuid, orig_start: f64, orig_in: f64, orig_out: f64, speed: f32 },
    TrimVideoRight { id: Uuid, orig_start: f64, orig_in: f64, speed: f32, max_dur: f64 },
    MoveAudio { id: Uuid, grab_dt: f64 },
    TrimAudioLeft { id: Uuid, orig_start: f64, orig_in: f64, orig_out: f64, speed: f32 },
    TrimAudioRight { id: Uuid, orig_start: f64, orig_in: f64, speed: f32, max_dur: f64 },
    MoveText { id: Uuid, grab_dt: f64 },
    ResizeTextRight { id: Uuid },
    MoveZoom { id: Uuid, grab_dt: f64 },
    ResizeZoomRight { id: Uuid },
}

pub struct TimelineUiState {
    pub px_per_sec: f32,
    pub scroll_x_sec: f64,
    pub tool: TimelineTool,
    pub snap_enabled: bool,
    pub drag: DragMode,
    pub undo_snapshot_taken: bool,
}

impl Default for TimelineUiState {
    fn default() -> Self {
        Self {
            px_per_sec: 70.0,
            scroll_x_sec: 0.0,
            tool: TimelineTool::Select,
            snap_enabled: true,
            drag: DragMode::None,
            undo_snapshot_taken: false,
        }
    }
}

pub enum TimelineUiAction {
    None,
    PushUndo(String, Timeline),
    Seek(f64),
    SplitAtPlayhead,
    MergeSelected,
    AddZoomAt(f64),
    AddTextAt(f64),
    AddVideoTrack,
    AddAudioTrack,
    DeleteSelected,
    AudioModified,
}

#[derive(Clone, Copy)]
enum ToolGlyph {
    Select,
    Razor,
    Split,
    Merge,
    Zoom,
    Text,
    AddTrack,
    Delete,
    Snap,
}

fn draw_tool_glyph(painter: &egui::Painter, center: Pos2, glyph: ToolGlyph, color: Color32) {
    let s = Stroke::new(1.3, color);
    match glyph {
        ToolGlyph::Select => {
            let arrow = vec![
                Pos2::new(center.x - 3.5, center.y - 4.5),
                Pos2::new(center.x + 3.5, center.y + 0.5),
                Pos2::new(center.x - 0.5, center.y + 1.2),
                Pos2::new(center.x - 3.5, center.y + 4.5),
            ];
            painter.add(egui::Shape::convex_polygon(arrow, color, Stroke::NONE));
        }
        ToolGlyph::Razor => {
            painter.line_segment(
                [Pos2::new(center.x - 2.5, center.y + 4.5), Pos2::new(center.x + 2.5, center.y - 4.5)],
                Stroke::new(1.5, color),
            );
            painter.line_segment(
                [Pos2::new(center.x - 3.5, center.y - 2.0), Pos2::new(center.x + 3.5, center.y + 2.0)],
                Stroke::new(1.1, color),
            );
        }
        ToolGlyph::Split => {
            painter.line_segment(
                [Pos2::new(center.x, center.y - 4.5), Pos2::new(center.x, center.y + 4.5)],
                Stroke::new(1.4, color),
            );
            painter.line_segment(
                [Pos2::new(center.x - 4.0, center.y - 2.0), Pos2::new(center.x - 1.5, center.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x - 4.0, center.y + 2.0), Pos2::new(center.x - 1.5, center.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x + 4.0, center.y - 2.0), Pos2::new(center.x + 1.5, center.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x + 4.0, center.y + 2.0), Pos2::new(center.x + 1.5, center.y)],
                s,
            );
        }
        ToolGlyph::Merge => {
            painter.line_segment(
                [Pos2::new(center.x - 4.5, center.y), Pos2::new(center.x - 1.0, center.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(center.x + 1.0, center.y), Pos2::new(center.x + 4.5, center.y)],
                s,
            );
            painter.circle_filled(center, 1.8, color);
        }
        ToolGlyph::Zoom => {
            painter.circle_stroke(Pos2::new(center.x - 1.0, center.y - 1.0), 3.2, s);
            painter.line_segment(
                [Pos2::new(center.x + 1.4, center.y + 1.4), Pos2::new(center.x + 4.2, center.y + 4.2)],
                Stroke::new(1.5, color),
            );
        }
        ToolGlyph::Text => {
            painter.line_segment(
                [Pos2::new(center.x - 4.0, center.y - 4.0), Pos2::new(center.x + 4.0, center.y - 4.0)],
                Stroke::new(1.5, color),
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y - 4.0), Pos2::new(center.x, center.y + 4.5)],
                Stroke::new(1.5, color),
            );
        }
        ToolGlyph::AddTrack => {
            painter.line_segment(
                [Pos2::new(center.x - 3.8, center.y), Pos2::new(center.x + 3.8, center.y)],
                Stroke::new(1.5, color),
            );
            painter.line_segment(
                [Pos2::new(center.x, center.y - 3.8), Pos2::new(center.x, center.y + 3.8)],
                Stroke::new(1.5, color),
            );
        }
        ToolGlyph::Delete => {
            painter.line_segment(
                [Pos2::new(center.x - 3.5, center.y - 3.5), Pos2::new(center.x + 3.5, center.y + 3.5)],
                Stroke::new(1.4, color),
            );
            painter.line_segment(
                [Pos2::new(center.x + 3.5, center.y - 3.5), Pos2::new(center.x - 3.5, center.y + 3.5)],
                Stroke::new(1.4, color),
            );
        }
        ToolGlyph::Snap => {
            painter.line_segment(
                [Pos2::new(center.x - 3.0, center.y - 4.0), Pos2::new(center.x - 3.0, center.y + 1.5)],
                Stroke::new(1.5, color),
            );
            painter.line_segment(
                [Pos2::new(center.x + 3.0, center.y - 4.0), Pos2::new(center.x + 3.0, center.y + 1.5)],
                Stroke::new(1.5, color),
            );
            painter.line_segment(
                [Pos2::new(center.x - 3.0, center.y + 1.5), Pos2::new(center.x, center.y + 4.2)],
                Stroke::new(1.5, color),
            );
            painter.line_segment(
                [Pos2::new(center.x + 3.0, center.y + 1.5), Pos2::new(center.x, center.y + 4.2)],
                Stroke::new(1.5, color),
            );
        }
    }
}

fn icon_text_button(
    ui: &mut egui::Ui,
    glyph: ToolGlyph,
    label: &str,
    fill: Color32,
    hover_fill: Color32,
    border: Color32,
    fg: Color32,
    tooltip: Option<&str>,
) -> egui::Response {
    let font = egui::FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), fg);
    let total_w = (24.0 + galley.size().x + 8.0).max(48.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, 24.0), Sense::click());
    let bg = if resp.hovered() { hover_fill } else { fill };
    let bcol = if resp.hovered() && border == BORDER_SUBTLE {
        BORDER_STRONG
    } else {
        border
    };
    ui.painter().rect_filled(rect, 5.0, bg);
    ui.painter().rect_stroke(rect, 5.0, Stroke::new(1.0, bcol), egui::StrokeKind::Inside);
    draw_tool_glyph(ui.painter(), Pos2::new(rect.left() + 12.0, rect.center().y), glyph, fg);
    ui.painter().text(
        Pos2::new(rect.left() + 21.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    if let Some(tip) = tooltip {
        resp.on_hover_text(tip)
    } else {
        resp
    }
}

fn toolbar_button(
    ui: &mut egui::Ui,
    glyph: ToolGlyph,
    label: &str,
    tooltip: Option<&str>,
) -> egui::Response {
    icon_text_button(
        ui,
        glyph,
        label,
        BG_CARD,
        BG_HOVER,
        BORDER_SUBTLE,
        TEXT_PRIMARY,
        tooltip,
    )
}

fn segmented_tool_pill(
    ui: &mut egui::Ui,
    glyph: ToolGlyph,
    label: &str,
    active: bool,
    acc: Color32,
    acc_fg: Color32,
) -> egui::Response {
    let font = egui::FontId::proportional(11.5);
    let fg = if active { acc_fg } else { TEXT_SECONDARY };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), fg);
    let w = (22.0 + galley.size().x + 8.0).max(74.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click());
    let bg = if active {
        acc
    } else if resp.hovered() {
        BG_ELEVATED
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 5.0, bg);
    let draw_fg = if !active && resp.hovered() { TEXT_PRIMARY } else { fg };
    draw_tool_glyph(ui.painter(), Pos2::new(rect.left() + 11.0, rect.center().y), glyph, draw_fg);
    ui.painter().text(
        Pos2::new(rect.left() + 20.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        draw_fg,
    );
    resp
}

pub fn render_timeline(
    ui: &mut egui::Ui,
    state: &mut TimelineUiState,
    project: &mut MotionlyProject,
    playhead_sec: &mut f64,
    selection: &mut TimelineSelection,
    accent: AccentTheme,
) -> TimelineUiAction {
    let mut action = TimelineUiAction::None;
    let acc = accent_color(accent);
    let acc_fg = accent_contrast_fg(accent);

    egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(10.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());

                // Sleek Pro NLE Toolbar
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;

                    // Segmented Select (V) | Razor (S) pill
                    egui::Frame::new()
                        .fill(BG_BASE)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .corner_radius(7.0)
                        .inner_margin(Margin::same(2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if segmented_tool_pill(
                                    ui,
                                    ToolGlyph::Select,
                                    "Select (V)",
                                    state.tool == TimelineTool::Select,
                                    acc,
                                    acc_fg,
                                )
                                .on_hover_text("Select & Trim Tool (V)")
                                .clicked()
                                {
                                    state.tool = TimelineTool::Select;
                                }

                                if segmented_tool_pill(
                                    ui,
                                    ToolGlyph::Razor,
                                    "Razor (S)",
                                    state.tool == TimelineTool::Razor,
                                    acc,
                                    acc_fg,
                                )
                                .on_hover_text("Razor Cut Tool (S)")
                                .clicked()
                                {
                                    state.tool = TimelineTool::Razor;
                                }
                            });
                        });

                    ui.separator();

                    if toolbar_button(
                        ui,
                        ToolGlyph::Split,
                        "Split",
                        Some("Split selected clip at playhead (S)"),
                    )
                    .clicked()
                    {
                        action = TimelineUiAction::SplitAtPlayhead;
                    }
                    if toolbar_button(
                        ui,
                        ToolGlyph::Merge,
                        "Merge",
                        Some("Merge selected clip with next"),
                    )
                    .clicked()
                    {
                        action = TimelineUiAction::MergeSelected;
                    }
                    if toolbar_button(
                        ui,
                        ToolGlyph::Zoom,
                        "Zoom (Z)",
                        Some("Add zoom keyframe at playhead (Z)"),
                    )
                    .clicked()
                    {
                        action = TimelineUiAction::AddZoomAt(*playhead_sec);
                    }
                    if toolbar_button(
                        ui,
                        ToolGlyph::Text,
                        "Text (T)",
                        Some("Add text overlay at playhead (T)"),
                    )
                    .clicked()
                    {
                        action = TimelineUiAction::AddTextAt(*playhead_sec);
                    }
                    if toolbar_button(ui, ToolGlyph::AddTrack, "Video", Some("Add Video Track"))
                        .clicked()
                    {
                        action = TimelineUiAction::AddVideoTrack;
                    }
                    if toolbar_button(ui, ToolGlyph::AddTrack, "Audio", Some("Add Audio Track"))
                        .clicked()
                    {
                        action = TimelineUiAction::AddAudioTrack;
                    }

                    let del_fill = Color32::from_rgba_unmultiplied(
                        DANGER.r(),
                        DANGER.g(),
                        DANGER.b(),
                        22,
                    );
                    let del_hover = Color32::from_rgba_unmultiplied(
                        DANGER.r(),
                        DANGER.g(),
                        DANGER.b(),
                        40,
                    );
                    let del_stroke = Color32::from_rgba_unmultiplied(
                        DANGER.r(),
                        DANGER.g(),
                        DANGER.b(),
                        110,
                    );
                    if icon_text_button(
                        ui,
                        ToolGlyph::Delete,
                        "Delete",
                        del_fill,
                        del_hover,
                        del_stroke,
                        DANGER,
                        Some("Delete selected item (Del)"),
                    )
                    .clicked()
                    {
                        action = TimelineUiAction::DeleteSelected;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            RichText::new(format!(
                                "{:.1}x · {:.0}px",
                                state.px_per_sec / 70.0,
                                state.px_per_sec
                            ))
                            .monospace()
                            .size(10.5)
                            .color(TEXT_SECONDARY),
                        );
                        ui.scope(|ui| {
                            ui.visuals_mut().slider_trailing_fill = true;
                            ui.visuals_mut().selection.bg_fill =
                                Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 185);
                            ui.spacing_mut().slider_width = 88.0;
                            ui.add(
                                egui::Slider::new(&mut state.px_per_sec, 12.0..=260.0)
                                    .show_value(false),
                            );
                        });
                        ui.label(
                            RichText::new("ZOOM")
                                .monospace()
                                .size(10.0)
                                .color(TEXT_MUTED),
                        );

                        if icon_text_button(
                            ui,
                            ToolGlyph::Snap,
                            "Snap",
                            if state.snap_enabled { acc } else { BG_CARD },
                            if state.snap_enabled { acc } else { BG_HOVER },
                            if state.snap_enabled { acc } else { BORDER_SUBTLE },
                            if state.snap_enabled {
                                acc_fg
                            } else {
                                TEXT_SECONDARY
                            },
                            Some("Toggle Playhead Snapping"),
                        )
                        .clicked()
                        {
                            state.snap_enabled = !state.snap_enabled;
                        }
                    });
                });

                ui.add_space(5.0);
                let (div_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 1.0),
                    Sense::hover(),
                );
                ui.painter().rect_filled(div_rect, 0.0, BORDER_SUBTLE);
                ui.add_space(5.0);

                let header_w = 156.0;
                let ruler_h = 28.0;
                let zoom_row_h = 30.0;
                let text_row_h = 28.0;
                let video_row_h = 48.0;
                let audio_row_h = 48.0;

                let avail = ui.available_size();
                let canvas_w = (avail.x - header_w - 14.0).max(240.0);
                let total_dur = project.timeline.total_duration().max(15.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height((avail.y - 2.0).max(160.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;

                            // Ruler Row
                            let mut ruler_rect = Rect::NOTHING;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let (lh, _) = ui.allocate_exact_size(
                                    Vec2::new(header_w, ruler_h),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(lh, 5.0, BG_ELEVATED);
                                ui.painter().rect_stroke(
                                    lh,
                                    5.0,
                                    Stroke::new(1.0, BORDER_SUBTLE),
                                    egui::StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    lh.center(),
                                    egui::Align2::CENTER_CENTER,
                                    format_timecode(*playhead_sec),
                                    egui::FontId::monospace(12.0),
                                    TEXT_PRIMARY,
                                );

                                let (r, resp) = ui.allocate_exact_size(
                                    Vec2::new(canvas_w, ruler_h),
                                    Sense::click_and_drag(),
                                );
                                ruler_rect = r;
                                draw_ruler(
                                    ui.painter(),
                                    r,
                                    state.scroll_x_sec,
                                    state.px_per_sec,
                                    total_dur,
                                );

                                let scroll_delta = ui.input(|i| i.smooth_scroll_delta);
                                if resp.hovered() && scroll_delta.x.abs() > 0.1 {
                                    state.scroll_x_sec = (state.scroll_x_sec
                                        - scroll_delta.x as f64 / state.px_per_sec as f64)
                                        .max(0.0);
                                }

                                if resp.clicked() || resp.drag_started() || resp.dragged() {
                                    if let Some(pos) = resp.interact_pointer_pos() {
                                        let t = x_to_time(
                                            pos.x,
                                            r.left(),
                                            state.scroll_x_sec,
                                            state.px_per_sec,
                                        );
                                        *playhead_sec = t;
                                        action = TimelineUiAction::Seek(t);
                                        state.drag = DragMode::ScrubPlayhead;
                                    }
                                }
                            });

                            let top_y = ruler_rect.top();

                            // 1. Smart Zoom Track
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let (lh, _) = ui.allocate_exact_size(
                                    Vec2::new(header_w, zoom_row_h),
                                    Sense::hover(),
                                );
                                draw_track_header(
                                    ui.painter(),
                                    lh,
                                    "Zoom & Camera",
                                    CYAN_TRACK,
                                    8.0,
                                );

                                let (lane, lane_resp) = ui.allocate_exact_size(
                                    Vec2::new(canvas_w, zoom_row_h),
                                    Sense::click(),
                                );
                                draw_lane_bg(ui.painter(), lane);

                                if lane_resp.double_clicked() {
                                    if let Some(pos) = lane_resp.interact_pointer_pos() {
                                        let t = x_to_time(
                                            pos.x,
                                            lane.left(),
                                            state.scroll_x_sec,
                                            state.px_per_sec,
                                        );
                                        action = TimelineUiAction::AddZoomAt(t);
                                    }
                                }

                                let kfs = project.timeline.zoom_keyframes.clone();
                                for kf in kfs {
                                    let x0 = time_to_x(
                                        kf.start_sec,
                                        lane.left(),
                                        state.scroll_x_sec,
                                        state.px_per_sec,
                                    );
                                    let x1 = time_to_x(
                                        kf.end_sec(),
                                        lane.left(),
                                        state.scroll_x_sec,
                                        state.px_per_sec,
                                    );
                                    if x1 < lane.left() || x0 > lane.right() {
                                        continue;
                                    }
                                    let rect = Rect::from_min_max(
                                        Pos2::new(x0.max(lane.left()), lane.top() + 3.0),
                                        Pos2::new(
                                            x1.min(lane.right()).max(x0.max(lane.left()) + 16.0),
                                            lane.bottom() - 3.0,
                                        ),
                                    );
                                    let is_sel =
                                        *selection == TimelineSelection::ZoomKeyframe(kf.id);
                                    let fill = if kf.is_auto {
                                        Color32::from_rgb(13, 30, 36)
                                    } else {
                                        Color32::from_rgb(20, 36, 44)
                                    };
                                    let stroke_col = if is_sel {
                                        Color32::WHITE
                                    } else {
                                        CYAN_TRACK
                                    };
                                    ui.painter().rect_filled(rect, 5.0, fill);
                                    ui.painter().rect_stroke(
                                        rect,
                                        5.0,
                                        Stroke::new(if is_sel { 1.6 } else { 1.0 }, stroke_col),
                                        egui::StrokeKind::Inside,
                                    );
                                    // Right resize handle indicator
                                    if rect.width() > 20.0 {
                                        let rx = rect.right() - 4.0;
                                        ui.painter().line_segment(
                                            [
                                                Pos2::new(rx, rect.top() + 5.0),
                                                Pos2::new(rx, rect.bottom() - 5.0),
                                            ],
                                            Stroke::new(1.5, CYAN_TRACK),
                                        );
                                    }

                                    let clip_p = ui
                                        .painter()
                                        .with_clip_rect(rect.shrink2(Vec2::new(5.0, 1.0)));
                                    let label = format!(
                                        "{:.1}×{}",
                                        kf.zoom,
                                        if kf.is_auto { " Auto" } else { "" }
                                    );
                                    let text = truncate_text(
                                        &clip_p,
                                        &label,
                                        egui::FontId::monospace(10.5),
                                        (rect.width() - 12.0).max(0.0),
                                    );
                                    clip_p.text(
                                        rect.left_center() + Vec2::new(6.0, 0.0),
                                        egui::Align2::LEFT_CENTER,
                                        text,
                                        egui::FontId::monospace(10.5),
                                        TEXT_PRIMARY,
                                    );

                                    let resp = ui.interact(
                                        rect,
                                        ui.make_persistent_id(("kf", kf.id)),
                                        Sense::click_and_drag(),
                                    );
                                    if resp.clicked() {
                                        *selection = TimelineSelection::ZoomKeyframe(kf.id);
                                    }
                                    if resp.drag_started() {
                                        *selection = TimelineSelection::ZoomKeyframe(kf.id);
                                        if let Some(p) = resp.interact_pointer_pos() {
                                            if (p.x - rect.right()).abs() < 8.0 {
                                                state.drag = DragMode::ResizeZoomRight { id: kf.id };
                                            } else {
                                                let grab_t = x_to_time(
                                                    p.x,
                                                    lane.left(),
                                                    state.scroll_x_sec,
                                                    state.px_per_sec,
                                                );
                                                state.drag = DragMode::MoveZoom {
                                                    id: kf.id,
                                                    grab_dt: grab_t - kf.start_sec,
                                                };
                                            }
                                            state.undo_snapshot_taken = false;
                                        }
                                    }
                                }

                                handle_zoom_drag(ui, state, project, lane, &mut action);
                            });

                            // 2. Text & Captions Track
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let (lh, _) = ui.allocate_exact_size(
                                    Vec2::new(header_w, text_row_h),
                                    Sense::hover(),
                                );
                                draw_track_header(
                                    ui.painter(),
                                    lh,
                                    "Text & Subtitles",
                                    AMBER_TRACK,
                                    8.0,
                                );

                                let (lane, lane_resp) = ui.allocate_exact_size(
                                    Vec2::new(canvas_w, text_row_h),
                                    Sense::click(),
                                );
                                draw_lane_bg(ui.painter(), lane);

                                if lane_resp.double_clicked() {
                                    if let Some(pos) = lane_resp.interact_pointer_pos() {
                                        let t = x_to_time(
                                            pos.x,
                                            lane.left(),
                                            state.scroll_x_sec,
                                            state.px_per_sec,
                                        );
                                        action = TimelineUiAction::AddTextAt(t);
                                    }
                                }

                                let overlays = project.timeline.text_overlays.clone();
                                for ov in overlays {
                                    let x0 = time_to_x(
                                        ov.start_sec,
                                        lane.left(),
                                        state.scroll_x_sec,
                                        state.px_per_sec,
                                    );
                                    let x1 = time_to_x(
                                        ov.end_sec(),
                                        lane.left(),
                                        state.scroll_x_sec,
                                        state.px_per_sec,
                                    );
                                    if x1 < lane.left() || x0 > lane.right() {
                                        continue;
                                    }
                                    let rect = Rect::from_min_max(
                                        Pos2::new(x0.max(lane.left()), lane.top() + 3.0),
                                        Pos2::new(
                                            x1.min(lane.right()).max(x0.max(lane.left()) + 16.0),
                                            lane.bottom() - 3.0,
                                        ),
                                    );
                                    let is_sel =
                                        *selection == TimelineSelection::TextOverlay(ov.id);
                                    ui.painter().rect_filled(
                                        rect,
                                        5.0,
                                        Color32::from_rgb(36, 28, 16),
                                    );
                                    ui.painter().rect_stroke(
                                        rect,
                                        5.0,
                                        Stroke::new(
                                            if is_sel { 1.6 } else { 1.0 },
                                            if is_sel { Color32::WHITE } else { AMBER_TRACK },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    if rect.width() > 20.0 {
                                        let rx = rect.right() - 4.0;
                                        ui.painter().line_segment(
                                            [
                                                Pos2::new(rx, rect.top() + 5.0),
                                                Pos2::new(rx, rect.bottom() - 5.0),
                                            ],
                                            Stroke::new(1.5, AMBER_TRACK),
                                        );
                                    }

                                    let raw_txt = ov.text.lines().next().unwrap_or("Text");
                                    let clip_p = ui
                                        .painter()
                                        .with_clip_rect(rect.shrink2(Vec2::new(5.0, 1.0)));
                                    let font = egui::FontId::proportional(11.0);
                                    let txt = truncate_text(
                                        &clip_p,
                                        raw_txt,
                                        font.clone(),
                                        (rect.width() - 12.0).max(0.0),
                                    );
                                    clip_p.text(
                                        rect.left_center() + Vec2::new(6.0, 0.0),
                                        egui::Align2::LEFT_CENTER,
                                        txt,
                                        font,
                                        TEXT_PRIMARY,
                                    );

                                    let resp = ui.interact(
                                        rect,
                                        ui.make_persistent_id(("txt", ov.id)),
                                        Sense::click_and_drag(),
                                    );
                                    if resp.clicked() {
                                        *selection = TimelineSelection::TextOverlay(ov.id);
                                    }
                                    if resp.drag_started() {
                                        *selection = TimelineSelection::TextOverlay(ov.id);
                                        if let Some(p) = resp.interact_pointer_pos() {
                                            if (p.x - rect.right()).abs() < 8.0 {
                                                state.drag =
                                                    DragMode::ResizeTextRight { id: ov.id };
                                            } else {
                                                let grab_t = x_to_time(
                                                    p.x,
                                                    lane.left(),
                                                    state.scroll_x_sec,
                                                    state.px_per_sec,
                                                );
                                                state.drag = DragMode::MoveText {
                                                    id: ov.id,
                                                    grab_dt: grab_t - ov.start_sec,
                                                };
                                            }
                                            state.undo_snapshot_taken = false;
                                        }
                                    }
                                }

                                handle_text_drag(ui, state, project, lane, &mut action);
                            });

                            // 3. Video Tracks
                            let v_count = project.timeline.video_tracks.len();
                            for t_idx in 0..v_count {
                                let (track_name, visible, locked) = {
                                    let t = &project.timeline.video_tracks[t_idx];
                                    (t.name.clone(), t.visible, t.locked)
                                };
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let (lh, _) = ui.allocate_exact_size(
                                        Vec2::new(header_w, video_row_h),
                                        Sense::hover(),
                                    );
                                    draw_track_header(
                                        ui.painter(),
                                        lh,
                                        &track_name,
                                        acc,
                                        52.0,
                                    );

                                    let vis_rect = Rect::from_min_size(
                                        Pos2::new(lh.right() - 48.0, lh.center().y - 9.0),
                                        Vec2::new(20.0, 18.0),
                                    );
                                    let lock_rect = Rect::from_min_size(
                                        Pos2::new(lh.right() - 25.0, lh.center().y - 9.0),
                                        Vec2::new(20.0, 18.0),
                                    );
                                    if ui
                                        .interact(
                                            vis_rect,
                                            ui.make_persistent_id(("vvis", t_idx)),
                                            Sense::click(),
                                        )
                                        .clicked()
                                    {
                                        project.timeline.video_tracks[t_idx].visible = !visible;
                                    }
                                    if ui
                                        .interact(
                                            lock_rect,
                                            ui.make_persistent_id(("vlock", t_idx)),
                                            Sense::click(),
                                        )
                                        .clicked()
                                    {
                                        project.timeline.video_tracks[t_idx].locked = !locked;
                                    }
                                    draw_mini_pill(
                                        ui.painter(),
                                        vis_rect,
                                        if visible { "V" } else { "-" },
                                        visible,
                                        acc,
                                        BG_CARD,
                                    );
                                    draw_mini_pill(
                                        ui.painter(),
                                        lock_rect,
                                        if locked { "L" } else { "U" },
                                        locked,
                                        DANGER,
                                        Color32::from_rgba_unmultiplied(
                                            DANGER.r(),
                                            DANGER.g(),
                                            DANGER.b(),
                                            30,
                                        ),
                                    );

                                    let (lane, _) = ui.allocate_exact_size(
                                        Vec2::new(canvas_w, video_row_h),
                                        Sense::hover(),
                                    );
                                    draw_lane_bg(ui.painter(), lane);

                                    let clips = project.timeline.video_tracks[t_idx].clips.clone();
                                    for clip in clips {
                                        let x0 = time_to_x(
                                            clip.timeline_start_sec,
                                            lane.left(),
                                            state.scroll_x_sec,
                                            state.px_per_sec,
                                        );
                                        let x1 = time_to_x(
                                            clip.timeline_end(),
                                            lane.left(),
                                            state.scroll_x_sec,
                                            state.px_per_sec,
                                        );
                                        if x1 < lane.left() || x0 > lane.right() {
                                            continue;
                                        }
                                        let rect = Rect::from_min_max(
                                            Pos2::new(x0.max(lane.left()), lane.top() + 3.0),
                                            Pos2::new(
                                                x1.min(lane.right())
                                                    .max(x0.max(lane.left()) + 14.0),
                                                lane.bottom() - 3.0,
                                            ),
                                        );
                                        let is_sel =
                                            *selection == TimelineSelection::VideoClip(clip.id);
                                        let fill = if is_sel {
                                            VIDEO_CLIP_BG_SEL
                                        } else {
                                            VIDEO_CLIP_BG
                                        };
                                        ui.painter().rect_filled(rect, 5.0, fill);
                                        ui.painter().rect_stroke(
                                            rect,
                                            5.0,
                                            Stroke::new(
                                                if is_sel { 1.6 } else { 1.0 },
                                                if is_sel { Color32::WHITE } else { BORDER_STRONG },
                                            ),
                                            egui::StrokeKind::Inside,
                                        );

                                        // Pure white 2px top edge on video clips
                                        let stripe = Rect::from_min_size(
                                            Pos2::new(rect.left() + 1.0, rect.top() + 1.0),
                                            Vec2::new((rect.width() - 2.0).max(0.0), 2.0),
                                        );
                                        ui.painter().rect_filled(stripe, 1.5, Color32::WHITE);

                                        // Left & right trim grab handles
                                        if rect.width() > 22.0 {
                                            for gx in [rect.left() + 4.0, rect.right() - 4.0] {
                                                ui.painter().line_segment(
                                                    [
                                                        Pos2::new(gx, rect.center().y - 7.0),
                                                        Pos2::new(gx, rect.center().y + 7.0),
                                                    ],
                                                    Stroke::new(1.5, TEXT_MUTED),
                                                );
                                            }
                                        }

                                        let mut tag = clip.name.clone();
                                        if (clip.speed - 1.0).abs() > 0.02 {
                                            tag.push_str(&format!("  {:.2}×", clip.speed));
                                        }
                                        if clip.effects.chroma_key.enabled {
                                            tag.push_str("  [CK]");
                                        }

                                        let clip_p = ui
                                            .painter()
                                            .with_clip_rect(rect.shrink2(Vec2::new(9.0, 2.0)));
                                        let font = egui::FontId::proportional(11.5);
                                        let txt = truncate_text(
                                            &clip_p,
                                            &tag,
                                            font.clone(),
                                            (rect.width() - 20.0).max(0.0),
                                        );
                                        clip_p.text(
                                            rect.left_center() + Vec2::new(10.0, 1.0),
                                            egui::Align2::LEFT_CENTER,
                                            txt,
                                            font,
                                            TEXT_PRIMARY,
                                        );

                                        let resp = ui.interact(
                                            rect,
                                            ui.make_persistent_id(("vclip", clip.id)),
                                            Sense::click_and_drag(),
                                        );
                                        if resp.clicked() {
                                            if state.tool == TimelineTool::Razor && !locked {
                                                if let Some(p) = resp.interact_pointer_pos() {
                                                    let cut_t = x_to_time(
                                                        p.x,
                                                        lane.left(),
                                                        state.scroll_x_sec,
                                                        state.px_per_sec,
                                                    );
                                                    let snap = project.timeline.clone();
                                                    if project
                                                        .timeline
                                                        .split_video_clip(clip.id, cut_t)
                                                        .is_some()
                                                    {
                                                        action = TimelineUiAction::PushUndo(
                                                            "Split Video Clip".into(),
                                                            snap,
                                                        );
                                                    }
                                                }
                                            } else {
                                                *selection =
                                                    TimelineSelection::VideoClip(clip.id);
                                            }
                                        }
                                        if resp.drag_started()
                                            && !locked
                                            && state.tool == TimelineTool::Select
                                        {
                                            *selection = TimelineSelection::VideoClip(clip.id);
                                            if let Some(p) = resp.interact_pointer_pos() {
                                                if (p.x - rect.left()).abs() < 9.0 {
                                                    state.drag = DragMode::TrimVideoLeft {
                                                        id: clip.id,
                                                        orig_start: clip.timeline_start_sec,
                                                        orig_in: clip.source_in_sec,
                                                        orig_out: clip.source_out_sec,
                                                        speed: clip.speed,
                                                    };
                                                } else if (p.x - rect.right()).abs() < 9.0 {
                                                    state.drag = DragMode::TrimVideoRight {
                                                        id: clip.id,
                                                        orig_start: clip.timeline_start_sec,
                                                        orig_in: clip.source_in_sec,
                                                        speed: clip.speed,
                                                        max_dur: clip.source_duration_sec,
                                                    };
                                                } else {
                                                    let grab_t = x_to_time(
                                                        p.x,
                                                        lane.left(),
                                                        state.scroll_x_sec,
                                                        state.px_per_sec,
                                                    );
                                                    state.drag = DragMode::MoveVideo {
                                                        id: clip.id,
                                                        grab_dt: grab_t - clip.timeline_start_sec,
                                                    };
                                                }
                                                state.undo_snapshot_taken = false;
                                            }
                                        }
                                    }

                                    handle_video_drag(
                                        ui,
                                        state,
                                        project,
                                        lane,
                                        *playhead_sec,
                                        &mut action,
                                    );
                                });
                            }

                            // 4. Audio Tracks with Crisp Waveform Bars
                            let a_count = project.timeline.audio_tracks.len();
                            for t_idx in 0..a_count {
                                let (track_name, muted, solo, locked) = {
                                    let t = &project.timeline.audio_tracks[t_idx];
                                    (t.name.clone(), t.muted, t.solo, t.locked)
                                };
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let (lh, _) = ui.allocate_exact_size(
                                        Vec2::new(header_w, audio_row_h),
                                        Sense::hover(),
                                    );
                                    draw_track_header(
                                        ui.painter(),
                                        lh,
                                        &track_name,
                                        SUCCESS,
                                        52.0,
                                    );

                                    let m_rect = Rect::from_min_size(
                                        Pos2::new(lh.right() - 48.0, lh.center().y - 9.0),
                                        Vec2::new(20.0, 18.0),
                                    );
                                    let s_rect = Rect::from_min_size(
                                        Pos2::new(lh.right() - 25.0, lh.center().y - 9.0),
                                        Vec2::new(20.0, 18.0),
                                    );
                                    if ui
                                        .interact(
                                            m_rect,
                                            ui.make_persistent_id(("amute", t_idx)),
                                            Sense::click(),
                                        )
                                        .clicked()
                                    {
                                        project.timeline.audio_tracks[t_idx].muted = !muted;
                                        action = TimelineUiAction::AudioModified;
                                    }
                                    if ui
                                        .interact(
                                            s_rect,
                                            ui.make_persistent_id(("asolo", t_idx)),
                                            Sense::click(),
                                        )
                                        .clicked()
                                    {
                                        project.timeline.audio_tracks[t_idx].solo = !solo;
                                        action = TimelineUiAction::AudioModified;
                                    }
                                    draw_mini_pill(
                                        ui.painter(),
                                        m_rect,
                                        "M",
                                        muted,
                                        DANGER,
                                        Color32::from_rgba_unmultiplied(
                                            DANGER.r(),
                                            DANGER.g(),
                                            DANGER.b(),
                                            30,
                                        ),
                                    );
                                    draw_mini_pill(
                                        ui.painter(),
                                        s_rect,
                                        "S",
                                        solo,
                                        AMBER_TRACK,
                                        Color32::from_rgba_unmultiplied(
                                            AMBER_TRACK.r(),
                                            AMBER_TRACK.g(),
                                            AMBER_TRACK.b(),
                                            30,
                                        ),
                                    );

                                    let (lane, _) = ui.allocate_exact_size(
                                        Vec2::new(canvas_w, audio_row_h),
                                        Sense::hover(),
                                    );
                                    draw_lane_bg(ui.painter(), lane);

                                    let clips = project.timeline.audio_tracks[t_idx].clips.clone();
                                    for clip in clips {
                                        let x0 = time_to_x(
                                            clip.timeline_start_sec,
                                            lane.left(),
                                            state.scroll_x_sec,
                                            state.px_per_sec,
                                        );
                                        let x1 = time_to_x(
                                            clip.timeline_end(),
                                            lane.left(),
                                            state.scroll_x_sec,
                                            state.px_per_sec,
                                        );
                                        if x1 < lane.left() || x0 > lane.right() {
                                            continue;
                                        }
                                        let rect = Rect::from_min_max(
                                            Pos2::new(x0.max(lane.left()), lane.top() + 3.0),
                                            Pos2::new(
                                                x1.min(lane.right())
                                                    .max(x0.max(lane.left()) + 14.0),
                                                lane.bottom() - 3.0,
                                            ),
                                        );
                                        let is_sel =
                                            *selection == TimelineSelection::AudioClip(clip.id);
                                        let fill = if is_sel {
                                            Color32::from_rgb(18, 32, 27)
                                        } else {
                                            Color32::from_rgb(13, 22, 19)
                                        };
                                        ui.painter().rect_filled(rect, 5.0, fill);
                                        ui.painter().rect_stroke(
                                            rect,
                                            5.0,
                                            Stroke::new(
                                                if is_sel { 1.6 } else { 1.0 },
                                                if is_sel {
                                                    Color32::WHITE
                                                } else {
                                                    Color32::from_rgba_unmultiplied(
                                                        EMERALD_WAVE.r(),
                                                        EMERALD_WAVE.g(),
                                                        EMERALD_WAVE.b(),
                                                        140,
                                                    )
                                                },
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        let a_stripe = Rect::from_min_size(
                                            Pos2::new(rect.left() + 1.0, rect.top() + 1.0),
                                            Vec2::new((rect.width() - 2.0).max(0.0), 2.0),
                                        );
                                        ui.painter().rect_filled(a_stripe, 1.5, EMERALD_WAVE);

                                        // Subtle center zero line & crisp emerald/white waveform bars
                                        let clip_p = ui
                                            .painter()
                                            .with_clip_rect(rect.shrink2(Vec2::new(2.0, 2.0)));
                                        clip_p.line_segment(
                                            [
                                                Pos2::new(rect.left() + 2.0, rect.center().y),
                                                Pos2::new(rect.right() - 2.0, rect.center().y),
                                            ],
                                            Stroke::new(
                                                1.0,
                                                Color32::from_rgba_unmultiplied(
                                                    EMERALD_WAVE.r(),
                                                    EMERALD_WAVE.g(),
                                                    EMERALD_WAVE.b(),
                                                    48,
                                                ),
                                            ),
                                        );
                                        draw_waveform(
                                            &clip_p,
                                            rect,
                                            &clip.waveform_peaks,
                                            clip.source_in_sec,
                                            clip.source_out_sec,
                                            clip.source_duration_sec,
                                            EMERALD_WAVE,
                                        );

                                        let font = egui::FontId::proportional(10.5);
                                        let txt = truncate_text(
                                            &clip_p,
                                            &clip.name,
                                            font.clone(),
                                            (rect.width() - 14.0).max(0.0),
                                        );
                                        clip_p.text(
                                            rect.left_top() + Vec2::new(6.0, 3.0),
                                            egui::Align2::LEFT_TOP,
                                            txt,
                                            font,
                                            TEXT_PRIMARY,
                                        );

                                        let resp = ui.interact(
                                            rect,
                                            ui.make_persistent_id(("aclip", clip.id)),
                                            Sense::click_and_drag(),
                                        );
                                        if resp.clicked() {
                                            if state.tool == TimelineTool::Razor && !locked {
                                                if let Some(p) = resp.interact_pointer_pos() {
                                                    let cut_t = x_to_time(
                                                        p.x,
                                                        lane.left(),
                                                        state.scroll_x_sec,
                                                        state.px_per_sec,
                                                    );
                                                    let snap = project.timeline.clone();
                                                    if project
                                                        .timeline
                                                        .split_audio_clip(clip.id, cut_t)
                                                        .is_some()
                                                    {
                                                        action = TimelineUiAction::PushUndo(
                                                            "Split Audio Clip".into(),
                                                            snap,
                                                        );
                                                    }
                                                }
                                            } else {
                                                *selection =
                                                    TimelineSelection::AudioClip(clip.id);
                                            }
                                        }
                                        if resp.drag_started()
                                            && !locked
                                            && state.tool == TimelineTool::Select
                                        {
                                            *selection = TimelineSelection::AudioClip(clip.id);
                                            if let Some(p) = resp.interact_pointer_pos() {
                                                if (p.x - rect.left()).abs() < 9.0 {
                                                    state.drag = DragMode::TrimAudioLeft {
                                                        id: clip.id,
                                                        orig_start: clip.timeline_start_sec,
                                                        orig_in: clip.source_in_sec,
                                                        orig_out: clip.source_out_sec,
                                                        speed: clip.speed,
                                                    };
                                                } else if (p.x - rect.right()).abs() < 9.0 {
                                                    state.drag = DragMode::TrimAudioRight {
                                                        id: clip.id,
                                                        orig_start: clip.timeline_start_sec,
                                                        orig_in: clip.source_in_sec,
                                                        speed: clip.speed,
                                                        max_dur: clip.source_duration_sec,
                                                    };
                                                } else {
                                                    let grab_t = x_to_time(
                                                        p.x,
                                                        lane.left(),
                                                        state.scroll_x_sec,
                                                        state.px_per_sec,
                                                    );
                                                    state.drag = DragMode::MoveAudio {
                                                        id: clip.id,
                                                        grab_dt: grab_t - clip.timeline_start_sec,
                                                    };
                                                }
                                                state.undo_snapshot_taken = false;
                                            }
                                        }
                                    }

                                    handle_audio_drag(
                                        ui,
                                        state,
                                        project,
                                        lane,
                                        *playhead_sec,
                                        &mut action,
                                    );
                                });
                            }

                            // Global Playhead Needle across ruler + all tracks
                            let ph_x = time_to_x(
                                *playhead_sec,
                                ruler_rect.left(),
                                state.scroll_x_sec,
                                state.px_per_sec,
                            );
                            if ph_x >= ruler_rect.left() && ph_x <= ruler_rect.right() {
                                let bottom_y = ui.min_rect().bottom();
                                let ph_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                    Pos2::new(ruler_rect.left() - 7.0, top_y),
                                    Pos2::new(ruler_rect.right() + 7.0, bottom_y),
                                ));
                                ph_clip.line_segment(
                                    [Pos2::new(ph_x, top_y + 12.0), Pos2::new(ph_x, bottom_y)],
                                    Stroke::new(1.8, DANGER),
                                );
                                // Crisp red diamond playhead handle
                                let diamond = vec![
                                    Pos2::new(ph_x, top_y + 1.0),
                                    Pos2::new(ph_x + 6.0, top_y + 7.0),
                                    Pos2::new(ph_x, top_y + 13.0),
                                    Pos2::new(ph_x - 6.0, top_y + 7.0),
                                ];
                                ph_clip.add(egui::Shape::convex_polygon(
                                    diamond,
                                    DANGER,
                                    Stroke::new(1.0, Color32::from_rgb(9, 9, 11)),
                                ));
                                ph_clip.circle_filled(
                                    Pos2::new(ph_x, top_y + 7.0),
                                    1.4,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 200),
                                );
                            }
                        });
                    });

                if !ui.input(|i| i.pointer.primary_down()) {
                    state.drag = DragMode::None;
                    state.undo_snapshot_taken = false;
                }
            });
        });

    let _ = ZoomKeyframe::new;
    action
}

fn time_to_x(t: f64, origin_x: f32, scroll_x_sec: f64, px_per_sec: f32) -> f32 {
    origin_x + ((t - scroll_x_sec) as f32) * px_per_sec
}

fn x_to_time(x: f32, origin_x: f32, scroll_x_sec: f64, px_per_sec: f32) -> f64 {
    (((x - origin_x) / px_per_sec.max(1.0)) as f64 + scroll_x_sec).max(0.0)
}

fn snap_time(t: f64, playhead: f64, enabled: bool) -> f64 {
    if !enabled {
        return t.max(0.0);
    }
    if (t - playhead).abs() < 0.12 {
        return playhead;
    }
    if t < 0.12 {
        return 0.0;
    }
    t.max(0.0)
}

fn truncate_text(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    max_width: f32,
) -> String {
    if max_width <= 6.0 {
        return String::new();
    }
    let full = painter.layout_no_wrap(text.to_string(), font.clone(), TEXT_PRIMARY);
    if full.size().x <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut candidate = out.clone();
        candidate.push(ch);
        candidate.push('…');
        let g = painter.layout_no_wrap(candidate, font.clone(), TEXT_PRIMARY);
        if g.size().x > max_width {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "…".to_string()
    } else {
        out.push('…');
        out
    }
}

fn draw_lane_bg(painter: &egui::Painter, lane: Rect) {
    painter.rect_filled(lane, 5.0, BG_BASE);
    painter.rect_stroke(
        lane,
        5.0,
        Stroke::new(1.0, Color32::from_rgb(24, 24, 29)),
        egui::StrokeKind::Inside,
    );
}

fn draw_track_header(
    painter: &egui::Painter,
    rect: Rect,
    title: &str,
    dot: Color32,
    right_reserve: f32,
) {
    painter.rect_filled(rect, 5.0, BG_ELEVATED);
    painter.rect_stroke(
        rect,
        5.0,
        Stroke::new(1.0, BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );
    painter.circle_filled(Pos2::new(rect.left() + 11.0, rect.center().y), 3.5, dot);

    let text_left = rect.left() + 20.0;
    let text_right = (rect.right() - right_reserve).max(text_left + 8.0);
    let clip_rect = Rect::from_min_max(
        Pos2::new(text_left, rect.top() + 2.0),
        Pos2::new(text_right, rect.bottom() - 2.0),
    );
    let clip_p = painter.with_clip_rect(clip_rect);
    let font = egui::FontId::proportional(11.5);
    let truncated = truncate_text(&clip_p, title, font.clone(), clip_rect.width());
    clip_p.text(
        Pos2::new(text_left, rect.center().y),
        egui::Align2::LEFT_CENTER,
        truncated,
        font,
        TEXT_PRIMARY,
    );
}

fn draw_mini_pill(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    active: bool,
    active_col: Color32,
    active_fill: Color32,
) {
    painter.rect_filled(rect, 4.0, if active { active_fill } else { BG_CARD });
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, if active { active_col } else { BORDER_SUBTLE }),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::monospace(10.0),
        if active { active_col } else { TEXT_MUTED },
    );
}

fn format_ruler_label(t: f64, step: f64) -> String {
    if t >= 60.0 {
        let total_s = t.round() as u64;
        let m = total_s / 60;
        let s = total_s % 60;
        format!("{m:02}:{s:02}")
    } else if step < 1.0 && (t.fract().abs() > 0.01) {
        format!("{t:.1}s")
    } else {
        format!("{t:.0}s")
    }
}

fn draw_ruler(
    painter: &egui::Painter,
    rect: Rect,
    scroll_x: f64,
    px_per_sec: f32,
    _total: f64,
) {
    painter.rect_filled(rect, 5.0, BG_BASE);
    painter.rect_stroke(
        rect,
        5.0,
        Stroke::new(1.0, BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );

    let step = if px_per_sec > 130.0 {
        0.5
    } else if px_per_sec > 65.0 {
        1.0
    } else if px_per_sec > 32.0 {
        2.0
    } else if px_per_sec > 16.0 {
        5.0
    } else {
        10.0
    };
    let subdivisions = 5;
    let minor_step = step / subdivisions as f64;

    let start_tick = (scroll_x / step).floor() as i64;
    let vis_secs = (rect.width() / px_per_sec) as f64;
    let end_tick = ((scroll_x + vis_secs) / step).ceil() as i64 + 1;

    let clip_p = painter.with_clip_rect(rect.shrink(1.0));
    for k in start_tick..=end_tick {
        let t = k as f64 * step;
        if t >= 0.0 {
            let x = time_to_x(t, rect.left(), scroll_x, px_per_sec);
            if x >= rect.left() && x <= rect.right() {
                clip_p.line_segment(
                    [Pos2::new(x, rect.bottom() - 10.0), Pos2::new(x, rect.bottom())],
                    Stroke::new(1.0, BORDER_STRONG),
                );
                clip_p.text(
                    Pos2::new(x + 4.0, rect.top() + 3.0),
                    egui::Align2::LEFT_TOP,
                    format_ruler_label(t, step),
                    egui::FontId::monospace(10.0),
                    TEXT_MUTED,
                );
            }
        }

        // Minor tick marks
        for sub in 1..subdivisions {
            let mt = t + sub as f64 * minor_step;
            if mt < 0.0 {
                continue;
            }
            let mx = time_to_x(mt, rect.left(), scroll_x, px_per_sec);
            if mx >= rect.left() && mx <= rect.right() {
                clip_p.line_segment(
                    [Pos2::new(mx, rect.bottom() - 4.0), Pos2::new(mx, rect.bottom())],
                    Stroke::new(1.0, BORDER_SUBTLE),
                );
            }
        }
    }
}

fn draw_waveform(
    painter: &egui::Painter,
    rect: Rect,
    peaks: &[f32],
    src_in: f64,
    src_out: f64,
    src_dur: f64,
    color: Color32,
) {
    if peaks.is_empty() || src_dur <= 0.01 || rect.width() <= 8.0 {
        return;
    }
    let cy = rect.center().y + 2.0;
    let half_h = (rect.height() * 0.34).max(3.0);
    let n_bars = ((rect.width() / 3.0) as usize).clamp(4, 240);
    let bar_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 195);
    let crest_col = Color32::from_rgba_unmultiplied(250, 250, 252, 165);

    for b in 0..n_bars {
        let frac = b as f64 / n_bars as f64;
        let t_src = src_in + (src_out - src_in) * frac;
        let p_idx = ((t_src / src_dur) * peaks.len() as f64) as usize;
        let amp = peaks.get(p_idx.min(peaks.len() - 1)).copied().unwrap_or(0.1);
        let x = rect.left() + 4.0 + (rect.width() - 8.0) * (frac as f32);
        let h = (amp * half_h).max(1.5);
        painter.line_segment(
            [Pos2::new(x, cy - h), Pos2::new(x, cy + h)],
            Stroke::new(1.5, bar_col),
        );
        if h > 4.0 {
            painter.line_segment(
                [Pos2::new(x, cy - h * 0.42), Pos2::new(x, cy + h * 0.42)],
                Stroke::new(1.2, crest_col),
            );
        }
    }
}

fn handle_zoom_drag(
    ui: &egui::Ui,
    state: &mut TimelineUiState,
    project: &mut MotionlyProject,
    lane: Rect,
    action: &mut TimelineUiAction,
) {
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    if !ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    match state.drag {
        DragMode::MoveZoom { id, grab_dt } => {
            if !state.undo_snapshot_taken {
                *action =
                    TimelineUiAction::PushUndo("Move Zoom Keyframe".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec) - grab_dt;
            if let Some(kf) = project.timeline.zoom_keyframes.iter_mut().find(|k| k.id == id) {
                kf.start_sec = t.max(0.0);
            }
        }
        DragMode::ResizeZoomRight { id } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo(
                    "Resize Zoom Keyframe".into(),
                    project.timeline.clone(),
                );
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
            if let Some(kf) = project.timeline.zoom_keyframes.iter_mut().find(|k| k.id == id) {
                kf.duration_sec = (t - kf.start_sec).max(0.4);
            }
        }
        _ => {}
    }
}

fn handle_text_drag(
    ui: &egui::Ui,
    state: &mut TimelineUiState,
    project: &mut MotionlyProject,
    lane: Rect,
    action: &mut TimelineUiAction,
) {
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    if !ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    match state.drag {
        DragMode::MoveText { id, grab_dt } => {
            if !state.undo_snapshot_taken {
                *action =
                    TimelineUiAction::PushUndo("Move Text Overlay".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec) - grab_dt;
            if let Some(ov) = project.timeline.text_overlays.iter_mut().find(|o| o.id == id) {
                ov.start_sec = t.max(0.0);
            }
        }
        DragMode::ResizeTextRight { id } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo(
                    "Resize Text Overlay".into(),
                    project.timeline.clone(),
                );
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
            if let Some(ov) = project.timeline.text_overlays.iter_mut().find(|o| o.id == id) {
                ov.duration_sec = (t - ov.start_sec).max(0.2);
            }
        }
        _ => {}
    }
}

fn handle_video_drag(
    ui: &egui::Ui,
    state: &mut TimelineUiState,
    project: &mut MotionlyProject,
    lane: Rect,
    playhead: f64,
    action: &mut TimelineUiAction,
) {
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    if !ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    match state.drag {
        DragMode::MoveVideo { id, grab_dt } => {
            if !state.undo_snapshot_taken {
                *action =
                    TimelineUiAction::PushUndo("Move Video Clip".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let raw_t =
                x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec) - grab_dt;
            let snapped = snap_time(raw_t, playhead, state.snap_enabled);
            if let Some(c) = project.timeline.find_video_clip_mut(id) {
                c.timeline_start_sec = snapped;
            }
        }
        DragMode::TrimVideoLeft {
            id,
            orig_start,
            orig_in,
            orig_out,
            speed,
        } => {
            if !state.undo_snapshot_taken {
                *action =
                    TimelineUiAction::PushUndo("Trim Video Clip".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
            let delta = (t - orig_start).max(-orig_in / speed as f64);
            let new_in = (orig_in + delta * speed as f64).clamp(0.0, orig_out - 0.1);
            let actual_dt = (new_in - orig_in) / speed as f64;
            if let Some(c) = project.timeline.find_video_clip_mut(id) {
                c.source_in_sec = new_in;
                c.timeline_start_sec = (orig_start + actual_dt).max(0.0);
            }
        }
        DragMode::TrimVideoRight {
            id,
            orig_start,
            orig_in,
            speed,
            max_dur,
        } => {
            if !state.undo_snapshot_taken {
                *action =
                    TimelineUiAction::PushUndo("Trim Video Clip".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
            let new_dur = (t - orig_start).max(0.1);
            let new_out = (orig_in + new_dur * speed as f64).clamp(orig_in + 0.1, max_dur);
            if let Some(c) = project.timeline.find_video_clip_mut(id) {
                c.source_out_sec = new_out;
            }
        }
        _ => {}
    }
}

fn handle_audio_drag(
    ui: &egui::Ui,
    state: &mut TimelineUiState,
    project: &mut MotionlyProject,
    lane: Rect,
    playhead: f64,
    action: &mut TimelineUiAction,
) {
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    if !ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    match state.drag {
        DragMode::MoveAudio { id, grab_dt } => {
            if !state.undo_snapshot_taken {
                *action =
                    TimelineUiAction::PushUndo("Move Audio Clip".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let raw_t =
                x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec) - grab_dt;
            let snapped = snap_time(raw_t, playhead, state.snap_enabled);
            if let Some(c) = project.timeline.find_audio_clip_mut(id) {
                c.timeline_start_sec = snapped;
            }
            *action = TimelineUiAction::AudioModified;
        }
        DragMode::TrimAudioLeft {
            id,
            orig_start,
            orig_in,
            orig_out,
            speed,
        } => {
            if !state.undo_snapshot_taken {
                *action =
                    TimelineUiAction::PushUndo("Trim Audio Clip".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
            let delta = (t - orig_start).max(-orig_in / speed as f64);
            let new_in = (orig_in + delta * speed as f64).clamp(0.0, orig_out - 0.1);
            let actual_dt = (new_in - orig_in) / speed as f64;
            if let Some(c) = project.timeline.find_audio_clip_mut(id) {
                c.source_in_sec = new_in;
                c.timeline_start_sec = (orig_start + actual_dt).max(0.0);
            }
            *action = TimelineUiAction::AudioModified;
        }
        DragMode::TrimAudioRight {
            id,
            orig_start,
            orig_in,
            speed,
            max_dur,
        } => {
            if !state.undo_snapshot_taken {
                *action =
                    TimelineUiAction::PushUndo("Trim Audio Clip".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
            let new_dur = (t - orig_start).max(0.1);
            let new_out = (orig_in + new_dur * speed as f64).clamp(orig_in + 0.1, max_dur);
            if let Some(c) = project.timeline.find_audio_clip_mut(id) {
                c.source_out_sec = new_out;
            }
            *action = TimelineUiAction::AudioModified;
        }
        _ => {}
    }
}
