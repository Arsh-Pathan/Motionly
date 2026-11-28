use crate::timeline::Timeline;
use crate::zoom::{AutoZoomConfig, MouseTrack};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResolutionPreset {
    Native,
    P1080,
    P1440,
    P4K,
    Custom(u32, u32),
}

impl ResolutionPreset {
    pub fn dimensions(&self, native_w: u32, native_h: u32) -> (u32, u32) {
        match *self {
            ResolutionPreset::Native => {
                // Ensure even dimensions for H.264/NV12 hardware encoders
                ((native_w.max(2)) & !1, (native_h.max(2)) & !1)
            }
            ResolutionPreset::P1080 => (1920, 1080),
            ResolutionPreset::P1440 => (2560, 1440),
            ResolutionPreset::P4K => (3840, 2160),
            ResolutionPreset::Custom(w, h) => ((w.max(2)) & !1, (h.max(2)) & !1),
        }
    }

    pub fn label(&self) -> String {
        match *self {
            ResolutionPreset::Native => "Native".to_string(),
            ResolutionPreset::P1080 => "1080p (1920×1080)".to_string(),
            ResolutionPreset::P1440 => "1440p (2560×1440)".to_string(),
            ResolutionPreset::P4K => "4K (3840×2160)".to_string(),
            ResolutionPreset::Custom(w, h) => format!("Custom ({w}×{h})"),
        }
    }

    pub fn recommended_bitrate_mbps(&self) -> u32 {
        match *self {
            ResolutionPreset::P1080 => 18,
            ResolutionPreset::P1440 => 32,
            ResolutionPreset::P4K => 55,
            ResolutionPreset::Native => 24,
            ResolutionPreset::Custom(w, _) => {
                if w >= 3800 {
                    55
                } else if w >= 2500 {
                    32
                } else {
                    18
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FpsPreset {
    Fps30,
    Fps60,
    Fps120,
}

impl FpsPreset {
    pub fn as_u32(self) -> u32 {
        match self {
            FpsPreset::Fps30 => 30,
            FpsPreset::Fps60 => 60,
            FpsPreset::Fps120 => 120,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FpsPreset::Fps30 => "30 FPS",
            FpsPreset::Fps60 => "60 FPS",
            FpsPreset::Fps120 => "120 FPS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EncoderPreference {
    Auto,
    HardwarePreferred,
    Software,
}

impl EncoderPreference {
    pub fn label(self) -> &'static str {
        match self {
            EncoderPreference::Auto => "Auto (GPU Preferred)",
            EncoderPreference::HardwarePreferred => "Hardware (NVENC/AMF/QSV)",
            EncoderPreference::Software => "Software (CPU)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureSourceKind {
    Monitor {
        id: String,
        hmonitor: isize,
        left: i32,
        top: i32,
        width: u32,
        height: u32,
        is_primary: bool,
    },
    Window {
        hwnd: isize,
        title: String,
        process_name: String,
        width: u32,
        height: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureSourceInfo {
    pub id: String,
    pub display_name: String,
    pub detail: String,
    pub kind: CaptureSourceKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyCombo {
    pub vk_code: u16,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl KeyCombo {
    pub fn new(vk_code: u16, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self {
            vk_code,
            ctrl,
            shift,
            alt,
        }
    }

    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        parts.push(vk_name(self.vk_code));
        parts.join("+")
    }
}

pub fn vk_name(vk: u16) -> String {
    match vk {
        0x70..=0x7B => format!("F{}", vk - 0x70 + 1),
        0x30..=0x39 => format!("{}", (vk as u8) as char),
        0x41..=0x5A => format!("{}", (vk as u8) as char),
        0x20 => "Space".to_string(),
        0x1B => "Esc".to_string(),
        0x0D => "Enter".to_string(),
        _ => format!("VK_{vk:02X}"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyConfig {
    pub start_stop: KeyCombo,
    pub pause_resume: KeyCombo,
    pub add_zoom_marker: KeyCombo,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            // F9, F10, F8
            start_stop: KeyCombo::new(0x78, false, false, false),
            pause_resume: KeyCombo::new(0x79, false, false, false),
            add_zoom_marker: KeyCombo::new(0x77, false, false, false),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordingSettings {
    pub resolution: ResolutionPreset,
    pub fps: FpsPreset,
    pub bitrate_mbps: u32,
    pub encoder: EncoderPreference,
    pub capture_cursor: bool,
    pub record_system_audio: bool,
    pub system_audio_device_id: Option<String>,
    pub record_mic_audio: bool,
    pub mic_audio_device_id: Option<String>,
    pub separate_audio_tracks: bool,
    pub auto_zoom_enabled: bool,
    pub output_dir: String,
    pub hotkeys: HotkeyConfig,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        Self {
            resolution: ResolutionPreset::P1080,
            fps: FpsPreset::Fps60,
            bitrate_mbps: 22,
            encoder: EncoderPreference::Auto,
            capture_cursor: true,
            record_system_audio: true,
            system_audio_device_id: None,
            record_mic_audio: true,
            mic_audio_device_id: None,
            separate_audio_tracks: true,
            auto_zoom_enabled: true,
            output_dir: "MotionlyRecordings".to_string(),
            hotkeys: HotkeyConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportSettings {
    pub output_path: String,
    pub resolution: ResolutionPreset,
    pub fps: FpsPreset,
    pub bitrate_mbps: u32,
    pub hardware_encode: bool,
    pub audio_bitrate_kbps: u32,
    pub include_click_ripples: bool,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            output_path: "motionly_export.mp4".to_string(),
            resolution: ResolutionPreset::P1080,
            fps: FpsPreset::Fps60,
            bitrate_mbps: 24,
            hardware_encode: true,
            audio_bitrate_kbps: 192,
            include_click_ripples: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccentTheme {
    Monochrome,
    Violet,
    Cyan,
    Emerald,
    Rose,
    Amber,
    Custom([u8; 3]),
}

impl AccentTheme {
    pub fn rgb(self) -> [u8; 3] {
        match self {
            AccentTheme::Monochrome => [250, 250, 250],
            AccentTheme::Violet => [124, 92, 252],
            AccentTheme::Cyan => [6, 182, 212],
            AccentTheme::Emerald => [16, 185, 129],
            AccentTheme::Rose => [244, 63, 94],
            AccentTheme::Amber => [245, 158, 11],
            AccentTheme::Custom(rgb) => rgb,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            AccentTheme::Monochrome => "Studio B&W",
            AccentTheme::Violet => "Electric Violet",
            AccentTheme::Cyan => "Cyan Pulse",
            AccentTheme::Emerald => "Emerald",
            AccentTheme::Rose => "Rose",
            AccentTheme::Amber => "Amber",
            AccentTheme::Custom(_) => "Custom",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionlyProject {
    pub version: u32,
    pub id: Uuid,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub fps: u32,
    pub background_color: [u8; 4],
    pub timeline: Timeline,
    pub mouse_track: MouseTrack,
    pub auto_zoom: AutoZoomConfig,
    pub export_settings: ExportSettings,
}

impl Default for MotionlyProject {
    fn default() -> Self {
        let now = Utc::now();
        Self {
            version: 1,
            id: Uuid::new_v4(),
            name: "Untitled Motionly Project".to_string(),
            created_at: now,
            updated_at: now,
            canvas_width: 1920,
            canvas_height: 1080,
            fps: 60,
            background_color: [10, 12, 18, 255],
            timeline: Timeline::default(),
            mouse_track: MouseTrack::default(),
            auto_zoom: AutoZoomConfig::default(),
            export_settings: ExportSettings::default(),
        }
    }
}

impl MotionlyProject {
    pub fn save_to_file(&mut self, path: &Path) -> anyhow::Result<()> {
        self.updated_at = Utc::now();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let project: Self = serde_json::from_str(&content)?;
        Ok(project)
    }
}
