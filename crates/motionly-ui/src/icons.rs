use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

pub fn draw_vu_meter(painter: &Painter, rect: Rect, level: f32, accent: Color32) {
    painter.rect_filled(rect, 3.0, Color32::from_rgb(14, 16, 24));
    let clamped = level.clamp(0.0, 1.0);
    if clamped > 0.005 {
        let fill_w = rect.width() * clamped;
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
        let col = if clamped > 0.88 {
            Color32::from_rgb(244, 63, 94)
        } else if clamped > 0.65 {
            Color32::from_rgb(245, 158, 11)
        } else {
            accent
        };
        painter.rect_filled(fill_rect, 3.0, col);
    }
}

pub fn draw_brand_mark(painter: &Painter, center: Pos2, radius: f32, accent: Color32) {
    painter.circle_filled(center, radius, accent);
    painter.circle_stroke(center, radius + 2.0, Stroke::new(1.2, Color32::from_white_alpha(45)));
    // Inner aperture play triangle
    let r = radius * 0.48;
    let pts = vec![
        Pos2::new(center.x - r * 0.45, center.y - r * 0.75),
        Pos2::new(center.x + r * 0.85, center.y),
        Pos2::new(center.x - r * 0.45, center.y + r * 0.75),
    ];
    painter.add(egui::Shape::convex_polygon(pts, Color32::WHITE, Stroke::NONE));
}
