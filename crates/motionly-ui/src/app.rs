use crate::dashboard::{DashboardAction, DashboardState, render_dashboard};
use crate::hud::{HudAction, show_floating_hud};
use crate::icons::draw_brand_mark;
use crate::inspector::{InspectorAction, InspectorTab, TimelineSelection, render_inspector};
use crate::modals::{ExportModalAction, ExportModalState, show_export_modal, show_settings_modal};
use crate::preview::{PreviewAction, PreviewEngine, render_preview_panel};
use crate::theme::{
    BG_BASE, BG_CARD, BG_PANEL, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
    accent_color, accent_contrast_fg, apply_studio_theme, install_studio_fonts,
};
use crate::timeline_ui::{TimelineUiAction, TimelineUiState, render_timeline};
use eframe::egui::{self, RichText, Stroke};
use motionly_capture::{
    AudioDeviceInfo, HotkeyEvent, HotkeyListener, RecorderHandle, RecordingResult,
    SourcePreviewer, enumerate_audio_devices, enumerate_capture_sources, start_recording,
};
use motionly_core::{
    AccentTheme, AudioClip, AudioTrack, CaptureSourceInfo, CommandHistory, MotionlyProject,
    RecordingSettings, TextOverlay, Timeline, VideoClip, VideoTrack, ZoomKeyframe,
    generate_auto_zoom_keyframes,
};
use motionly_media::{
    AudioAssetCache, AudioPlaybackEngine, ExportHandle, VideoFrameCache, load_audio_file,
    mix_timeline_audio, probe_video, start_export,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioMode {
    Recorder,
    Editor,
}

pub struct MotionlyApp {
    mode: StudioMode,
    accent: AccentTheme,
    project: MotionlyProject,
    project_path: Option<PathBuf>,
    history: CommandHistory<Timeline>,

    // Capture state
    rec_settings: RecordingSettings,
    sources: Vec<CaptureSourceInfo>,
    sys_audio_devices: Vec<AudioDeviceInfo>,
    mic_audio_devices: Vec<AudioDeviceInfo>,
    dashboard: DashboardState,
    active_recorder: Option<RecorderHandle>,
    source_previewer: Option<SourcePreviewer>,
    hotkeys: HotkeyListener,

    // Editor & Media state
    preview_engine: Option<PreviewEngine>,
    frame_cache: Arc<VideoFrameCache>,
    audio_cache: Arc<AudioAssetCache>,
    audio_playback: AudioPlaybackEngine,
    audio_mix_dirty: bool,
    render_dirty_gen: u64,

    playhead_sec: f64,
    is_playing: bool,
    loop_playback: bool,
    master_volume: f32,
    last_frame_instant: Instant,

    inspector_tab: InspectorTab,
    selection: TimelineSelection,
    timeline_ui: TimelineUiState,

    // Modals & status
    export_modal: ExportModalState,
    export_handle: Option<ExportHandle>,
    settings_open: bool,
    status_toast: Option<(String, Instant)>,
}

impl MotionlyApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut rec_settings = RecordingSettings::default();
        if let Some(dirs) = directories::UserDirs::new() {
            if let Some(vid) = dirs.video_dir() {
                rec_settings.output_dir = vid.join("Motionly").to_string_lossy().into_owned();
            }
        }

        let preview_engine = cc
            .wgpu_render_state
            .as_ref()
            .map(|rs| PreviewEngine::new(rs, 1280, 720));

        let sources = enumerate_capture_sources();
        let sys_audio_devices = enumerate_audio_devices(true);
        let mic_audio_devices = enumerate_audio_devices(false);
        let hotkeys = HotkeyListener::start(rec_settings.hotkeys.clone());

        let accent = AccentTheme::Monochrome;
        install_studio_fonts(&cc.egui_ctx);
        apply_studio_theme(&cc.egui_ctx, accent);

        Self {
            mode: StudioMode::Recorder,
            accent,
            project: MotionlyProject::default(),
            project_path: None,
            history: CommandHistory::new(60),
            rec_settings,
            sources,
            sys_audio_devices,
            mic_audio_devices,
            dashboard: DashboardState::default(),
            active_recorder: None,
            source_previewer: None,
            hotkeys,
            preview_engine,
            frame_cache: Arc::new(VideoFrameCache::new(64)),
            audio_cache: Arc::new(AudioAssetCache::new()),
            audio_playback: AudioPlaybackEngine::new(),
            audio_mix_dirty: false,
            render_dirty_gen: 1,
            playhead_sec: 0.0,
            is_playing: false,
            loop_playback: false,
            master_volume: 1.0,
            last_frame_instant: Instant::now(),
            inspector_tab: InspectorTab::Clip,
            selection: TimelineSelection::None,
            timeline_ui: TimelineUiState::default(),
            export_modal: ExportModalState::default(),
            export_handle: None,
            settings_open: false,
            status_toast: None,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
    }

    fn mark_dirty(&mut self) {
        self.render_dirty_gen = self.render_dirty_gen.wrapping_add(1);
    }

    fn refresh_sources(&mut self) {
        self.sources = enumerate_capture_sources();
        self.sys_audio_devices = enumerate_audio_devices(true);
        self.mic_audio_devices = enumerate_audio_devices(false);
        self.set_toast("Refreshed capture sources & audio devices");
    }

    fn start_capture(&mut self) {
        if self.active_recorder.is_some() {
            return;
        }
        self.source_previewer = None;
        let Some(src) = self
            .sources
            .iter()
            .find(|s| Some(s.id.as_str()) == self.dashboard.selected_source_id.as_deref())
            .cloned()
        else {
            self.set_toast("Please select a display or window first");
            return;
        };

        match start_recording(src.kind, self.rec_settings.clone()) {
            Ok(handle) => {
                self.active_recorder = Some(handle);
                self.is_playing = false;
                self.audio_playback.set_playing(false);
                self.set_toast("Recording started!");
            }
            Err(e) => {
                self.set_toast(format!("Failed to start recording: {e:#}"));
            }
        }
    }

    fn stop_capture_and_load(&mut self) {
        let Some(rec) = self.active_recorder.take() else {
            return;
        };
        match rec.stop() {
            Ok(result) => {
                self.load_recording_into_editor(result);
            }
            Err(e) => {
                self.set_toast(format!("Recording stop error: {e:#}"));
            }
        }
    }

    fn load_recording_into_editor(&mut self, res: RecordingResult) {
        let mut proj = MotionlyProject::default();
        proj.name = format!(
            "Recording {}",
            chrono::Local::now().format("%b %d %H:%M")
        );
        proj.canvas_width = res.width;
        proj.canvas_height = res.height;
        proj.fps = res.fps;
        proj.mouse_track = res.mouse_track;
        proj.auto_zoom.enabled = self.rec_settings.auto_zoom_enabled;
        proj.export_settings.output_path = res
            .session_dir
            .join("motionly_export.mp4")
            .to_string_lossy()
            .into_owned();

        let vclip = VideoClip::new(
            "Screen Recording",
            res.video_path,
            res.width,
            res.height,
            res.duration_sec,
            0.0,
        );
        let v_id = vclip.id;
        proj.timeline.video_tracks[0].clips.push(vclip);

        if let Some(sys_p) = res.system_audio_path {
            if let Ok(loaded) = load_audio_file(&sys_p) {
                let aclip = AudioClip::new(
                    "System Audio",
                    sys_p,
                    loaded.duration_sec,
                    0.0,
                    loaded.peaks,
                );
                proj.timeline.audio_tracks[0].clips.push(aclip);
            }
        }

        if let Some(mic_p) = res.mic_audio_path {
            if let Ok(loaded) = load_audio_file(&mic_p) {
                let target_track = if self.rec_settings.separate_audio_tracks { 1 } else { 0 };
                let aclip = AudioClip::new(
                    "Microphone",
                    mic_p,
                    loaded.duration_sec,
                    0.0,
                    loaded.peaks,
                );
                proj.timeline.audio_tracks[target_track].clips.push(aclip);
            }
        }

        if proj.auto_zoom.enabled {
            proj.timeline.zoom_keyframes = generate_auto_zoom_keyframes(
                &proj.mouse_track,
                &proj.auto_zoom,
                res.duration_sec,
            );
        }

        self.project = proj;
        self.project_path = None;
        self.history.clear();
        self.frame_cache.clear();
        self.playhead_sec = 0.0;
        self.selection = TimelineSelection::VideoClip(v_id);
        self.audio_mix_dirty = true;
        self.mark_dirty();
        self.mode = StudioMode::Editor;
        self.set_toast(format!(
            "Loaded {:.1}s recording ({} auto-zoom keyframes)",
            res.duration_sec,
            self.project.timeline.zoom_keyframes.len()
        ));
    }

    fn import_media_dialog(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .add_filter("Media Files", &["mp4", "mov", "mkv", "avi", "wmv", "mp3", "wav", "m4a"])
            .pick_files()
        else {
            return;
        };

        self.history.push("Import Media", self.project.timeline.clone());
        let insert_at = self.playhead_sec;

        for path in paths {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Media")
                .to_string();

            if matches!(ext.as_str(), "mp3" | "wav" | "m4a" | "aac") {
                match load_audio_file(&path) {
                    Ok(loaded) => {
                        let track_idx = if self.project.timeline.audio_tracks.len() > 2 {
                            2
                        } else {
                            0
                        };
                        let clip = AudioClip::new(name, path, loaded.duration_sec, insert_at, loaded.peaks);
                        self.selection = TimelineSelection::AudioClip(clip.id);
                        self.project.timeline.audio_tracks[track_idx].clips.push(clip);
                        self.audio_mix_dirty = true;
                    }
                    Err(e) => self.set_toast(format!("Audio import failed: {e:#}")),
                }
            } else {
                match probe_video(&path) {
                    Ok(info) => {
                        let clip = VideoClip::new(
                            name.clone(),
                            path.clone(),
                            info.width,
                            info.height,
                            info.duration_sec,
                            insert_at,
                        );
                        self.selection = TimelineSelection::VideoClip(clip.id);
                        self.project.timeline.video_tracks[0].clips.push(clip);
                        if info.has_audio {
                            if let Ok(loaded) = load_audio_file(&path) {
                                let aclip = AudioClip::new(
                                    format!("{name} (Audio)"),
                                    path,
                                    loaded.duration_sec,
                                    insert_at,
                                    loaded.peaks,
                                );
                                self.project.timeline.audio_tracks[0].clips.push(aclip);
                            }
                        }
                        self.audio_mix_dirty = true;
                        self.mark_dirty();
                    }
                    Err(e) => self.set_toast(format!("Video import failed: {e:#}")),
                }
            }
        }
    }

    fn import_srt_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("SRT Subtitles", &["srt"])
            .pick_file()
        else {
            return;
        };
        if let Ok(content) = std::fs::read_to_string(&path) {
            self.history.push("Import SRT", self.project.timeline.clone());
            let count = self.project.timeline.import_srt(&content);
            self.mark_dirty();
            self.set_toast(format!("Imported {count} subtitles"));
        }
    }

    fn save_project(&mut self) {
        let target = if let Some(p) = &self.project_path {
            p.clone()
        } else if let Some(p) = rfd::FileDialog::new()
            .add_filter("Motionly Project", &["motionly", "json"])
            .set_file_name("project.motionly")
            .save_file()
        {
            self.project_path = Some(p.clone());
            p
        } else {
            return;
        };
        match self.project.save_to_file(&target) {
            Ok(()) => self.set_toast("Project saved"),
            Err(e) => self.set_toast(format!("Save failed: {e:#}")),
        }
    }

    fn open_project(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Motionly Project", &["motionly", "json"])
            .pick_file()
        else {
            return;
        };
        match MotionlyProject::load_from_file(&path) {
            Ok(proj) => {
                self.project = proj;
                self.project_path = Some(path);
                self.history.clear();
                self.frame_cache.clear();
                self.playhead_sec = 0.0;
                self.audio_mix_dirty = true;
                self.mark_dirty();
                self.mode = StudioMode::Editor;
                self.set_toast("Project loaded");
            }
            Err(e) => self.set_toast(format!("Open failed: {e:#}")),
        }
    }

    fn perform_split_at_playhead(&mut self) {
        let t = self.playhead_sec;
        match self.selection {
            TimelineSelection::VideoClip(id) => {
                self.history.push("Split Video", self.project.timeline.clone());
                if let Some((l, _)) = self.project.timeline.split_video_clip(id, t) {
                    self.selection = TimelineSelection::VideoClip(l);
                    self.mark_dirty();
                }
            }
            TimelineSelection::AudioClip(id) => {
                self.history.push("Split Audio", self.project.timeline.clone());
                if let Some((l, _)) = self.project.timeline.split_audio_clip(id, t) {
                    self.selection = TimelineSelection::AudioClip(l);
                    self.audio_mix_dirty = true;
                }
            }
            _ => {
                // Split any clip under playhead on Video 1
                if let Some(cid) = self
                    .project
                    .timeline
                    .video_tracks
                    .first()
                    .and_then(|tr| {
                        tr.clips
                            .iter()
                            .find(|c| t > c.timeline_start_sec + 0.05 && t < c.timeline_end() - 0.05)
                            .map(|c| c.id)
                    })
                {
                    self.history.push("Split Video", self.project.timeline.clone());
                    if let Some((l, _)) = self.project.timeline.split_video_clip(cid, t) {
                        self.selection = TimelineSelection::VideoClip(l);
                        self.mark_dirty();
                    }
                }
            }
        }
    }

    fn perform_merge(&mut self) {
        match self.selection {
            TimelineSelection::VideoClip(id) => {
                self.history.push("Merge Video Clips", self.project.timeline.clone());
                if self.project.timeline.merge_video_clip_with_next(id) {
                    self.mark_dirty();
                    self.set_toast("Merged video clips");
                } else {
                    self.set_toast("Select the first of two adjacent clips from the same source");
                }
            }
            TimelineSelection::AudioClip(id) => {
                self.history.push("Merge Audio Clips", self.project.timeline.clone());
                if self.project.timeline.merge_audio_clip_with_next(id) {
                    self.audio_mix_dirty = true;
                    self.set_toast("Merged audio clips");
                }
            }
            _ => {}
        }
    }

    fn perform_delete_selected(&mut self) {
        let id = match self.selection {
            TimelineSelection::VideoClip(id)
            | TimelineSelection::AudioClip(id)
            | TimelineSelection::TextOverlay(id)
            | TimelineSelection::ZoomKeyframe(id) => id,
            TimelineSelection::None => return,
        };
        self.history.push("Delete Item", self.project.timeline.clone());
        if self.project.timeline.delete_item(id) {
            self.selection = TimelineSelection::None;
            self.audio_mix_dirty = true;
            self.mark_dirty();
        }
    }

    fn add_zoom_at(&mut self, t: f64) {
        self.history.push("Add Zoom Keyframe", self.project.timeline.clone());
        let (mx, my) = self.project.mouse_track.sample_at(t);
        let kf = ZoomKeyframe::new(t, self.project.auto_zoom.zoom_duration as f64, self.project.auto_zoom.zoom_level, mx, my);
        let id = kf.id;
        self.project.timeline.zoom_keyframes.push(kf);
        self.selection = TimelineSelection::ZoomKeyframe(id);
        self.inspector_tab = InspectorTab::Zoom;
        self.mark_dirty();
    }

    fn add_text_at(&mut self, t: f64, subtitle: bool) {
        self.history.push("Add Text Overlay", self.project.timeline.clone());
        let ov = TextOverlay::new(
            if subtitle { "Subtitle caption" } else { "Motionly Title" },
            t,
            3.0,
            subtitle,
        );
        let id = ov.id;
        self.project.timeline.text_overlays.push(ov);
        self.selection = TimelineSelection::TextOverlay(id);
        self.inspector_tab = InspectorTab::Text;
        self.mark_dirty();
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Space) && self.mode == StudioMode::Editor {
                self.is_playing = !self.is_playing;
                self.audio_playback.seek_sec(self.playhead_sec);
                self.audio_playback.set_playing(self.is_playing);
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Z) {
                if let Some((lbl, prev)) = self.history.undo(self.project.timeline.clone()) {
                    self.project.timeline = prev;
                    self.audio_mix_dirty = true;
                    self.mark_dirty();
                    self.set_toast(format!("Undid: {lbl}"));
                }
            }
            if (i.modifiers.ctrl && i.key_pressed(egui::Key::Y))
                || (i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::Z))
            {
                if let Some((lbl, next)) = self.history.redo(self.project.timeline.clone()) {
                    self.project.timeline = next;
                    self.audio_mix_dirty = true;
                    self.mark_dirty();
                    self.set_toast(format!("Redid: {lbl}"));
                }
            }
            if self.mode == StudioMode::Editor {
                if i.key_pressed(egui::Key::S) && !i.modifiers.ctrl {
                    self.perform_split_at_playhead();
                }
                if i.key_pressed(egui::Key::V) {
                    self.timeline_ui.tool = crate::timeline_ui::TimelineTool::Select;
                }
                if i.key_pressed(egui::Key::Z) && !i.modifiers.ctrl {
                    self.add_zoom_at(self.playhead_sec);
                }
                if i.key_pressed(egui::Key::T) && !i.modifiers.ctrl {
                    self.add_text_at(self.playhead_sec, false);
                }
                if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
                    self.perform_delete_selected();
                }
                if i.key_pressed(egui::Key::ArrowLeft) {
                    let step = 1.0 / self.project.fps.max(1) as f64;
                    self.playhead_sec = (self.playhead_sec - step).max(0.0);
                    self.audio_playback.seek_sec(self.playhead_sec);
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    let step = 1.0 / self.project.fps.max(1) as f64;
                    self.playhead_sec += step;
                    self.audio_playback.seek_sec(self.playhead_sec);
                }
            }
        });
    }
}

impl eframe::App for MotionlyApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        apply_studio_theme(&ctx, self.accent);

        // Global Hotkey Events
        while let Some(ev) = self.hotkeys.try_recv() {
            match ev {
                HotkeyEvent::StartStop => {
                    if self.active_recorder.is_some() {
                        self.stop_capture_and_load();
                    } else {
                        self.start_capture();
                    }
                }
                HotkeyEvent::PauseResume => {
                    if let Some(rec) = &self.active_recorder {
                        rec.toggle_pause();
                    }
                }
                HotkeyEvent::AddZoomMarker => {
                    if self.mode == StudioMode::Editor {
                        self.add_zoom_at(self.playhead_sec);
                    }
                }
            }
        }

        // Update Audio Mix Buffer when needed
        if self.audio_mix_dirty {
            let dur = self.project.timeline.total_duration().max(0.1);
            let mixed = mix_timeline_audio(&self.project.timeline, &self.audio_cache, 0.0, dur);
            self.audio_playback.set_mix_buffer(mixed);
            self.audio_mix_dirty = false;
        }
        self.audio_playback.set_volume(self.master_volume);

        // Advance Playback Clock
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame_instant).as_secs_f64().min(0.1);
        self.last_frame_instant = now;
        if self.is_playing && self.mode == StudioMode::Editor {
            let total = self.project.timeline.total_duration();
            self.playhead_sec += dt;
            if self.playhead_sec >= total && total > 0.0 {
                if self.loop_playback {
                    self.playhead_sec = 0.0;
                    self.audio_playback.seek_sec(0.0);
                } else {
                    self.playhead_sec = total;
                    self.is_playing = false;
                    self.audio_playback.set_playing(false);
                }
            }
            ctx.request_repaint();
        }

        // Poll active recording OR lightweight pre-recording source preview
        let mut rec_stats = None;
        if let Some(rec) = &self.active_recorder {
            let st = rec.stats();
            if let Some(prev) = rec.latest_preview() {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [prev.width as usize, prev.height as usize],
                    &prev.rgba,
                );
                match &mut self.dashboard.preview_texture {
                    Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                    None => {
                        self.dashboard.preview_texture = Some(ctx.load_texture(
                            "rec_live_preview",
                            img,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
            }
            if self.dashboard.show_floating_hud {
                match show_floating_hud(&ctx, &st, self.accent) {
                    HudAction::PauseResume => {
                        rec.toggle_pause();
                    }
                    HudAction::Stop => {
                        self.stop_capture_and_load();
                        ctx.request_repaint();
                        return;
                    }
                    HudAction::None => {}
                }
            }
            rec_stats = Some(st);
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else if self.mode == StudioMode::Recorder {
            let desired = self
                .sources
                .iter()
                .find(|s| Some(s.id.as_str()) == self.dashboard.selected_source_id.as_deref())
                .cloned();
            if let Some(src) = desired {
                let need_restart = self
                    .source_previewer
                    .as_ref()
                    .map(|p| p.source_id() != src.id)
                    .unwrap_or(true);
                if need_restart {
                    self.source_previewer = None;
                    self.dashboard.preview_texture = None;
                    self.source_previewer = Some(SourcePreviewer::start(src.id, src.kind));
                }
                if let Some(sp) = &self.source_previewer {
                    if let Some(prev) = sp.latest() {
                        let img = egui::ColorImage::from_rgba_unmultiplied(
                            [prev.width as usize, prev.height as usize],
                            &prev.rgba,
                        );
                        match &mut self.dashboard.preview_texture {
                            Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                            None => {
                                self.dashboard.preview_texture = Some(ctx.load_texture(
                                    "rec_live_preview",
                                    img,
                                    egui::TextureOptions::LINEAR,
                                ));
                            }
                        }
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(180));
            }
        } else {
            self.source_previewer = None;
        }

        // Poll background Export Progress
        if let Some(eh) = &self.export_handle {
            let p = eh.progress.lock().clone();
            let done = p.done;
            self.export_modal.active_progress = Some(p);
            if !done {
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            } else {
                self.export_handle = None;
            }
        }

        self.handle_shortcuts(&ctx);

        let acc = accent_color(self.accent);
        let acc_fg = accent_contrast_fg(self.accent);

        // TOP STUDIO BAR
        egui::Panel::top("motionly_header")
            .exact_size(52.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let (mark_r, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                    draw_brand_mark(ui.painter(), mark_r.center(), 11.0, acc);
                    ui.label(RichText::new("Motionly").size(16.5).strong().color(TEXT_PRIMARY));
                    ui.add_space(12.0);

                    // Mode Switcher Pill
                    let rec_sel = self.mode == StudioMode::Recorder;
                    let ed_sel = self.mode == StudioMode::Editor;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Recorder")
                                    .strong()
                                    .color(if rec_sel { acc_fg } else { TEXT_SECONDARY }),
                            )
                            .fill(if rec_sel { acc } else { BG_CARD }),
                        )
                        .clicked()
                    {
                        self.mode = StudioMode::Recorder;
                        self.is_playing = false;
                        self.audio_playback.set_playing(false);
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Video Editor")
                                    .strong()
                                    .color(if ed_sel { acc_fg } else { TEXT_SECONDARY }),
                            )
                            .fill(if ed_sel { acc } else { BG_CARD }),
                        )
                        .clicked()
                    {
                        self.mode = StudioMode::Editor;
                    }

                    if self.mode == StudioMode::Editor {
                        ui.separator();
                        if ui
                            .add_enabled(self.history.can_undo(), egui::Button::new("Undo"))
                            .on_hover_text(self.history.undo_label().unwrap_or("Ctrl+Z"))
                            .clicked()
                        {
                            if let Some((lbl, prev)) = self.history.undo(self.project.timeline.clone()) {
                                self.project.timeline = prev;
                                self.audio_mix_dirty = true;
                                self.mark_dirty();
                                self.set_toast(format!("Undid: {lbl}"));
                            }
                        }
                        if ui
                            .add_enabled(self.history.can_redo(), egui::Button::new("Redo"))
                            .on_hover_text(self.history.redo_label().unwrap_or("Ctrl+Y"))
                            .clicked()
                        {
                            if let Some((lbl, next)) = self.history.redo(self.project.timeline.clone()) {
                                self.project.timeline = next;
                                self.audio_mix_dirty = true;
                                self.mark_dirty();
                                self.set_toast(format!("Redid: {lbl}"));
                            }
                        }

                        ui.separator();
                        if ui.button("Import Media").clicked() {
                            self.import_media_dialog();
                        }
                        if ui.button("Open").clicked() {
                            self.open_project();
                        }
                        if ui.button("Save").clicked() {
                            self.save_project();
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.mode == StudioMode::Editor {
                            let exp_btn = egui::Button::new(
                                RichText::new("Export Video")
                                    .strong()
                                    .color(acc_fg),
                            )
                            .fill(acc);
                            if ui.add(exp_btn).clicked() {
                                self.is_playing = false;
                                self.audio_playback.set_playing(false);
                                self.export_modal.open = true;
                            }
                        }

                        if ui.button("Settings").clicked() {
                            self.settings_open = true;
                        }

                        if let Some((msg, at)) = &self.status_toast {
                            if at.elapsed().as_secs_f32() < 4.5 {
                                ui.label(RichText::new(msg).size(11.5).color(TEXT_MUTED));
                            }
                        }
                    });
                });
            });

        // MAIN CONTENT
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_BASE).inner_margin(8.0))
            .show(ui, |ui| {
                match self.mode {
                    StudioMode::Recorder => {
                        let has_clips = !self.project.timeline.video_tracks[0].clips.is_empty();
                        match render_dashboard(
                            ui,
                            &mut self.dashboard,
                            &self.sources,
                            &self.sys_audio_devices,
                            &self.mic_audio_devices,
                            &mut self.rec_settings,
                            self.active_recorder.is_some(),
                            rec_stats.as_ref(),
                            self.accent,
                            has_clips,
                        ) {
                            DashboardAction::RefreshSources => self.refresh_sources(),
                            DashboardAction::StartRecording => self.start_capture(),
                            DashboardAction::PauseResume => {
                                if let Some(r) = &self.active_recorder {
                                    r.toggle_pause();
                                }
                            }
                            DashboardAction::StopRecording => self.stop_capture_and_load(),
                            DashboardAction::OpenSettings => self.settings_open = true,
                            DashboardAction::GoToEditor => self.mode = StudioMode::Editor,
                            DashboardAction::None => {}
                        }
                    }
                    StudioMode::Editor => {
                        // 1. Bottom Resizable Multi-Track Timeline
                        egui::Panel::bottom("editor_timeline")
                            .resizable(true)
                            .default_size(275.0)
                            .min_size(190.0)
                            .max_size(460.0)
                            .frame(egui::Frame::new().fill(BG_BASE).inner_margin(egui::Margin::symmetric(0, 4)))
                            .show(ui, |ui| {
                                match render_timeline(
                                    ui,
                                    &mut self.timeline_ui,
                                    &mut self.project,
                                    &mut self.playhead_sec,
                                    &mut self.selection,
                                    self.accent,
                                ) {
                                    TimelineUiAction::PushUndo(lbl, snap) => {
                                        self.history.push(lbl, snap);
                                        self.mark_dirty();
                                    }
                                    TimelineUiAction::Seek(t) => {
                                        self.audio_playback.seek_sec(t);
                                        self.mark_dirty();
                                    }
                                    TimelineUiAction::SplitAtPlayhead => self.perform_split_at_playhead(),
                                    TimelineUiAction::MergeSelected => self.perform_merge(),
                                    TimelineUiAction::AddZoomAt(t) => self.add_zoom_at(t),
                                    TimelineUiAction::AddTextAt(t) => self.add_text_at(t, false),
                                    TimelineUiAction::AddVideoTrack => {
                                        self.history.push("Add Video Track", self.project.timeline.clone());
                                        let idx = self.project.timeline.video_tracks.len() + 1;
                                        self.project.timeline.video_tracks.push(VideoTrack::new(format!("Video {idx}")));
                                    }
                                    TimelineUiAction::AddAudioTrack => {
                                        self.history.push("Add Audio Track", self.project.timeline.clone());
                                        let idx = self.project.timeline.audio_tracks.len() + 1;
                                        self.project.timeline.audio_tracks.push(AudioTrack::new(format!("Audio {idx}")));
                                    }
                                    TimelineUiAction::DeleteSelected => self.perform_delete_selected(),
                                    TimelineUiAction::AudioModified => self.audio_mix_dirty = true,
                                    TimelineUiAction::None => {}
                                }
                            });

                        // 2. Right Resizable Inspector
                        let fonts = self
                            .preview_engine
                            .as_ref()
                            .map(|p| p.available_fonts())
                            .unwrap_or_else(|| vec!["Segoe UI".into(), "Arial".into()]);
                        egui::Panel::right("editor_inspector")
                            .resizable(true)
                            .default_size(340.0)
                            .min_size(270.0)
                            .max_size(460.0)
                            .frame(egui::Frame::new().fill(BG_BASE).inner_margin(egui::Margin { left: 6, right: 0, top: 0, bottom: 0 }))
                            .show(ui, |ui| {
                                match render_inspector(
                                    ui,
                                    &mut self.inspector_tab,
                                    &mut self.selection,
                                    &mut self.project,
                                    self.playhead_sec,
                                    &fonts,
                                    self.accent,
                                ) {
                                    InspectorAction::PushUndo(lbl) => {
                                        self.history.push(lbl, self.project.timeline.clone());
                                        self.mark_dirty();
                                    }
                                    InspectorAction::SplitSelected => self.perform_split_at_playhead(),
                                    InspectorAction::MergeSelected => self.perform_merge(),
                                    InspectorAction::DeleteSelected => self.perform_delete_selected(),
                                    InspectorAction::AddTitle => self.add_text_at(self.playhead_sec, false),
                                    InspectorAction::AddSubtitle => self.add_text_at(self.playhead_sec, true),
                                    InspectorAction::ImportSrt => self.import_srt_dialog(),
                                    InspectorAction::AddZoomKeyframe => self.add_zoom_at(self.playhead_sec),
                                    InspectorAction::AudioChanged => {
                                        self.audio_mix_dirty = true;
                                        self.mark_dirty();
                                    }
                                    InspectorAction::None => {
                                        if ui.input(|i| i.pointer.any_down() || !i.events.is_empty()) {
                                            self.mark_dirty();
                                        }
                                    }
                                }
                            });

                        // 3. Center Video Preview Stage
                        egui::CentralPanel::default()
                            .frame(egui::Frame::new().fill(BG_BASE))
                            .show(ui, |ui| {
                                let (preview_tex, eval_opt) = if let (Some(rs), Some(pe)) =
                                    (frame.wgpu_render_state(), self.preview_engine.as_mut())
                                {
                                    let (tid, ev) = pe.render_if_needed(
                                        rs,
                                        &self.project,
                                        &self.frame_cache,
                                        self.playhead_sec,
                                        self.render_dirty_gen,
                                    );
                                    (Some((tid, 1280, 720)), Some(ev))
                                } else {
                                    (None, None)
                                };

                                let sel_zoom = match self.selection {
                                    TimelineSelection::ZoomKeyframe(id) => Some(id),
                                    _ => None,
                                };
                                let sel_text = match self.selection {
                                    TimelineSelection::TextOverlay(id) => Some(id),
                                    _ => None,
                                };

                                match render_preview_panel(
                                    ui,
                                    preview_tex,
                                    eval_opt.as_ref(),
                                    &self.project,
                                    self.playhead_sec,
                                    self.is_playing,
                                    self.loop_playback,
                                    &mut self.master_volume,
                                    sel_zoom,
                                    sel_text,
                                    self.accent,
                                ) {
                                    PreviewAction::TogglePlay => {
                                        self.is_playing = !self.is_playing;
                                        self.audio_playback.seek_sec(self.playhead_sec);
                                        self.audio_playback.set_playing(self.is_playing);
                                    }
                                    PreviewAction::StepFrame(dir) => {
                                        let step = 1.0 / self.project.fps.max(1) as f64;
                                        self.playhead_sec =
                                            (self.playhead_sec + dir as f64 * step).max(0.0);
                                        self.audio_playback.seek_sec(self.playhead_sec);
                                    }
                                    PreviewAction::Seek(t) => {
                                        self.playhead_sec = t.max(0.0);
                                        self.audio_playback.seek_sec(self.playhead_sec);
                                    }
                                    PreviewAction::ToggleLoop => {
                                        self.loop_playback = !self.loop_playback;
                                    }
                                    PreviewAction::SelectTextOverlay(id) => {
                                        self.selection = TimelineSelection::TextOverlay(id);
                                        self.inspector_tab = InspectorTab::Text;
                                    }
                                    PreviewAction::MoveTextOverlay { id, x, y, drag_started } => {
                                        if drag_started {
                                            self.history.push("Move Text", self.project.timeline.clone());
                                        }
                                        if let Some(ov) = self.project.timeline.text_overlays.iter_mut().find(|t| t.id == id) {
                                            ov.x = x;
                                            ov.y = y;
                                            self.mark_dirty();
                                        }
                                    }
                                    PreviewAction::MoveZoomTarget { id, x, y, drag_started } => {
                                        if drag_started {
                                            self.history.push("Move Zoom Target", self.project.timeline.clone());
                                        }
                                        if let Some(kf) = self.project.timeline.zoom_keyframes.iter_mut().find(|k| k.id == id) {
                                            kf.follow_cursor = false;
                                            kf.target_x = x;
                                            kf.target_y = y;
                                            self.mark_dirty();
                                        }
                                    }
                                    PreviewAction::None => {}
                                }
                            });
                    }
                }
            });

        // MODALS
        match show_export_modal(
            &ctx,
            &mut self.export_modal,
            &mut self.project.export_settings,
            self.accent,
        ) {
            ExportModalAction::BrowseOutput => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("MP4 Video", &["mp4"])
                    .set_file_name("motionly_export.mp4")
                    .save_file()
                {
                    self.project.export_settings.output_path = p.to_string_lossy().into_owned();
                }
            }
            ExportModalAction::StartExport => {
                let handle = start_export(
                    self.project.clone(),
                    self.project.export_settings.clone(),
                    self.audio_cache.clone(),
                );
                self.export_handle = Some(handle);
            }
            ExportModalAction::CancelExport => {
                if let Some(eh) = &self.export_handle {
                    eh.cancel_flag.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            ExportModalAction::OpenOutputFolder(out) => {
                if let Some(dir) = out.parent() {
                    let _ = std::process::Command::new("explorer").arg(dir).spawn();
                }
            }
            ExportModalAction::None => {}
        }

        let prev_hotkeys = self.rec_settings.hotkeys.clone();
        show_settings_modal(
            &ctx,
            &mut self.settings_open,
            &mut self.rec_settings,
            &mut self.accent,
        );
        if self.rec_settings.hotkeys != prev_hotkeys {
            self.hotkeys.update_config(self.rec_settings.hotkeys.clone());
        }
    }
}
