use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use motionly_core::{EvaluatedTextOverlay, TextTheme};
use std::collections::HashMap;
use std::path::PathBuf;

pub struct FontLibrary {
    fonts: HashMap<String, FontArc>,
    fallback: Option<FontArc>,
}

impl FontLibrary {
    pub fn load_system_fonts() -> Self {
        let candidates = [
            ("Segoe UI", "C:\\Windows\\Fonts\\segoeui.ttf"),
            ("Segoe UI Bold", "C:\\Windows\\Fonts\\segoeuib.ttf"),
            ("Arial", "C:\\Windows\\Fonts\\arial.ttf"),
            ("Arial Bold", "C:\\Windows\\Fonts\\arialbd.ttf"),
            ("Calibri", "C:\\Windows\\Fonts\\calibri.ttf"),
            ("Consolas", "C:\\Windows\\Fonts\\consola.ttf"),
            ("Georgia", "C:\\Windows\\Fonts\\georgia.ttf"),
            ("Impact", "C:\\Windows\\Fonts\\impact.ttf"),
            ("Verdana", "C:\\Windows\\Fonts\\verdana.ttf"),
        ];

        let mut fonts = HashMap::new();
        let mut fallback = None;

        for (name, path) in candidates {
            let pb = PathBuf::from(path);
            if let Ok(bytes) = std::fs::read(&pb) {
                if let Ok(font) = FontArc::try_from_vec(bytes) {
                    if fallback.is_none() {
                        fallback = Some(font.clone());
                    }
                    fonts.insert(name.to_string(), font);
                }
            }
        }

        Self { fonts, fallback }
    }

    pub fn available_families(&self) -> Vec<String> {
        vec![
            "Segoe UI".to_string(),
            "Arial".to_string(),
            "Calibri".to_string(),
            "Consolas".to_string(),
            "Georgia".to_string(),
            "Impact".to_string(),
            "Verdana".to_string(),
        ]
    }

    fn resolve(&self, family: &str, bold: bool) -> Option<&FontArc> {
        if bold {
            let bname = format!("{family} Bold");
            if let Some(f) = self.fonts.get(&bname) {
                return Some(f);
            }
        }
        self.fonts
            .get(family)
            .or_else(|| self.fallback.as_ref())
    }
}

pub struct RasterizedText {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub fn rasterize_text_overlay(
    lib: &FontLibrary,
    eval: &EvaluatedTextOverlay,
    canvas_w: u32,
    canvas_h: u32,
) -> Option<RasterizedText> {
    let ov = &eval.overlay;
    let font = lib.resolve(&ov.font_family, ov.bold)?;

    let text: String = ov.text.chars().take(eval.visible_chars).collect();
    if text.is_empty() || eval.opacity <= 0.01 {
        return None;
    }

    let scale_factor = (canvas_h as f32 / 1080.0).max(0.4) * eval.scale;
    let px = (ov.font_size * scale_factor).clamp(14.0, 260.0);
    let scale = PxScale::from(px);
    let scaled_font = font.as_scaled(scale);

    let lines: Vec<&str> = text.lines().collect();
    let line_height = scaled_font.height() + scaled_font.line_gap().max(px * 0.2);

    let mut line_widths = Vec::with_capacity(lines.len());
    let mut max_w = 0.0f32;
    for line in &lines {
        let mut w = 0.0f32;
        let mut prev = None;
        for ch in line.chars() {
            let g = scaled_font.glyph_id(ch);
            if let Some(p) = prev {
                w += scaled_font.kern(p, g);
            }
            w += scaled_font.h_advance(g);
            prev = Some(g);
        }
        line_widths.push(w);
        max_w = max_w.max(w);
    }

    let pad_x = (px * 0.55).round() as i32;
    let pad_y = (px * 0.32).round() as i32;
    let box_w = ((max_w.ceil() as i32) + pad_x * 2).max(16) as u32;
    let box_h = (((lines.len() as f32 * line_height).ceil() as i32) + pad_y * 2).max(16) as u32;

    let mut bgra = vec![0u8; (box_w * box_h * 4) as usize];

    // Draw themed pill / box background
    let draw_bg = ov.theme != TextTheme::Clean;
    if draw_bg {
        let (bg_r, bg_g, bg_b, bg_a) = match ov.theme {
            TextTheme::Clean => (0, 0, 0, 0),
            TextTheme::Glass => (22, 26, 40, 175),
            TextTheme::Cinematic => (8, 10, 14, 215),
            TextTheme::Neon => (16, 12, 34, 210),
            TextTheme::Boxed => (ov.bg_color[0], ov.bg_color[1], ov.bg_color[2], ov.bg_color[3]),
            TextTheme::Karaoke => (18, 20, 32, 220),
        };
        let radius = (ov.border_radius * scale_factor).min(box_h as f32 * 0.5);
        let alpha_mul = eval.opacity * (bg_a as f32 / 255.0);

        for y in 0..box_h {
            for x in 0..box_w {
                let cov = rounded_rect_coverage(x as f32 + 0.5, y as f32 + 0.5, box_w as f32, box_h as f32, radius);
                if cov > 0.001 {
                    let a = (cov * alpha_mul * 255.0).round() as u8;
                    let idx = ((y * box_w + x) * 4) as usize;
                    // Border highlight for Glass / Neon
                    let edge = is_rounded_border(x as f32 + 0.5, y as f32 + 0.5, box_w as f32, box_h as f32, radius, 2.0 * scale_factor);
                    if edge && ov.theme == TextTheme::Neon {
                        bgra[idx] = 252;
                        bgra[idx + 1] = 120;
                        bgra[idx + 2] = 160;
                        bgra[idx + 3] = (eval.opacity * 235.0) as u8;
                    } else if edge && ov.theme == TextTheme::Glass {
                        bgra[idx] = 255;
                        bgra[idx + 1] = 255;
                        bgra[idx + 2] = 255;
                        bgra[idx + 3] = (eval.opacity * 70.0) as u8;
                    } else {
                        bgra[idx] = bg_b;
                        bgra[idx + 1] = bg_g;
                        bgra[idx + 2] = bg_r;
                        bgra[idx + 3] = a;
                    }
                }
            }
        }
    }

    let ascent = scaled_font.ascent();
    let total_chars = ov.text.chars().count().max(1);
    let karaoke_cutoff = (eval.progress * total_chars as f32).ceil() as usize;
    let mut char_counter = 0usize;

    for (li, line) in lines.iter().enumerate() {
        let lw = line_widths[li];
        let mut cursor_x = pad_x as f32 + (max_w - lw) * 0.5;
        let baseline_y = pad_y as f32 + ascent + li as f32 * line_height;
        let mut prev = None;

        for ch in line.chars() {
            let gid = scaled_font.glyph_id(ch);
            if let Some(p) = prev {
                cursor_x += scaled_font.kern(p, gid);
            }
            let glyph = gid.with_scale_and_position(scale, ab_glyph::point(cursor_x, baseline_y));
            let is_karaoke_active = ov.theme == TextTheme::Karaoke && char_counter < karaoke_cutoff;
            let (tr, tg, tb) = if is_karaoke_active {
                (124u8, 240u8, 255u8)
            } else {
                (ov.color[0], ov.color[1], ov.color[2])
            };

            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, cov| {
                    let px_x = bounds.min.x.floor() as i32 + gx as i32;
                    let px_y = bounds.min.y.floor() as i32 + gy as i32;
                    if px_x >= 0 && px_y >= 0 && (px_x as u32) < box_w && (px_y as u32) < box_h {
                        let fg_a = (cov * eval.opacity * (ov.color[3] as f32 / 255.0)).clamp(0.0, 1.0);
                        if fg_a > 0.002 {
                            let idx = ((px_y as u32 * box_w + px_x as u32) * 4) as usize;
                            let dst_a = bgra[idx + 3] as f32 / 255.0;
                            let out_a = fg_a + dst_a * (1.0 - fg_a);
                            if out_a > 1e-4 {
                                let blend = |fg: u8, bg: u8| -> u8 {
                                    (((fg as f32 * fg_a + bg as f32 * dst_a * (1.0 - fg_a)) / out_a)
                                        .clamp(0.0, 255.0)) as u8
                                };
                                bgra[idx] = blend(tb, bgra[idx]);
                                bgra[idx + 1] = blend(tg, bgra[idx + 1]);
                                bgra[idx + 2] = blend(tr, bgra[idx + 2]);
                                bgra[idx + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
                            }
                        }
                    }
                });
            }

            cursor_x += scaled_font.h_advance(gid);
            prev = Some(gid);
            char_counter += 1;
        }
    }

    let _ = canvas_w;
    Some(RasterizedText {
        width: box_w,
        height: box_h,
        bgra,
    })
}

fn sdf_rounded_rect(px: f32, py: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let qx = (px - cx).abs() - (cx - r);
    let qy = (py - cy).abs() - (cy - r);
    let out_dist = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let in_dist = qx.max(qy).min(0.0);
    out_dist + in_dist - r
}

fn rounded_rect_coverage(px: f32, py: f32, w: f32, h: f32, r: f32) -> f32 {
    let d = sdf_rounded_rect(px, py, w, h, r);
    (0.5 - d).clamp(0.0, 1.0)
}

fn is_rounded_border(px: f32, py: f32, w: f32, h: f32, r: f32, thickness: f32) -> bool {
    let d = sdf_rounded_rect(px, py, w, h, r);
    d <= 0.0 && d >= -thickness
}
