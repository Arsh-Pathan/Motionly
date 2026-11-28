use crate::inspector::TimelineSelection;
use crate::theme::{
    BG_BASE, BG_CARD, BG_ELEVATED, BG_PANEL, BORDER_STRONG, BORDER_SUBTLE, DANGER, SUCCESS,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, accent_color, accent_soft, format_timecode,
};
use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use motionly_core::{AccentTheme, MotionlyProject, Timeline, ZoomKeyframe};
use uuid::Uuid;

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

    egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(10.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            // Toolbar
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let sel_btn = egui::Button::new("Select (V)")
                    .fill(if state.tool == TimelineTool::Select { acc } else { BG_CARD });
                if ui.add(sel_btn).clicked() {
                    state.tool = TimelineTool::Select;
                }
                let raz_btn = egui::Button::new("Razor (S)")
                    .fill(if state.tool == TimelineTool::Razor { acc } else { BG_CARD });
                if ui.add(raz_btn).clicked() {
                    state.tool = TimelineTool::Razor;
                }

                ui.separator();
                if ui.button("Split").on_hover_text("Split selected clip at playhead (S)").clicked() {
                    action = TimelineUiAction::SplitAtPlayhead;
                }
                if ui.button("Merge").on_hover_text("Merge selected clip with next").clicked() {
                    action = TimelineUiAction::MergeSelected;
                }
                if ui.button("+ Zoom (Z)").clicked() {
                    action = TimelineUiAction::AddZoomAt(*playhead_sec);
                }
                if ui.button("+ Text (T)").clicked() {
                    action = TimelineUiAction::AddTextAt(*playhead_sec);
                }
                if ui.button("+ V-Track").clicked() {
                    action = TimelineUiAction::AddVideoTrack;
                }
                if ui.button("+ A-Track").clicked() {
                    action = TimelineUiAction::AddAudioTrack;
                }
                if ui
                    .add(egui::Button::new(RichText::new("Delete").color(DANGER)))
                    .clicked()
                {
                    action = TimelineUiAction::DeleteSelected;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Slider::new(&mut state.px_per_sec, 12.0..=260.0).show_value(false));
                    ui.label(RichText::new("Zoom").size(11.5).color(TEXT_SECONDARY));
                    ui.toggle_value(&mut state.snap_enabled, "Snap");
                });
            });

            ui.add_space(4.0);

            let header_w = 138.0;
            let ruler_h = 26.0;
            let zoom_row_h = 30.0;
            let text_row_h = 28.0;
            let video_row_h = 46.0;
            let audio_row_h = 46.0;

            let avail = ui.available_size();
            let canvas_w = (avail.x - header_w - 8.0).max(240.0);
            let total_dur = project.timeline.total_duration().max(15.0);

            egui::ScrollArea::vertical()
                .max_height((avail.y - 8.0).max(160.0))
                .show(ui, |ui| {
                    // Ruler Row
                    let mut ruler_rect = Rect::NOTHING;
                    ui.horizontal(|ui| {
                        let (lh, _) = ui.allocate_exact_size(Vec2::new(header_w, ruler_h), Sense::hover());
                        ui.painter().rect_filled(lh, 4.0, BG_ELEVATED);
                        ui.painter().text(
                            lh.center(),
                            egui::Align2::CENTER_CENTER,
                            format_timecode(*playhead_sec),
                            egui::FontId::monospace(12.0),
                            acc,
                        );

                        let (r, resp) = ui.allocate_exact_size(Vec2::new(canvas_w, ruler_h), Sense::click_and_drag());
                        ruler_rect = r;
                        draw_ruler(ui.painter(), r, state.scroll_x_sec, state.px_per_sec, total_dur);

                        // Horizontal scroll with wheel over timeline
                        let scroll_delta = ui.input(|i| i.smooth_scroll_delta);
                        if resp.hovered() && scroll_delta.x.abs() > 0.1 {
                            state.scroll_x_sec = (state.scroll_x_sec - scroll_delta.x as f64 / state.px_per_sec as f64).max(0.0);
                        }

                        if resp.clicked() || resp.drag_started() || resp.dragged() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                let t = x_to_time(pos.x, r.left(), state.scroll_x_sec, state.px_per_sec);
                                *playhead_sec = t;
                                action = TimelineUiAction::Seek(t);
                                state.drag = DragMode::ScrubPlayhead;
                            }
                        }
                    });

                    // Track rows top positions to draw full-height playhead line at end
                    let top_y = ruler_rect.top();

                    // 1. Smart Zoom Track
                    ui.horizontal(|ui| {
                        let (lh, _) = ui.allocate_exact_size(Vec2::new(header_w, zoom_row_h), Sense::hover());
                        draw_track_header(ui.painter(), lh, "Zoom & Camera", Color32::from_rgb(6, 182, 212));

                        let (lane, lane_resp) = ui.allocate_exact_size(Vec2::new(canvas_w, zoom_row_h), Sense::click());
                        ui.painter().rect_filled(lane, 4.0, BG_BASE);

                        if lane_resp.double_clicked() {
                            if let Some(pos) = lane_resp.interact_pointer_pos() {
                                let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
                                action = TimelineUiAction::AddZoomAt(t);
                            }
                        }

                        let kfs = project.timeline.zoom_keyframes.clone();
                        for kf in kfs {
                            let x0 = time_to_x(kf.start_sec, lane.left(), state.scroll_x_sec, state.px_per_sec);
                            let x1 = time_to_x(kf.end_sec(), lane.left(), state.scroll_x_sec, state.px_per_sec);
                            if x1 < lane.left() || x0 > lane.right() {
                                continue;
                            }
                            let rect = Rect::from_min_max(
                                Pos2::new(x0.max(lane.left()), lane.top() + 3.0),
                                Pos2::new(x1.min(lane.right()).max(x0 + 16.0), lane.bottom() - 3.0),
                            );
                            let is_sel = *selection == TimelineSelection::ZoomKeyframe(kf.id);
                            let fill = if kf.is_auto {
                                Color32::from_rgba_unmultiplied(6, 182, 212, 75)
                            } else {
                                accent_soft(accent, 90)
                            };
                            let stroke_col = if is_sel { Color32::WHITE } else { Color32::from_rgb(6, 182, 212) };
                            ui.painter().rect_filled(rect, 5.0, fill);
                            ui.painter().rect_stroke(rect, 5.0, Stroke::new(if is_sel { 1.8 } else { 1.0 }, stroke_col), egui::StrokeKind::Inside);
                            ui.painter().text(
                                rect.left_center() + Vec2::new(6.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                format!("{:.1}x{}", kf.zoom, if kf.is_auto { " Auto" } else { "" }),
                                egui::FontId::proportional(11.0),
                                TEXT_PRIMARY,
                            );

                            let resp = ui.interact(rect, ui.make_persistent_id(("kf", kf.id)), Sense::click_and_drag());
                            if resp.clicked() {
                                *selection = TimelineSelection::ZoomKeyframe(kf.id);
                            }
                            if resp.drag_started() {
                                *selection = TimelineSelection::ZoomKeyframe(kf.id);
                                if let Some(p) = resp.interact_pointer_pos() {
                                    if (p.x - rect.right()).abs() < 8.0 {
                                        state.drag = DragMode::ResizeZoomRight { id: kf.id };
                                    } else {
                                        let grab_t = x_to_time(p.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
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
                        let (lh, _) = ui.allocate_exact_size(Vec2::new(header_w, text_row_h), Sense::hover());
                        draw_track_header(ui.painter(), lh, "Text & Subtitles", Color32::from_rgb(245, 158, 11));

                        let (lane, lane_resp) = ui.allocate_exact_size(Vec2::new(canvas_w, text_row_h), Sense::click());
                        ui.painter().rect_filled(lane, 4.0, BG_BASE);

                        if lane_resp.double_clicked() {
                            if let Some(pos) = lane_resp.interact_pointer_pos() {
                                let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
                                action = TimelineUiAction::AddTextAt(t);
                            }
                        }

                        let overlays = project.timeline.text_overlays.clone();
                        for ov in overlays {
                            let x0 = time_to_x(ov.start_sec, lane.left(), state.scroll_x_sec, state.px_per_sec);
                            let x1 = time_to_x(ov.end_sec(), lane.left(), state.scroll_x_sec, state.px_per_sec);
                            if x1 < lane.left() || x0 > lane.right() {
                                continue;
                            }
                            let rect = Rect::from_min_max(
                                Pos2::new(x0.max(lane.left()), lane.top() + 3.0),
                                Pos2::new(x1.min(lane.right()).max(x0 + 16.0), lane.bottom() - 3.0),
                            );
                            let is_sel = *selection == TimelineSelection::TextOverlay(ov.id);
                            let col = Color32::from_rgb(245, 158, 11);
                            ui.painter().rect_filled(rect, 5.0, Color32::from_rgba_unmultiplied(245, 158, 11, 65));
                            ui.painter().rect_stroke(rect, 5.0, Stroke::new(if is_sel { 1.8 } else { 1.0 }, if is_sel { Color32::WHITE } else { col }), egui::StrokeKind::Inside);
                            let preview_txt = ov.text.lines().next().unwrap_or("Text");
                            ui.painter().text(
                                rect.left_center() + Vec2::new(6.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                preview_txt,
                                egui::FontId::proportional(11.0),
                                TEXT_PRIMARY,
                            );

                            let resp = ui.interact(rect, ui.make_persistent_id(("txt", ov.id)), Sense::click_and_drag());
                            if resp.clicked() {
                                *selection = TimelineSelection::TextOverlay(ov.id);
                            }
                            if resp.drag_started() {
                                *selection = TimelineSelection::TextOverlay(ov.id);
                                if let Some(p) = resp.interact_pointer_pos() {
                                    if (p.x - rect.right()).abs() < 8.0 {
                                        state.drag = DragMode::ResizeTextRight { id: ov.id };
                                    } else {
                                        let grab_t = x_to_time(p.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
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
                            let (lh, _) = ui.allocate_exact_size(Vec2::new(header_w, video_row_h), Sense::hover());
                            draw_track_header(ui.painter(), lh, &track_name, acc);
                            // Eye / Lock toggle buttons overlaid in header right
                            let vis_rect = Rect::from_min_size(Pos2::new(lh.right() - 44.0, lh.center().y - 9.0), Vec2::new(18.0, 18.0));
                            let lock_rect = Rect::from_min_size(Pos2::new(lh.right() - 22.0, lh.center().y - 9.0), Vec2::new(18.0, 18.0));
                            if ui.interact(vis_rect, ui.make_persistent_id(("vvis", t_idx)), Sense::click()).clicked() {
                                project.timeline.video_tracks[t_idx].visible = !visible;
                            }
                            if ui.interact(lock_rect, ui.make_persistent_id(("vlock", t_idx)), Sense::click()).clicked() {
                                project.timeline.video_tracks[t_idx].locked = !locked;
                            }
                            ui.painter().text(vis_rect.center(), egui::Align2::CENTER_CENTER, if visible { "V" } else { "-" }, egui::FontId::proportional(10.5), if visible { acc } else { TEXT_MUTED });
                            ui.painter().text(lock_rect.center(), egui::Align2::CENTER_CENTER, if locked { "L" } else { "U" }, egui::FontId::proportional(10.5), if locked { DANGER } else { TEXT_MUTED });

                            let (lane, _) = ui.allocate_exact_size(Vec2::new(canvas_w, video_row_h), Sense::hover());
                            ui.painter().rect_filled(lane, 4.0, BG_BASE);

                            let clips = project.timeline.video_tracks[t_idx].clips.clone();
                            for clip in clips {
                                let x0 = time_to_x(clip.timeline_start_sec, lane.left(), state.scroll_x_sec, state.px_per_sec);
                                let x1 = time_to_x(clip.timeline_end(), lane.left(), state.scroll_x_sec, state.px_per_sec);
                                if x1 < lane.left() || x0 > lane.right() {
                                    continue;
                                }
                                let rect = Rect::from_min_max(
                                    Pos2::new(x0.max(lane.left()), lane.top() + 3.0),
                                    Pos2::new(x1.min(lane.right()).max(x0 + 14.0), lane.bottom() - 3.0),
                                );
                                let is_sel = *selection == TimelineSelection::VideoClip(clip.id);
                                ui.painter().rect_filled(rect, 6.0, accent_soft(accent, 70));
                                ui.painter().rect_stroke(rect, 6.0, Stroke::new(if is_sel { 2.0 } else { 1.0 }, if is_sel { Color32::WHITE } else { acc }), egui::StrokeKind::Inside);

                                // Trim edge indicators
                                ui.painter().rect_filled(Rect::from_min_size(rect.min, Vec2::new(4.0, rect.height())), 2.0, acc);
                                ui.painter().rect_filled(Rect::from_min_size(Pos2::new(rect.right() - 4.0, rect.top()), Vec2::new(4.0, rect.height())), 2.0, acc);

                                let mut tag = clip.name.clone();
                                if (clip.speed - 1.0).abs() > 0.02 {
                                    tag.push_str(&format!(" ({:.2}x)", clip.speed));
                                }
                                if clip.effects.chroma_key.enabled {
                                    tag.push_str(" [CK]");
                                }
                                ui.painter().text(
                                    rect.left_center() + Vec2::new(9.0, 0.0),
                                    egui::Align2::LEFT_CENTER,
                                    tag,
                                    egui::FontId::proportional(11.5),
                                    TEXT_PRIMARY,
                                );

                                let resp = ui.interact(rect, ui.make_persistent_id(("vclip", clip.id)), Sense::click_and_drag());
                                if resp.clicked() {
                                    if state.tool == TimelineTool::Razor && !locked {
                                        if let Some(p) = resp.interact_pointer_pos() {
                                            let cut_t = x_to_time(p.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
                                            let snap = project.timeline.clone();
                                            if project.timeline.split_video_clip(clip.id, cut_t).is_some() {
                                                action = TimelineUiAction::PushUndo("Split Video Clip".into(), snap);
                                            }
                                        }
                                    } else {
                                        *selection = TimelineSelection::VideoClip(clip.id);
                                    }
                                }
                                if resp.drag_started() && !locked && state.tool == TimelineTool::Select {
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
                                            let grab_t = x_to_time(p.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
                                            state.drag = DragMode::MoveVideo {
                                                id: clip.id,
                                                grab_dt: grab_t - clip.timeline_start_sec,
                                            };
                                        }
                                        state.undo_snapshot_taken = false;
                                    }
                                }
                            }

                            handle_video_drag(ui, state, project, lane, *playhead_sec, &mut action);
                        });
                    }

                    // 4. Audio Tracks with Real Waveforms!
                    let a_count = project.timeline.audio_tracks.len();
                    for t_idx in 0..a_count {
                        let (track_name, muted, solo, locked) = {
                            let t = &project.timeline.audio_tracks[t_idx];
                            (t.name.clone(), t.muted, t.solo, t.locked)
                        };
                        ui.horizontal(|ui| {
                            let (lh, _) = ui.allocate_exact_size(Vec2::new(header_w, audio_row_h), Sense::hover());
                            draw_track_header(ui.painter(), lh, &track_name, SUCCESS);

                            let m_rect = Rect::from_min_size(Pos2::new(lh.right() - 44.0, lh.center().y - 9.0), Vec2::new(18.0, 18.0));
                            let s_rect = Rect::from_min_size(Pos2::new(lh.right() - 22.0, lh.center().y - 9.0), Vec2::new(18.0, 18.0));
                            if ui.interact(m_rect, ui.make_persistent_id(("amute", t_idx)), Sense::click()).clicked() {
                                project.timeline.audio_tracks[t_idx].muted = !muted;
                                action = TimelineUiAction::AudioModified;
                            }
                            if ui.interact(s_rect, ui.make_persistent_id(("asolo", t_idx)), Sense::click()).clicked() {
                                project.timeline.audio_tracks[t_idx].solo = !solo;
                                action = TimelineUiAction::AudioModified;
                            }
                            ui.painter().text(m_rect.center(), egui::Align2::CENTER_CENTER, "M", egui::FontId::proportional(10.5), if muted { DANGER } else { TEXT_MUTED });
                            ui.painter().text(s_rect.center(), egui::Align2::CENTER_CENTER, "S", egui::FontId::proportional(10.5), if solo { Color32::from_rgb(245, 158, 11) } else { TEXT_MUTED });

                            let (lane, _) = ui.allocate_exact_size(Vec2::new(canvas_w, audio_row_h), Sense::hover());
                            ui.painter().rect_filled(lane, 4.0, BG_BASE);

                            let clips = project.timeline.audio_tracks[t_idx].clips.clone();
                            for clip in clips {
                                let x0 = time_to_x(clip.timeline_start_sec, lane.left(), state.scroll_x_sec, state.px_per_sec);
                                let x1 = time_to_x(clip.timeline_end(), lane.left(), state.scroll_x_sec, state.px_per_sec);
                                if x1 < lane.left() || x0 > lane.right() {
                                    continue;
                                }
                                let rect = Rect::from_min_max(
                                    Pos2::new(x0.max(lane.left()), lane.top() + 3.0),
                                    Pos2::new(x1.min(lane.right()).max(x0 + 14.0), lane.bottom() - 3.0),
                                );
                                let is_sel = *selection == TimelineSelection::AudioClip(clip.id);
                                ui.painter().rect_filled(rect, 6.0, Color32::from_rgba_unmultiplied(16, 185, 129, 48));
                                ui.painter().rect_stroke(rect, 6.0, Stroke::new(if is_sel { 2.0 } else { 1.0 }, if is_sel { Color32::WHITE } else { SUCCESS }), egui::StrokeKind::Inside);

                                // Draw real audio waveform peaks!
                                draw_waveform(ui.painter(), rect, &clip.waveform_peaks, clip.source_in_sec, clip.source_out_sec, clip.source_duration_sec, SUCCESS);

                                ui.painter().text(
                                    rect.left_top() + Vec2::new(6.0, 3.0),
                                    egui::Align2::LEFT_TOP,
                                    &clip.name,
                                    egui::FontId::proportional(10.5),
                                    TEXT_PRIMARY,
                                );

                                let resp = ui.interact(rect, ui.make_persistent_id(("aclip", clip.id)), Sense::click_and_drag());
                                if resp.clicked() {
                                    if state.tool == TimelineTool::Razor && !locked {
                                        if let Some(p) = resp.interact_pointer_pos() {
                                            let cut_t = x_to_time(p.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
                                            let snap = project.timeline.clone();
                                            if project.timeline.split_audio_clip(clip.id, cut_t).is_some() {
                                                action = TimelineUiAction::PushUndo("Split Audio Clip".into(), snap);
                                            }
                                        }
                                    } else {
                                        *selection = TimelineSelection::AudioClip(clip.id);
                                    }
                                }
                                if resp.drag_started() && !locked && state.tool == TimelineTool::Select {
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
                                            let grab_t = x_to_time(p.x, lane.left(), state.scroll_x_sec, state.px_per_sec);
                                            state.drag = DragMode::MoveAudio {
                                                id: clip.id,
                                                grab_dt: grab_t - clip.timeline_start_sec,
                                            };
                                        }
                                        state.undo_snapshot_taken = false;
                                    }
                                }
                            }

                            handle_audio_drag(ui, state, project, lane, *playhead_sec, &mut action);
                        });
                    }

                    // Draw global Playhead Needle across all tracks
                    let ph_x = time_to_x(*playhead_sec, ruler_rect.left(), state.scroll_x_sec, state.px_per_sec);
                    if ph_x >= ruler_rect.left() && ph_x <= ruler_rect.right() {
                        let bottom_y = ui.min_rect().bottom();
                        ui.painter().line_segment(
                            [Pos2::new(ph_x, top_y), Pos2::new(ph_x, bottom_y)],
                            Stroke::new(2.0, DANGER),
                        );
                        let tri = vec![
                            Pos2::new(ph_x - 6.0, top_y),
                            Pos2::new(ph_x + 6.0, top_y),
                            Pos2::new(ph_x, top_y + 10.0),
                        ];
                        ui.painter().add(egui::Shape::convex_polygon(tri, DANGER, Stroke::NONE));
                    }
                });

            if !ui.input(|i| i.pointer.primary_down()) {
                state.drag = DragMode::None;
                state.undo_snapshot_taken = false;
            }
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

fn draw_track_header(painter: &egui::Painter, rect: Rect, title: &str, dot: Color32) {
    painter.rect_filled(rect, 5.0, BG_ELEVATED);
    painter.rect_stroke(rect, 5.0, Stroke::new(1.0, BORDER_SUBTLE), egui::StrokeKind::Inside);
    painter.circle_filled(Pos2::new(rect.left() + 11.0, rect.center().y), 3.5, dot);
    painter.text(
        Pos2::new(rect.left() + 20.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(11.5),
        TEXT_PRIMARY,
    );
}

fn draw_ruler(painter: &egui::Painter, rect: Rect, scroll_x: f64, px_per_sec: f32, _total: f64) {
    painter.rect_filled(rect, 4.0, BG_BASE);
    let step = if px_per_sec > 120.0 {
        0.5
    } else if px_per_sec > 50.0 {
        1.0
    } else if px_per_sec > 20.0 {
        5.0
    } else {
        10.0
    };
    let start_tick = (scroll_x / step).floor() as i64;
    let vis_secs = (rect.width() / px_per_sec) as f64;
    let end_tick = ((scroll_x + vis_secs) / step).ceil() as i64 + 1;
    for k in start_tick..=end_tick {
        let t = k as f64 * step;
        if t < 0.0 {
            continue;
        }
        let x = time_to_x(t, rect.left(), scroll_x, px_per_sec);
        if x < rect.left() || x > rect.right() {
            continue;
        }
        painter.line_segment(
            [Pos2::new(x, rect.bottom() - 8.0), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0, BORDER_STRONG),
        );
        painter.text(
            Pos2::new(x + 3.0, rect.top() + 3.0),
            egui::Align2::LEFT_TOP,
            format!("{t:.0}s"),
            egui::FontId::proportional(10.0),
            TEXT_MUTED,
        );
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
    if peaks.is_empty() || src_dur <= 0.01 {
        return;
    }
    let cy = rect.center().y;
    let half_h = (rect.height() * 0.38).max(3.0);
    let n_bars = ((rect.width() / 3.0) as usize).clamp(4, 240);
    for b in 0..n_bars {
        let frac = b as f64 / n_bars as f64;
        let t_src = src_in + (src_out - src_in) * frac;
        let p_idx = ((t_src / src_dur) * peaks.len() as f64) as usize;
        let amp = peaks.get(p_idx.min(peaks.len() - 1)).copied().unwrap_or(0.1);
        let x = rect.left() + 4.0 + (rect.width() - 8.0) * (frac as f32);
        let h = (amp * half_h).max(1.5);
        painter.line_segment(
            [Pos2::new(x, cy - h), Pos2::new(x, cy + h)],
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 165)),
        );
    }
}

fn handle_zoom_drag(
    ui: &egui::Ui,
    state: &mut TimelineUiState,
    project: &mut MotionlyProject,
    lane: Rect,
    action: &mut TimelineUiAction,
) {
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else { return };
    if !ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    match state.drag {
        DragMode::MoveZoom { id, grab_dt } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Move Zoom Keyframe".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec) - grab_dt;
            if let Some(kf) = project.timeline.zoom_keyframes.iter_mut().find(|k| k.id == id) {
                kf.start_sec = t.max(0.0);
            }
        }
        DragMode::ResizeZoomRight { id } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Resize Zoom Keyframe".into(), project.timeline.clone());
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
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else { return };
    if !ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    match state.drag {
        DragMode::MoveText { id, grab_dt } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Move Text Overlay".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec) - grab_dt;
            if let Some(ov) = project.timeline.text_overlays.iter_mut().find(|o| o.id == id) {
                ov.start_sec = t.max(0.0);
            }
        }
        DragMode::ResizeTextRight { id } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Resize Text Overlay".into(), project.timeline.clone());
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
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else { return };
    if !ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    match state.drag {
        DragMode::MoveVideo { id, grab_dt } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Move Video Clip".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let raw_t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec) - grab_dt;
            let snapped = snap_time(raw_t, playhead, state.snap_enabled);
            if let Some(c) = project.timeline.find_video_clip_mut(id) {
                c.timeline_start_sec = snapped;
            }
        }
        DragMode::TrimVideoLeft { id, orig_start, orig_in, orig_out, speed } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Trim Video Clip".into(), project.timeline.clone());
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
        DragMode::TrimVideoRight { id, orig_start, orig_in, speed, max_dur } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Trim Video Clip".into(), project.timeline.clone());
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
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else { return };
    if !ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    match state.drag {
        DragMode::MoveAudio { id, grab_dt } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Move Audio Clip".into(), project.timeline.clone());
                state.undo_snapshot_taken = true;
            }
            let raw_t = x_to_time(pos.x, lane.left(), state.scroll_x_sec, state.px_per_sec) - grab_dt;
            let snapped = snap_time(raw_t, playhead, state.snap_enabled);
            if let Some(c) = project.timeline.find_audio_clip_mut(id) {
                c.timeline_start_sec = snapped;
            }
            *action = TimelineUiAction::AudioModified;
        }
        DragMode::TrimAudioLeft { id, orig_start, orig_in, orig_out, speed } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Trim Audio Clip".into(), project.timeline.clone());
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
        DragMode::TrimAudioRight { id, orig_start, orig_in, speed, max_dur } => {
            if !state.undo_snapshot_taken {
                *action = TimelineUiAction::PushUndo("Trim Audio Clip".into(), project.timeline.clone());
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
