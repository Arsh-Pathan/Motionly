use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2};

fn contrast_for(color: Color32) -> Color32 {
    let lum = 0.2126 * (color.r() as f32)
        + 0.7152 * (color.g() as f32)
        + 0.0722 * (color.b() as f32);
    if lum > 155.0 {
        Color32::from_rgb(9, 9, 11)
    } else {
        Color32::WHITE
    }
}

/// Draws a 20-segment pro audio LED meter with nominal, amber (>72%), and red (>90%) zones.
#[allow(dead_code)]
pub fn draw_vu_meter(painter: &Painter, rect: Rect, level: f32, accent: Color32) {
    const SEGMENTS: usize = 20;
    painter.rect_filled(rect, 3.0, Color32::from_rgb(10, 10, 13));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, Color32::from_rgb(34, 34, 42)),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink(2.0);
    if inner.width() <= 4.0 || inner.height() <= 2.0 {
        return;
    }

    let clamped = level.clamp(0.0, 1.0);
    let gap = 1.5_f32;
    let total_gaps = gap * (SEGMENTS as f32 - 1.0);
    let seg_w = ((inner.width() - total_gaps) / SEGMENTS as f32).max(1.5);
    let unlit = Color32::from_rgb(26, 26, 32);

    for i in 0..SEGMENTS {
        let x0 = inner.min.x + (i as f32) * (seg_w + gap);
        let x1 = (x0 + seg_w).min(inner.max.x);
        if x1 <= x0 {
            continue;
        }
        let seg_rect = Rect::from_min_max(Pos2::new(x0, inner.min.y), Pos2::new(x1, inner.max.y));
        let threshold = (i as f32 + 0.35) / SEGMENTS as f32;
        let active = clamped > 0.008 && clamped >= threshold;

        let seg_pos = (i as f32 + 0.5) / SEGMENTS as f32;
        let color = if !active {
            unlit
        } else if seg_pos > 0.90 {
            Color32::from_rgb(239, 68, 68)
        } else if seg_pos > 0.72 {
            Color32::from_rgb(245, 158, 11)
        } else {
            accent
        };

        painter.rect_filled(seg_rect, 1.0, color);
    }
}

/// Draws the crisp monochrome Motionly shutter/aperture brand mark.
pub fn draw_brand_mark(painter: &Painter, center: Pos2, radius: f32, accent: Color32) {
    let fg = contrast_for(accent);
    painter.circle_filled(center, radius, accent);
    painter.circle_stroke(
        center,
        radius + 1.5,
        Stroke::new(1.0, Color32::from_white_alpha(38)),
    );

    // Subtle inner aperture ring
    let ring_col = Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 46);
    painter.circle_stroke(center, radius * 0.72, Stroke::new(1.0, ring_col));

    // Optical-centered play/aperture triangle
    let r = radius * 0.46;
    let pts = vec![
        Pos2::new(center.x - r * 0.42, center.y - r * 0.74),
        Pos2::new(center.x + r * 0.86, center.y),
        Pos2::new(center.x - r * 0.42, center.y + r * 0.74),
    ];
    painter.add(Shape::convex_polygon(pts, fg, Stroke::NONE));
}

/// Draws a crisp vector play triangle centered at `center`.
#[allow(dead_code)]
pub fn draw_play_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.45;
    let pts = vec![
        Pos2::new(center.x - r * 0.45, center.y - r * 0.80),
        Pos2::new(center.x + r * 0.85, center.y),
        Pos2::new(center.x - r * 0.45, center.y + r * 0.80),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Draws two crisp vertical pause bars centered at `center`.
#[allow(dead_code)]
pub fn draw_pause_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let bar_w = (size * 0.22).max(2.0);
    let bar_h = size * 0.78;
    let gap = (size * 0.18).max(1.5);
    let left = Rect::from_center_size(
        Pos2::new(center.x - (bar_w + gap) * 0.5, center.y),
        Vec2::new(bar_w, bar_h),
    );
    let right = Rect::from_center_size(
        Pos2::new(center.x + (bar_w + gap) * 0.5, center.y),
        Vec2::new(bar_w, bar_h),
    );
    painter.rect_filled(left, CornerRadius::same(1), color);
    painter.rect_filled(right, CornerRadius::same(1), color);
}

/// Draws a sleek vector display monitor icon inside `rect`.
#[allow(dead_code)]
pub fn draw_monitor_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    let screen = Rect::from_min_max(
        rect.min + Vec2::new(1.0, 1.0),
        Pos2::new(rect.max.x - 1.0, rect.max.y - rect.height() * 0.24),
    );
    painter.rect_stroke(screen, 2.0, stroke, egui::StrokeKind::Inside);

    let cx = rect.center().x;
    let neck_top = screen.max.y;
    let base_y = rect.max.y - 1.0;
    painter.line_segment([Pos2::new(cx, neck_top), Pos2::new(cx, base_y)], stroke);
    let foot_half = rect.width() * 0.24;
    painter.line_segment(
        [Pos2::new(cx - foot_half, base_y), Pos2::new(cx + foot_half, base_y)],
        stroke,
    );
}

/// Draws a sleek vector application window icon inside `rect`.
#[allow(dead_code)]
pub fn draw_window_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    let frame = rect.shrink(1.0);
    painter.rect_stroke(frame, 2.5, stroke, egui::StrokeKind::Inside);

    let bar_y = frame.min.y + frame.height() * 0.28;
    painter.line_segment(
        [Pos2::new(frame.min.x, bar_y), Pos2::new(frame.max.x, bar_y)],
        Stroke::new(1.1, color),
    );

    // Subtle titlebar indicator dots
    let dot_y = (frame.min.y + bar_y) * 0.5;
    let r = (frame.height() * 0.05).max(1.0);
    painter.circle_filled(Pos2::new(frame.min.x + 4.0, dot_y), r, color);
    painter.circle_filled(Pos2::new(frame.min.x + 8.0, dot_y), r, color);
}
