use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText, Shadow,
    Stroke, Style, TextStyle, Visuals, WidgetText,
};
use motionly_core::AccentTheme;
use std::sync::Arc;

// Pure Obsidian & Matte Graphite Studio Palette
pub const BG_BASE: Color32 = Color32::from_rgb(7, 7, 9); // #070709
pub const BG_PANEL: Color32 = Color32::from_rgb(14, 14, 17); // #0E0E11
pub const BG_ELEVATED: Color32 = Color32::from_rgb(20, 20, 24); // #141418
pub const BG_CARD: Color32 = Color32::from_rgb(26, 26, 32); // #1A1A20
pub const BG_HOVER: Color32 = Color32::from_rgb(36, 36, 44); // #24242C
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(36, 36, 44); // #24242C
pub const BORDER_STRONG: Color32 = Color32::from_rgb(62, 62, 74); // #3E3E4A

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(252, 252, 254); // #FCFCFE
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(165, 165, 176); // #A5A5B0
pub const TEXT_MUTED: Color32 = Color32::from_rgb(106, 106, 118); // #6A6A76

pub const DANGER: Color32 = Color32::from_rgb(239, 68, 68);
pub const SUCCESS: Color32 = Color32::from_rgb(34, 197, 94);

/// Installs crisp native desktop fonts (`Segoe UI` / `Cascadia Mono`) with clean fallbacks.
pub fn install_studio_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf")
        .or_else(|_| std::fs::read(r"C:\Windows\Fonts\arial.ttf"))
    {
        fonts
            .font_data
            .insert("studio_sans".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "studio_sans".to_owned());
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\CascadiaMono.ttf")
        .or_else(|_| std::fs::read(r"C:\Windows\Fonts\consola.ttf"))
    {
        fonts
            .font_data
            .insert("studio_mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "studio_mono".to_owned());
    }

    ctx.set_fonts(fonts);
}

pub fn accent_color(theme: AccentTheme) -> Color32 {
    let [r, g, b] = theme.rgb();
    Color32::from_rgb(r, g, b)
}

pub fn accent_soft(theme: AccentTheme, alpha: u8) -> Color32 {
    let [r, g, b] = theme.rgb();
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

/// Computes an accessible foreground color for text/icons placed on top of a filled `theme` surface.
pub fn accent_contrast_fg(theme: AccentTheme) -> Color32 {
    let [r, g, b] = theme.rgb();
    let lum = 0.2126 * (r as f32) + 0.7152 * (g as f32) + 0.0722 * (b as f32);
    if lum > 155.0 {
        Color32::from_rgb(9, 9, 11)
    } else {
        Color32::WHITE
    }
}

/// Renders a crisp pill toggle button with proper foreground/background contrast.
pub fn pill_button<'a>(
    label: impl Into<WidgetText>,
    selected: bool,
    accent: AccentTheme,
) -> egui::Button<'a> {
    let acc = accent_color(accent);
    let mut text: WidgetText = label.into();
    if selected {
        text = text.color(accent_contrast_fg(accent));
        egui::Button::new(text)
            .fill(acc)
            .stroke(Stroke::new(1.0, acc))
            .corner_radius(CornerRadius::same(14))
    } else {
        text = text.color(TEXT_SECONDARY);
        egui::Button::new(text)
            .fill(BG_CARD)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(14))
    }
}

/// Renders an uppercase studio section header with disciplined vertical breathing room.
pub fn section_header(ui: &mut egui::Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(title.to_uppercase())
            .size(10.5)
            .strong()
            .color(TEXT_MUTED),
    );
    ui.add_space(2.0);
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

    visuals.selection.bg_fill = accent_soft(accent, 45);
    visuals.selection.stroke = Stroke::new(1.2, acc);
    visuals.hyperlink_color = acc;

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = BG_CARD;
    visuals.widgets.inactive.weak_bg_fill = BG_CARD;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = accent_soft(accent, 55);
    visuals.widgets.active.weak_bg_fill = BG_HOVER;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2, acc);
    visuals.widgets.active.fg_stroke = Stroke::new(1.4, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    visuals.widgets.open.bg_fill = BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);

    visuals.slider_trailing_fill = true;
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.window_shadow = Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(180),
    };
    visuals.popup_shadow = visuals.window_shadow;
    visuals.menu_corner_radius = CornerRadius::same(8);

    style.visuals = visuals;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(16.5, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Small, FontId::new(11.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.0, FontFamily::Monospace),
    );

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.slider_width = 140.0;
    style.animation_time = 0.12;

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
