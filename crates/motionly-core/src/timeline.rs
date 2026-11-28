use crate::zoom::ZoomKeyframe;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CropRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Default for CropRect {
    fn default() -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform2D {
    pub scale: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub rotation_deg: f32,
    pub opacity: f32,
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            scale: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            rotation_deg: 0.0,
            opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionKind {
    None,
    Fade,
    CrossDissolve,
    SlideLeft,
    SlideRight,
    WipeLeft,
    ZoomIn,
}

impl TransitionKind {
    pub fn label(self) -> &'static str {
        match self {
            TransitionKind::None => "None",
            TransitionKind::Fade => "Fade",
            TransitionKind::CrossDissolve => "Cross Dissolve",
            TransitionKind::SlideLeft => "Slide Left",
            TransitionKind::SlideRight => "Slide Right",
            TransitionKind::WipeLeft => "Wipe Left",
            TransitionKind::ZoomIn => "Zoom In",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TransitionSpec {
    pub kind: TransitionKind,
    pub duration_sec: f64,
}

impl Default for TransitionSpec {
    fn default() -> Self {
        Self {
            kind: TransitionKind::None,
            duration_sec: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChromaKeyConfig {
    pub enabled: bool,
    pub key_color: [f32; 3],
    pub similarity: f32,
    pub smoothness: f32,
    pub spill_reduction: f32,
}

impl Default for ChromaKeyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            key_color: [0.05, 0.85, 0.18],
            similarity: 0.35,
            smoothness: 0.12,
            spill_reduction: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClipEffects {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub blur_radius: f32,
    pub vignette: f32,
    pub motion_blur: f32,
    pub chroma_key: ChromaKeyConfig,
}

impl Default for ClipEffects {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            blur_radius: 0.0,
            vignette: 0.0,
            motion_blur: 0.0,
            chroma_key: ChromaKeyConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoClip {
    pub id: Uuid,
    pub name: String,
    pub source_path: PathBuf,
    pub source_width: u32,
    pub source_height: u32,
    pub source_duration_sec: f64,
    pub source_in_sec: f64,
    pub source_out_sec: f64,
    pub timeline_start_sec: f64,
    pub speed: f32,
    pub crop: CropRect,
    pub transform: Transform2D,
    pub transition_in: TransitionSpec,
    pub transition_out: TransitionSpec,
    pub effects: ClipEffects,
}

impl VideoClip {
    pub fn new(
        name: impl Into<String>,
        source_path: PathBuf,
        width: u32,
        height: u32,
        duration_sec: f64,
        timeline_start_sec: f64,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            source_path,
            source_width: width,
            source_height: height,
            source_duration_sec: duration_sec.max(0.05),
            source_in_sec: 0.0,
            source_out_sec: duration_sec.max(0.05),
            timeline_start_sec: timeline_start_sec.max(0.0),
            speed: 1.0,
            crop: CropRect::default(),
            transform: Transform2D::default(),
            transition_in: TransitionSpec::default(),
            transition_out: TransitionSpec::default(),
            effects: ClipEffects::default(),
        }
    }

    pub fn timeline_duration(&self) -> f64 {
        ((self.source_out_sec - self.source_in_sec).max(0.05)) / (self.speed.max(0.1) as f64)
    }

    pub fn timeline_end(&self) -> f64 {
        self.timeline_start_sec + self.timeline_duration()
    }

    pub fn source_time_at(&self, timeline_t: f64) -> Option<f64> {
        let dur = self.timeline_duration();
        if timeline_t < self.timeline_start_sec || timeline_t > self.timeline_start_sec + dur {
            return None;
        }
        let local = (timeline_t - self.timeline_start_sec) * (self.speed.max(0.1) as f64);
        Some((self.source_in_sec + local).clamp(self.source_in_sec, self.source_out_sec))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoTrack {
    pub id: Uuid,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub clips: Vec<VideoClip>,
}

impl VideoTrack {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            visible: true,
            locked: false,
            clips: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioClip {
    pub id: Uuid,
    pub name: String,
    pub source_path: PathBuf,
    pub source_duration_sec: f64,
    pub source_in_sec: f64,
    pub source_out_sec: f64,
    pub timeline_start_sec: f64,
    pub speed: f32,
    pub volume: f32,
    pub fade_in_sec: f64,
    pub fade_out_sec: f64,
    pub muted: bool,
    pub waveform_peaks: Vec<f32>,
}

impl AudioClip {
    pub fn new(
        name: impl Into<String>,
        source_path: PathBuf,
        duration_sec: f64,
        timeline_start_sec: f64,
        waveform_peaks: Vec<f32>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            source_path,
            source_duration_sec: duration_sec.max(0.05),
            source_in_sec: 0.0,
            source_out_sec: duration_sec.max(0.05),
            timeline_start_sec: timeline_start_sec.max(0.0),
            speed: 1.0,
            volume: 1.0,
            fade_in_sec: 0.0,
            fade_out_sec: 0.0,
            muted: false,
            waveform_peaks,
        }
    }

    pub fn timeline_duration(&self) -> f64 {
        ((self.source_out_sec - self.source_in_sec).max(0.05)) / (self.speed.max(0.1) as f64)
    }

    pub fn timeline_end(&self) -> f64 {
        self.timeline_start_sec + self.timeline_duration()
    }

    pub fn gain_at(&self, timeline_t: f64) -> f32 {
        if self.muted {
            return 0.0;
        }
        let dur = self.timeline_duration();
        let elapsed = timeline_t - self.timeline_start_sec;
        let remaining = (self.timeline_start_sec + dur) - timeline_t;
        if elapsed < 0.0 || remaining < 0.0 {
            return 0.0;
        }
        let mut gain = self.volume.clamp(0.0, 2.0);
        if self.fade_in_sec > 0.001 && elapsed < self.fade_in_sec {
            gain *= (elapsed / self.fade_in_sec).clamp(0.0, 1.0) as f32;
        }
        if self.fade_out_sec > 0.001 && remaining < self.fade_out_sec {
            gain *= (remaining / self.fade_out_sec).clamp(0.0, 1.0) as f32;
        }
        gain
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioTrack {
    pub id: Uuid,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub solo: bool,
    pub locked: bool,
    pub clips: Vec<AudioClip>,
}

impl AudioTrack {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            volume: 1.0,
            muted: false,
            solo: false,
            locked: false,
            clips: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextTheme {
    Clean,
    Glass,
    Cinematic,
    Neon,
    Boxed,
    Karaoke,
}

impl TextTheme {
    pub fn label(self) -> &'static str {
        match self {
            TextTheme::Clean => "Clean",
            TextTheme::Glass => "Frosted Glass",
            TextTheme::Cinematic => "Cinematic",
            TextTheme::Neon => "Neon Glow",
            TextTheme::Boxed => "Bold Boxed",
            TextTheme::Karaoke => "Karaoke Caption",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAnimation {
    None,
    FadeInOut,
    PopScale,
    SlideUp,
    Typewriter,
    Bounce,
}

impl TextAnimation {
    pub fn label(self) -> &'static str {
        match self {
            TextAnimation::None => "None",
            TextAnimation::FadeInOut => "Fade In / Out",
            TextAnimation::PopScale => "Pop Scale",
            TextAnimation::SlideUp => "Slide Up",
            TextAnimation::Typewriter => "Typewriter",
            TextAnimation::Bounce => "Bounce",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextOverlay {
    pub id: Uuid,
    pub text: String,
    pub start_sec: f64,
    pub duration_sec: f64,
    pub x: f32,
    pub y: f32,
    pub font_family: String,
    pub font_size: f32,
    pub color: [u8; 4],
    pub bg_color: [u8; 4],
    pub border_radius: f32,
    pub theme: TextTheme,
    pub animation: TextAnimation,
    pub is_subtitle: bool,
    pub bold: bool,
}

impl TextOverlay {
    pub fn new(text: impl Into<String>, start_sec: f64, duration_sec: f64, is_subtitle: bool) -> Self {
        Self {
            id: Uuid::new_v4(),
            text: text.into(),
            start_sec: start_sec.max(0.0),
            duration_sec: duration_sec.max(0.2),
            x: 0.5,
            y: if is_subtitle { 0.86 } else { 0.5 },
            font_family: "Segoe UI".to_string(),
            font_size: if is_subtitle { 44.0 } else { 64.0 },
            color: [255, 255, 255, 255],
            bg_color: if is_subtitle {
                [10, 12, 20, 195]
            } else {
                [124, 92, 252, 180]
            },
            border_radius: 12.0,
            theme: if is_subtitle {
                TextTheme::Boxed
            } else {
                TextTheme::Glass
            },
            animation: if is_subtitle {
                TextAnimation::PopScale
            } else {
                TextAnimation::FadeInOut
            },
            is_subtitle,
            bold: true,
        }
    }

    pub fn end_sec(&self) -> f64 {
        self.start_sec + self.duration_sec
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Timeline {
    pub video_tracks: Vec<VideoTrack>,
    pub audio_tracks: Vec<AudioTrack>,
    pub text_overlays: Vec<TextOverlay>,
    pub zoom_keyframes: Vec<ZoomKeyframe>,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            video_tracks: vec![VideoTrack::new("Video 1"), VideoTrack::new("Overlay 2")],
            audio_tracks: vec![
                AudioTrack::new("System Audio"),
                AudioTrack::new("Microphone"),
                AudioTrack::new("Background Music"),
            ],
            text_overlays: Vec::new(),
            zoom_keyframes: Vec::new(),
        }
    }
}

impl Timeline {
    pub fn total_duration(&self) -> f64 {
        let mut max_t = 0.0f64;
        for vt in &self.video_tracks {
            for c in &vt.clips {
                max_t = max_t.max(c.timeline_end());
            }
        }
        for at in &self.audio_tracks {
            for c in &at.clips {
                max_t = max_t.max(c.timeline_end());
            }
        }
        for txt in &self.text_overlays {
            max_t = max_t.max(txt.end_sec());
        }
        max_t
    }

    pub fn split_video_clip(&mut self, clip_id: Uuid, at_time_sec: f64) -> Option<(Uuid, Uuid)> {
        for track in &mut self.video_tracks {
            if let Some(pos) = track.clips.iter().position(|c| c.id == clip_id) {
                let orig = track.clips[pos].clone();
                let dur = orig.timeline_duration();
                let rel = at_time_sec - orig.timeline_start_sec;
                if rel <= 0.05 || rel >= dur - 0.05 {
                    return None;
                }
                let split_src = orig.source_in_sec + rel * (orig.speed.max(0.1) as f64);

                let mut left = orig.clone();
                left.source_out_sec = split_src;
                left.transition_out = TransitionSpec::default();

                let mut right = orig;
                right.id = Uuid::new_v4();
                right.source_in_sec = split_src;
                right.timeline_start_sec = at_time_sec;
                right.transition_in = TransitionSpec::default();

                let lid = left.id;
                let rid = right.id;
                track.clips[pos] = left;
                track.clips.insert(pos + 1, right);
                return Some((lid, rid));
            }
        }
        None
    }

    pub fn split_audio_clip(&mut self, clip_id: Uuid, at_time_sec: f64) -> Option<(Uuid, Uuid)> {
        for track in &mut self.audio_tracks {
            if let Some(pos) = track.clips.iter().position(|c| c.id == clip_id) {
                let orig = track.clips[pos].clone();
                let dur = orig.timeline_duration();
                let rel = at_time_sec - orig.timeline_start_sec;
                if rel <= 0.05 || rel >= dur - 0.05 {
                    return None;
                }
                let split_src = orig.source_in_sec + rel * (orig.speed.max(0.1) as f64);

                let mut left = orig.clone();
                left.source_out_sec = split_src;
                left.fade_out_sec = 0.0;

                let mut right = orig;
                right.id = Uuid::new_v4();
                right.source_in_sec = split_src;
                right.timeline_start_sec = at_time_sec;
                right.fade_in_sec = 0.0;

                let lid = left.id;
                let rid = right.id;
                track.clips[pos] = left;
                track.clips.insert(pos + 1, right);
                return Some((lid, rid));
            }
        }
        None
    }

    pub fn merge_video_clip_with_next(&mut self, clip_id: Uuid) -> bool {
        for track in &mut self.video_tracks {
            track.clips.sort_by(|a, b| a.timeline_start_sec.total_cmp(&b.timeline_start_sec));
            if let Some(pos) = track.clips.iter().position(|c| c.id == clip_id) {
                if pos + 1 >= track.clips.len() {
                    return false;
                }
                let a = track.clips[pos].clone();
                let b = track.clips[pos + 1].clone();
                // Allow merging if they share the same source and are sequential, or snap b flush to a
                if a.source_path == b.source_path && (a.source_out_sec - b.source_in_sec).abs() < 0.25 {
                    track.clips[pos].source_out_sec = b.source_out_sec.max(a.source_out_sec);
                    track.clips[pos].transition_out = b.transition_out;
                    track.clips.remove(pos + 1);
                    return true;
                }
            }
        }
        false
    }

    pub fn merge_audio_clip_with_next(&mut self, clip_id: Uuid) -> bool {
        for track in &mut self.audio_tracks {
            track.clips.sort_by(|a, b| a.timeline_start_sec.total_cmp(&b.timeline_start_sec));
            if let Some(pos) = track.clips.iter().position(|c| c.id == clip_id) {
                if pos + 1 >= track.clips.len() {
                    return false;
                }
                let a = track.clips[pos].clone();
                let b = track.clips[pos + 1].clone();
                if a.source_path == b.source_path && (a.source_out_sec - b.source_in_sec).abs() < 0.25 {
                    track.clips[pos].source_out_sec = b.source_out_sec.max(a.source_out_sec);
                    track.clips[pos].fade_out_sec = b.fade_out_sec;
                    track.clips.remove(pos + 1);
                    return true;
                }
            }
        }
        false
    }

    pub fn delete_item(&mut self, id: Uuid) -> bool {
        for vt in &mut self.video_tracks {
            let before = vt.clips.len();
            vt.clips.retain(|c| c.id != id);
            if vt.clips.len() != before {
                return true;
            }
        }
        for at in &mut self.audio_tracks {
            let before = at.clips.len();
            at.clips.retain(|c| c.id != id);
            if at.clips.len() != before {
                return true;
            }
        }
        let t_before = self.text_overlays.len();
        self.text_overlays.retain(|t| t.id != id);
        if self.text_overlays.len() != t_before {
            return true;
        }
        let z_before = self.zoom_keyframes.len();
        self.zoom_keyframes.retain(|z| z.id != id);
        self.zoom_keyframes.len() != z_before
    }

    pub fn find_video_clip_mut(&mut self, id: Uuid) -> Option<&mut VideoClip> {
        for vt in &mut self.video_tracks {
            if let Some(c) = vt.clips.iter_mut().find(|c| c.id == id) {
                return Some(c);
            }
        }
        None
    }

    pub fn find_audio_clip_mut(&mut self, id: Uuid) -> Option<&mut AudioClip> {
        for at in &mut self.audio_tracks {
            if let Some(c) = at.clips.iter_mut().find(|c| c.id == id) {
                return Some(c);
            }
        }
        None
    }

    pub fn import_srt(&mut self, srt: &str) -> usize {
        let mut count = 0;
        for block in srt.replace("\r\n", "\n").split("\n\n") {
            let lines: Vec<&str> = block.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            if lines.len() < 2 {
                continue;
            }
            let ts_idx = if lines[0].contains("-->") { 0 } else { 1 };
            if ts_idx >= lines.len() || !lines[ts_idx].contains("-->") {
                continue;
            }
            let mut parts = lines[ts_idx].split("-->");
            if let (Some(a), Some(b)) = (parts.next(), parts.next()) {
                if let (Some(s), Some(e)) = (parse_srt_time(a.trim()), parse_srt_time(b.trim())) {
                    let text = lines[ts_idx + 1..].join("\n");
                    if !text.is_empty() && e > s {
                        self.text_overlays
                            .push(TextOverlay::new(text, s, e - s, true));
                        count += 1;
                    }
                }
            }
        }
        count
    }
}

fn parse_srt_time(s: &str) -> Option<f64> {
    let s = s.replace(',', ".");
    let mut parts = s.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}
