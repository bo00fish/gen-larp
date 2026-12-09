//! Drawing helpers: the launcher's colours, type, glass, gradients and
//! icons.

use egui::epaint::{Mesh, RectShape, Shadow};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

pub const TEXT: Color32 = Color32::WHITE;
pub const SUB: Color32 = Color32::from_rgb(190, 198, 218);
pub const DIM: Color32 = Color32::from_rgb(128, 136, 160);
pub const PINK: Color32 = Color32::from_rgb(255, 79, 163);
pub const CYAN: Color32 = Color32::from_rgb(79, 216, 255);
pub const GOOD: Color32 = Color32::from_rgb(92, 230, 160);
pub const WARN: Color32 = Color32::from_rgb(255, 184, 77);
pub const BAD: Color32 = Color32::from_rgb(255, 99, 112);
pub const NIGHT: Color32 = Color32::from_rgb(6, 8, 15);

pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub fn white(a: f32) -> Color32 {
    Color32::WHITE.gamma_multiply(a.clamp(0.0, 1.0))
}

pub fn black(a: f32) -> Color32 {
    Color32::from_black_alpha((a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn fade(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

#[derive(Clone, Copy)]
pub enum Weight {
    Light,
    Regular,
    Semi,
}

pub fn font(size: f32, w: Weight) -> FontId {
    let family = match w {
        Weight::Light => FontFamily::Name("light".into()),
        Weight::Regular => FontFamily::Proportional,
        Weight::Semi => FontFamily::Name("semi".into()),
    };
    FontId::new(size, family)
}

/// The layout of `s`: one section, or for text with Arabic, a section for
/// each character in the order they are seen (`crate::text::visual`), so
/// that the shaper turns nothing around.
fn job(s: &str, size: f32, w: Weight, color: Color32, spacing: f32) -> LayoutJob {
    let format = TextFormat { font_id: font(size, w), color, extra_letter_spacing: spacing, ..Default::default() };
    match crate::text::visual(s) {
        None => LayoutJob::single_section(s.to_owned(), format),
        Some(chars) => {
            let mut job = LayoutJob::default();
            let mut buf = [0u8; 4];
            // `append` merges a section into the one before it when their
            // formats are equal: `expand_bg` (drawn only with a background,
            // and these have none) tells each from its neighbour.
            for (i, c) in chars.into_iter().enumerate() {
                let format = TextFormat { expand_bg: if i % 2 == 0 { 0.0 } else { 0.001 }, ..format.clone() };
                job.append(c.encode_utf8(&mut buf), 0.0, format);
            }
            job
        }
    }
}

/// Text at `pos` by `anchor`; returns where it went.
pub fn text(p: &Painter, pos: Pos2, anchor: Align2, s: &str, size: f32, w: Weight, color: Color32) -> Rect {
    spaced(p, pos, anchor, s, size, w, color, 0.0)
}

/// Text set by the middle of its letters rather than of its line: the
/// line holds room below the letters, which puts them low in a button.
pub fn text_mid(p: &Painter, pos: Pos2, anchor: Align2, s: &str, size: f32, w: Weight, color: Color32) -> Rect {
    text(p, pos - vec2(0.0, size * 0.08), anchor, s, size, w, color)
}

/// Text with letters spread `spacing` apart.
pub fn spaced(p: &Painter, pos: Pos2, anchor: Align2, s: &str, size: f32, w: Weight, color: Color32, spacing: f32) -> Rect {
    let galley = p.layout_job(job(s, size, w, color, spacing));
    let rect = anchor.anchor_size(pos, galley.size());
    p.galley(rect.min, galley, color);
    rect
}

/// Text wrapped at `width`; returns its height. Text that reads right to
/// left is broken into lines in reading order and set against the right.
pub fn wrapped(p: &Painter, pos: Pos2, s: &str, size: f32, w: Weight, color: Color32, width: f32) -> f32 {
    if crate::text::visual(s).is_none() {
        let galley = p.layout(s.to_owned(), font(size, w), color, width);
        let h = galley.size().y;
        p.galley(pos, galley, color);
        return h;
    }
    let mut lines: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        match lines.last_mut() {
            Some(line) if text_width(p, &format!("{line} {word}"), size, w) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    let mut y = pos.y;
    for line in lines {
        let r = text(p, pos2(pos.x + width, y), Align2::RIGHT_TOP, &line, size, w, color);
        y += r.height();
    }
    y - pos.y
}

pub fn text_width(p: &Painter, s: &str, size: f32, w: Weight) -> f32 {
    p.layout_job(job(s, size, w, TEXT, 0.0)).size().x
}

pub fn radius(r: f32) -> CornerRadius {
    CornerRadius::same(r.round().clamp(0.0, 255.0) as u8)
}

pub fn shadow(p: &Painter, rect: Rect, r: f32, strength: f32) {
    let s = Shadow { offset: [0, 10], blur: 30, spread: 0, color: black(0.55 * strength) };
    p.add(s.as_shape(rect, radius(r)));
}

/// A pane of frosted glass: the blurred picture behind it (`behind`, drawn
/// over `screen`), darkened, with a thin light edge.
pub fn glass(p: &Painter, rect: Rect, r: f32, behind: Option<(egui::TextureId, Rect, Rect)>, alpha: f32) {
    if let Some((tex, screen, uv)) = behind {
        // The part of the blurred picture under `rect`.
        let to_uv = |pos: Pos2| {
            let t = (pos - screen.min) / screen.size();
            pos2(uv.min.x + t.x * uv.width(), uv.min.y + t.y * uv.height())
        };
        let part = Rect::from_min_max(to_uv(rect.min), to_uv(rect.max));
        p.add(Shape::Rect(RectShape::filled(rect, radius(r), white(alpha)).with_texture(tex, part)));
    }
    p.rect_filled(rect, radius(r), rgba(10, 14, 28, (150.0 * alpha) as u8));
    p.rect_stroke(rect, radius(r), Stroke::new(1.0, white(0.10 * alpha)), StrokeKind::Inside);
}

/// The focus ring: white, a little outside `rect`, with a soft glow.
pub fn ring(p: &Painter, rect: Rect, r: f32, a: f32) {
    if a <= 0.01 {
        return;
    }
    let outer = rect.expand(5.0);
    p.rect_stroke(outer.expand(3.0), radius(r + 8.0), Stroke::new(6.0, white(0.08 * a)), StrokeKind::Middle);
    p.rect_stroke(outer, radius(r + 5.0), Stroke::new(3.0, white(a)), StrokeKind::Middle);
}

/// A rectangle shaded between four corner colours (top left, top right,
/// bottom right, bottom left).
pub fn gradient(p: &Painter, rect: Rect, c: [Color32; 4]) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), c[0]);
    mesh.colored_vertex(rect.right_top(), c[1]);
    mesh.colored_vertex(rect.right_bottom(), c[2]);
    mesh.colored_vertex(rect.left_bottom(), c[3]);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

pub fn vertical(p: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    gradient(p, rect, [top, top, bottom, bottom]);
}

pub fn horizontal(p: &Painter, rect: Rect, left: Color32, right: Color32) {
    gradient(p, rect, [left, right, right, left]);
}

/// A soft round glow: `color` at the middle, nothing at `r`.
pub fn glow(p: &Painter, center: Pos2, r: f32, color: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    let n = 48;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + vec2(a.cos(), a.sin()) * r, Color32::TRANSPARENT);
    }
    for i in 1..=n as u32 {
        mesh.add_triangle(0, i, i + 1);
    }
    p.add(Shape::mesh(mesh));
}

/// `img` drawn to cover `rect` (cut to its shape), zoomed by `zoom`.
pub fn cover_uv(img: Vec2, rect: Rect, zoom: f32) -> Rect {
    let ra = rect.width() / rect.height();
    let ia = img.x / img.y;
    let (w, h) = if ia > ra { (ra / ia, 1.0) } else { (1.0, ia / ra) };
    let (w, h) = (w / zoom, h / zoom);
    Rect::from_center_size(pos2(0.5, 0.5), vec2(w, h))
}

pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

pub fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * t, a.max + (b.max - a.max) * t)
}

// === Icons, drawn in a square `r` ===

#[derive(Clone, Copy)]
pub enum Icon {
    Gear,
    Pulse,
    Folder,
    Pad,
    Play,
    Dots,
    Note,
    Log,
    Report,
    Keys,
    Rebuild,
    Check,
}

pub fn icon(p: &Painter, r: Rect, icon: Icon, color: Color32) {
    let c = r.center();
    let s = r.width();
    let st = Stroke::new((s * 0.075).max(1.5), color);
    match icon {
        Icon::Gear => {
            let (r1, r2) = (s * 0.30, s * 0.42);
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * r1, c + d * r2], Stroke::new(s * 0.13, color));
            }
            p.circle_stroke(c, s * 0.28, st);
            p.circle_stroke(c, s * 0.11, st);
        }
        Icon::Pulse => {
            let y = c.y;
            let x0 = r.left() + s * 0.08;
            let pts = [
                pos2(x0, y),
                pos2(x0 + s * 0.22, y),
                pos2(x0 + s * 0.32, y - s * 0.28),
                pos2(x0 + s * 0.46, y + s * 0.30),
                pos2(x0 + s * 0.58, y - s * 0.12),
                pos2(x0 + s * 0.66, y),
                pos2(r.right() - s * 0.08, y),
            ];
            p.add(Shape::line(pts.to_vec(), st));
        }
        Icon::Folder => {
            let body = Rect::from_min_max(pos2(r.left() + s * 0.12, r.top() + s * 0.30), pos2(r.right() - s * 0.12, r.bottom() - s * 0.18));
            let tab = Rect::from_min_size(pos2(body.left(), body.top() - s * 0.10), vec2(s * 0.30, s * 0.14));
            p.rect_stroke(tab, radius(s * 0.04), st, StrokeKind::Middle);
            p.rect_stroke(body, radius(s * 0.06), st, StrokeKind::Middle);
        }
        Icon::Pad => {
            let body = Rect::from_center_size(c, vec2(s * 0.78, s * 0.46));
            p.rect_stroke(body, radius(s * 0.2), st, StrokeKind::Middle);
            let l = c + vec2(-s * 0.2, 0.0);
            p.line_segment([l - vec2(s * 0.08, 0.0), l + vec2(s * 0.08, 0.0)], st);
            p.line_segment([l - vec2(0.0, s * 0.08), l + vec2(0.0, s * 0.08)], st);
            p.circle_filled(c + vec2(s * 0.17, -s * 0.05), s * 0.04, color);
            p.circle_filled(c + vec2(s * 0.25, s * 0.04), s * 0.04, color);
        }
        Icon::Play => {
            let pts = vec![c + vec2(-s * 0.18, -s * 0.24), c + vec2(s * 0.26, 0.0), c + vec2(-s * 0.18, s * 0.24)];
            p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Dots => {
            for dx in [-1.0, 0.0, 1.0] {
                p.circle_filled(c + vec2(dx * s * 0.22, 0.0), s * 0.06, color);
            }
        }
        Icon::Note => {
            p.circle_filled(c + vec2(-s * 0.12, s * 0.2), s * 0.11, color);
            p.line_segment([c + vec2(-s * 0.02, s * 0.2), c + vec2(-s * 0.02, -s * 0.28)], st);
            p.line_segment([c + vec2(-s * 0.02, -s * 0.28), c + vec2(s * 0.22, -s * 0.18)], st);
        }
        Icon::Log | Icon::Report => {
            let page = Rect::from_center_size(c, vec2(s * 0.56, s * 0.72));
            p.rect_stroke(page, radius(s * 0.06), st, StrokeKind::Middle);
            let lines = if matches!(icon, Icon::Log) { 4 } else { 3 };
            for i in 0..lines {
                let y = page.top() + s * 0.16 + i as f32 * s * 0.13;
                let w = if i == lines - 1 { 0.5 } else { 0.8 };
                p.line_segment([pos2(page.left() + s * 0.1, y), pos2(page.left() + s * 0.1 + page.width() * w - s * 0.1, y)], st);
            }
        }
        Icon::Keys => {
            let k = Rect::from_center_size(c, vec2(s * 0.8, s * 0.5));
            p.rect_stroke(k, radius(s * 0.08), st, StrokeKind::Middle);
            for row in 0..2 {
                for col in 0..4 {
                    let at = pos2(k.left() + s * (0.14 + col as f32 * 0.17), k.top() + s * (0.14 + row as f32 * 0.14));
                    p.circle_filled(at, s * 0.03, color);
                }
            }
            p.line_segment([pos2(k.left() + s * 0.2, k.bottom() - s * 0.1), pos2(k.right() - s * 0.2, k.bottom() - s * 0.1)], st);
        }
        Icon::Rebuild => {
            let n = 20;
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = (0.15 + 0.75 * i as f32 / n as f32) * std::f32::consts::TAU;
                    c + vec2(a.cos(), a.sin()) * s * 0.3
                })
                .collect();
            let end = *pts.last().unwrap();
            p.add(Shape::line(pts, st));
            p.add(Shape::convex_polygon(vec![end + vec2(-s * 0.12, -s * 0.02), end + vec2(s * 0.08, -s * 0.1), end + vec2(s * 0.04, s * 0.1)], color, Stroke::NONE));
        }
        Icon::Check => {
            p.add(Shape::line(vec![c + vec2(-s * 0.26, 0.0), c + vec2(-s * 0.06, s * 0.2), c + vec2(s * 0.28, -s * 0.2)], st));
        }
    }
}

/// A controller button glyph: a filled disc (or pill, for two letters)
/// with its letter cut out in the dark. Returns its width.
pub fn button_glyph(p: &Painter, center: Pos2, label: &str, color: Color32) -> f32 {
    let wide = label.chars().count() > 1;
    let (w, h) = if wide { (36.0, 24.0) } else { (24.0, 24.0) };
    let rect = Rect::from_center_size(center, vec2(w, h));
    p.rect_filled(rect, radius(h / 2.0), color);
    text_mid(p, center, Align2::CENTER_CENTER, label, if wide { 11.0 } else { 13.0 }, Weight::Semi, NIGHT);
    w
}
