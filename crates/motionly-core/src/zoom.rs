use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MouseSample {
    pub time_sec: f64,
    pub x: f32,
    pub y: f32,
    pub left_down: bool,
    pub right_down: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MouseClickEvent {
    pub time_sec: f64,
    pub x: f32,
    pub y: f32,
    pub button: MouseButton,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MouseTrack {
    pub samples: Vec<MouseSample>,
    pub clicks: Vec<MouseClickEvent>,
}

impl MouseTrack {
    pub fn sample_at(&self, time_sec: f64) -> (f32, f32) {
        if self.samples.is_empty() {
            return (0.5, 0.5);
        }
        if time_sec <= self.samples[0].time_sec {
            let s = self.samples[0];
            return (s.x, s.y);
        }
        let last = self.samples[self.samples.len() - 1];
        if time_sec >= last.time_sec {
            return (last.x, last.y);
        }

        let idx = self
            .samples
            .partition_point(|s| s.time_sec <= time_sec)
            .saturating_sub(1);
        let a = self.samples[idx];
        let b = self.samples[(idx + 1).min(self.samples.len() - 1)];
        let dt = (b.time_sec - a.time_sec).max(1e-6);
        let t = ((time_sec - a.time_sec) / dt).clamp(0.0, 1.0) as f32;
        (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
    }

    /// Smoothed cursor coordinate around `time_sec` using Gaussian-like temporal window
    pub fn smoothed_sample_at(&self, time_sec: f64, smoothing: f32, tracking_speed: f32) -> (f32, f32) {
        if self.samples.is_empty() {
            return (0.5, 0.5);
        }
        let window_sec = (0.04 + (smoothing.clamp(0.0, 0.99) as f64) * 0.45)
            / (tracking_speed.clamp(0.5, 20.0) as f64 / 5.0);
        if window_sec < 0.015 {
            return self.sample_at(time_sec);
        }

        let t_min = time_sec - window_sec;
        let t_max = time_sec + window_sec * 0.5;
        let start = self.samples.partition_point(|s| s.time_sec < t_min);
        let end = self.samples.partition_point(|s| s.time_sec <= t_max);

        if start >= end {
            return self.sample_at(time_sec);
        }

        let mut sum_w = 0.0f64;
        let mut sum_x = 0.0f64;
        let mut sum_y = 0.0f64;
        let sigma = (window_sec * 0.45).max(0.01);
        for s in &self.samples[start..end] {
            let d = s.time_sec - time_sec;
            let w = (-0.5 * (d / sigma).powi(2)).exp();
            sum_w += w;
            sum_x += w * (s.x as f64);
            sum_y += w * (s.y as f64);
        }
        if sum_w <= 1e-9 {
            self.sample_at(time_sec)
        } else {
            ((sum_x / sum_w) as f32, (sum_y / sum_w) as f32)
        }
    }

    pub fn active_ripples(&self, time_sec: f64, ripple_duration: f64) -> Vec<(f32, f32, f32)> {
        self.clicks
            .iter()
            .filter(|c| time_sec >= c.time_sec && time_sec <= c.time_sec + ripple_duration)
            .map(|c| {
                let age = ((time_sec - c.time_sec) / ripple_duration).clamp(0.0, 1.0) as f32;
                (c.x, c.y, age)
            })
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoZoomConfig {
    pub enabled: bool,
    pub zoom_level: f32,
    pub tracking_speed: f32,
    pub smoothing: f32,
    pub zoom_duration: f32,
    pub transition_in_sec: f32,
    pub transition_out_sec: f32,
    pub show_click_ripples: bool,
}

impl Default for AutoZoomConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            zoom_level: 1.75,
            tracking_speed: 5.5,
            smoothing: 0.78,
            zoom_duration: 2.6,
            transition_in_sec: 0.45,
            transition_out_sec: 0.55,
            show_click_ripples: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EasingType {
    Linear,
    EaseInOut,
    SmoothStep,
    Spring,
}

impl EasingType {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            EasingType::Linear => t,
            EasingType::SmoothStep => t * t * (3.0 - 2.0 * t),
            EasingType::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            EasingType::Spring => {
                // Critically damped feel with slight cinematic overshoot
                let c4 = (2.0 * std::f32::consts::PI) / 4.2;
                if t == 0.0 || t == 1.0 {
                    t
                } else {
                    1.0 - (-7.5 * t).exp() * (t * c4).cos()
                }
            }
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EasingType::Linear => "Linear",
            EasingType::EaseInOut => "Ease In-Out",
            EasingType::SmoothStep => "Smooth Step",
            EasingType::Spring => "Cinematic Spring",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZoomKeyframe {
    pub id: Uuid,
    pub start_sec: f64,
    pub duration_sec: f64,
    pub transition_in_sec: f64,
    pub transition_out_sec: f64,
    pub zoom: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub follow_cursor: bool,
    pub easing: EasingType,
    pub is_auto: bool,
}

impl ZoomKeyframe {
    pub fn new(start_sec: f64, duration_sec: f64, zoom: f32, target_x: f32, target_y: f32) -> Self {
        Self {
            id: Uuid::new_v4(),
            start_sec,
            duration_sec: duration_sec.max(0.4),
            transition_in_sec: 0.45,
            transition_out_sec: 0.55,
            zoom: zoom.clamp(1.0, 4.0),
            target_x: target_x.clamp(0.0, 1.0),
            target_y: target_y.clamp(0.0, 1.0),
            follow_cursor: true,
            easing: EasingType::EaseInOut,
            is_auto: false,
        }
    }

    pub fn end_sec(&self) -> f64 {
        self.start_sec + self.duration_sec
    }
}

/// Generates smart auto-zoom keyframes from recorded mouse clicks and cursor dwell segments.
pub fn generate_auto_zoom_keyframes(
    mouse: &MouseTrack,
    config: &AutoZoomConfig,
    total_duration: f64,
) -> Vec<ZoomKeyframe> {
    if !config.enabled || total_duration < 0.5 {
        return Vec::new();
    }

    let mut anchors: Vec<(f64, f32, f32)> = Vec::new();
    for c in &mouse.clicks {
        if c.time_sec >= 0.1 && c.time_sec <= total_duration {
            anchors.push((c.time_sec, c.x, c.y));
        }
    }

    // If few clicks exist, detect cursor dwell / activity pauses from mouse samples
    if anchors.is_empty() && mouse.samples.len() >= 10 {
        let mut last_anchor_t = -10.0;
        for w in mouse.samples.windows(12) {
            let first = w[0];
            let last = w[w.len() - 1];
            let dx = last.x - first.x;
            let dy = last.y - first.y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < 0.04 && first.time_sec - last_anchor_t > (config.zoom_duration as f64 + 1.0) {
                anchors.push((first.time_sec, last.x, last.y));
                last_anchor_t = first.time_sec;
            }
        }
    }

    if anchors.is_empty() {
        return Vec::new();
    }

    // Merge nearby anchors into continuous zoom windows so camera never jerks rapidly
    let hold = config.zoom_duration.max(0.8) as f64;
    let lead_in = 0.25f64;
    let merge_gap = 0.9f64;

    let mut merged: Vec<(f64, f64, f32, f32)> = Vec::new();
    for (t, x, y) in anchors {
        let win_start = (t - lead_in).max(0.0);
        let win_end = (t + hold).min(total_duration);
        if let Some(last) = merged.last_mut() {
            if win_start <= last.1 + merge_gap {
                last.1 = last.1.max(win_end);
                // Keep average or latest focus point
                last.2 = (last.2 + x) * 0.5;
                last.3 = (last.3 + y) * 0.5;
                continue;
            }
        }
        merged.push((win_start, win_end, x, y));
    }

    merged
        .into_iter()
        .filter_map(|(s, e, x, y)| {
            let dur = e - s;
            if dur < 0.6 {
                return None;
            }
            let tin = (config.transition_in_sec as f64).min(dur * 0.35);
            let tout = (config.transition_out_sec as f64).min(dur * 0.35);
            Some(ZoomKeyframe {
                id: Uuid::new_v4(),
                start_sec: s,
                duration_sec: dur,
                transition_in_sec: tin,
                transition_out_sec: tout,
                zoom: config.zoom_level.clamp(1.05, 4.0),
                target_x: x.clamp(0.0, 1.0),
                target_y: y.clamp(0.0, 1.0),
                follow_cursor: true,
                easing: EasingType::EaseInOut,
                is_auto: true,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CameraState {
    pub center_x: f32,
    pub center_y: f32,
    pub zoom: f32,
    pub velocity_x: f32,
    pub velocity_y: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            center_x: 0.5,
            center_y: 0.5,
            zoom: 1.0,
            velocity_x: 0.0,
            velocity_y: 0.0,
        }
    }
}

fn evaluate_camera_raw(
    time_sec: f64,
    keyframes: &[ZoomKeyframe],
    mouse: &MouseTrack,
    auto_config: &AutoZoomConfig,
) -> (f32, f32, f32) {
    let mut best_weight = 0.0f32;
    let mut best_zoom = 1.0f32;
    let mut best_x = 0.5f32;
    let mut best_y = 0.5f32;

    for kf in keyframes {
        if kf.is_auto && !auto_config.enabled {
            continue;
        }
        let end = kf.end_sec();
        if time_sec < kf.start_sec || time_sec > end {
            continue;
        }

        let tin = kf.transition_in_sec.max(0.01);
        let tout = kf.transition_out_sec.max(0.01);
        let elapsed = time_sec - kf.start_sec;
        let remaining = end - time_sec;

        let w_in = if elapsed < tin {
            kf.easing.apply((elapsed / tin) as f32)
        } else {
            1.0
        };
        let w_out = if remaining < tout {
            kf.easing.apply((remaining / tout) as f32)
        } else {
            1.0
        };
        let w = w_in.min(w_out).clamp(0.0, 1.0);

        let (tx, ty) = if kf.follow_cursor && !mouse.samples.is_empty() {
            mouse.smoothed_sample_at(time_sec, auto_config.smoothing, auto_config.tracking_speed)
        } else {
            (kf.target_x, kf.target_y)
        };

        if w > best_weight {
            best_weight = w;
            best_zoom = 1.0 + (kf.zoom - 1.0) * w;
            best_x = 0.5 + (tx - 0.5) * w;
            best_y = 0.5 + (ty - 0.5) * w;
        }
    }

    // Clamp center so zoomed viewport stays strictly inside [0..1]
    let zoom = best_zoom.max(1.0);
    let half_span = 0.5 / zoom;
    let cx = best_x.clamp(half_span, 1.0 - half_span);
    let cy = best_y.clamp(half_span, 1.0 - half_span);

    (cx, cy, zoom)
}

pub fn evaluate_camera(
    time_sec: f64,
    keyframes: &[ZoomKeyframe],
    mouse: &MouseTrack,
    auto_config: &AutoZoomConfig,
) -> CameraState {
    let (cx, cy, zoom) = evaluate_camera_raw(time_sec, keyframes, mouse, auto_config);
    let dt = 1.0 / 60.0;
    let (px, py, _) = evaluate_camera_raw((time_sec - dt).max(0.0), keyframes, mouse, auto_config);
    CameraState {
        center_x: cx,
        center_y: cy,
        zoom,
        velocity_x: (cx - px) / dt as f32,
        velocity_y: (cy - py) / dt as f32,
    }
}
