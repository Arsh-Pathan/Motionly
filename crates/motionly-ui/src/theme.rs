use egui::{Color32, CornerRadius, Margin, Shadow, Stroke, Style, Visuals};
use motionly_core::AccentTheme;

pub const BG_BASE: Color32 = Color32::from_rgb(10, 12, 18);
pub const BG_PANEL: Color32 = Color32::from_rgb(16, 19, 28);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(23, 27, 40);
pub const BG_CARD: Color32 = Color32::from_rgb(28, 33, 48);
pub const BG_HOVER: Color32 = Color32::from_rgb(36, 42, 60);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(38, 44, 62);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(56, 65, 92);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(240, 243, 250);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(156, 165, 190);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(105, 114, 140);

pub const DANGER: Color32 = Color32::from_rgb(244, 63, 94);
pub const SUCCESS: Color32 = Color32::from_rgb(16, 185, 129);

pub fn accent_color(theme: AccentTheme) -> Color32 {
    let [r, g, b] = theme.rgb();
    Color32::from_rgb(r, g, b)
}

pub fn accent_soft(theme: AccentTheme, alpha: u8) -> Color32 {
    let [r, g, b] = theme.rgb();
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

pub fn apply_studio_theme(ctx: &egui::Context, accent: AccentTheme) {
    let acc = accent_color(accent);
    let mut style = Style::default();
    let mut visuals = Visuals::dark();

    visuals.dark_mode = true;
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_ELEVATED;
    visuals.extreme_bg_color = BG_BASE;
    visuals.faint_bg_color = BG_CARD;
    visuals.code_bg_color = BG_CARD;

    visuals.selection.bg_fill = accent_soft(accent, 90);
    visuals.selection.stroke = Stroke::new(1.2, acc);
    visuals.hyperlink_color = acc;

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(7);

    visuals.widgets.inactive.bg_fill = BG_CARD;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, acc);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);

    visuals.widgets.active.bg_fill = accent_soft(accent, 180);
    visuals.widgets.active.weak_bg_fill = accent_soft(accent, 160);
    visuals.widgets.active.bg_stroke = Stroke::new(1.4, acc);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);

    visuals.widgets.open.bg_fill = BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, acc);
    visuals.widgets.open.corner_radius = CornerRadius::same(7);

    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.window_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(150),
    };
    visuals.popup_shadow = visuals.window_shadow;
    visuals.menu_corner_radius = CornerRadius::same(8);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = Margin::same(12);
    style.spacing.slider_width = 140.0;
    style.animation_time = 0.14;

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}

pub fn format_timecode(sec: f64) -> String {
    let sec = sec.max(0.0);
    let total_cs = (sec * 100.0).round() as u64;
    let cs = total_cs % 100;
    let total_s = total_cs / 100;
    let s = total_s % 60;
    let m = (total_s / 60) % 60;
    let h = total_s / 3600;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}.{cs:02}")
    } else {
        format!("{m:02}:{s:02}.{cs:02}")
    }
}
