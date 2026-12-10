//! The launcher's start: GEN-LARP's glass logo drawn here, nothing recorded.
//!
//! On black, the logo rises in (a slight zoom, a soft glow behind it), a
//! band of light sweeps across its glass, the name appears under it with a
//! neon line, then all of it fades into the launcher. About 3.6 s; any key,
//! click or button skips to a quick fade. Its sound is made in `audio.rs`
//! (`Sound::Boot`).

use std::time::Instant;

use egui::epaint::{Mesh, Vertex};
use egui::{Align2, Color32, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions, pos2, vec2};

use crate::draw::{self as d, Weight};

/// The timeline, in seconds.
const LOGO_IN: (f32, f32) = (0.25, 1.15);
const SWEEP: (f32, f32) = (1.05, 2.05);
const NAME_IN: (f32, f32) = (1.35, 2.05);
const FADE_OUT: (f32, f32) = (2.85, 3.65);
/// The fade when skipped.
const SKIP_FADE: f32 = 0.4;

pub struct Intro {
    began: Instant,
    logo: Option<TextureHandle>,
    skipped: Option<Instant>,
}

impl Intro {
    pub fn new() -> Intro {
        Intro { began: Instant::now(), logo: None, skipped: None }
    }

    /// Skips the rest: a short fade into the launcher.
    pub fn skip(&mut self) {
        if self.skipped.is_none() {
            self.skipped = Some(Instant::now());
        }
    }

    /// Whether it has faded out and the launcher is in front.
    pub fn finished(&self) -> bool {
        self.began.elapsed().as_secs_f32() >= FADE_OUT.1
            || self.skipped.is_some_and(|at| at.elapsed().as_secs_f32() >= SKIP_FADE)
    }

    pub fn paint(&mut self, ctx: &egui::Context, p: &Painter, screen: Rect) {
        let logo = self.logo.get_or_insert_with(|| {
            let img = image::load_from_memory(include_bytes!("../assets/logo-mark.png")).map(|i| i.to_rgba8()).unwrap_or_default();
            let size = [img.width() as usize, img.height() as usize];
            ctx.load_texture("boot-logo", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), TextureOptions::LINEAR)
        });
        let t = self.began.elapsed().as_secs_f32();
        let part = |(a, b): (f32, f32)| ((t - a) / (b - a)).clamp(0.0, 1.0);

        // How much of it shows: all of it until the fade out (or the skip).
        let out = 1.0 - smooth(part(FADE_OUT));
        let out = match self.skipped {
            Some(at) => out.min(1.0 - smooth(at.elapsed().as_secs_f32() / SKIP_FADE)),
            None => out,
        };
        p.rect_filled(screen, 0.0, d::black(out));

        let unit = screen.height().min(screen.width()) / 1080.0;
        let center = screen.center() - vec2(0.0, 60.0 * unit);
        let logo_in = d::ease_out(part(LOGO_IN));
        let size = 380.0 * unit * (0.93 + 0.07 * logo_in);
        let rect = Rect::from_center_size(center, vec2(size, size));

        // The glow behind: cyan and pink, breathing slowly once in.
        let breathe = 0.85 + 0.15 * (t * 1.6).sin();
        let g = logo_in * out * breathe;
        d::glow(p, center + vec2(-70.0, 30.0) * unit, 420.0 * unit, d::fade(d::PINK, 0.16 * g));
        d::glow(p, center + vec2(80.0, -40.0) * unit, 460.0 * unit, d::fade(d::CYAN, 0.14 * g));
        d::glow(p, center, 260.0 * unit, d::white(0.05 * g));

        // The logo.
        let a = logo_in * out;
        p.image(logo.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), d::white(a));

        // The light sweeping across its glass: the logo drawn again, added,
        // brightest along a diagonal band that crosses it.
        let s = part(SWEEP);
        if s > 0.0 && s < 1.0 {
            sweep(p, logo.id(), rect, d::ease_in_out(s), 0.9 * out);
        }

        // The name, with a neon line that grows from the middle.
        let n = d::ease_out(part(NAME_IN));
        if n > 0.0 {
            let y = rect.bottom() + 46.0 * unit;
            let spacing = (14.0 - 6.0 * n) * unit;
            d::spaced(p, pos2(center.x, y), Align2::CENTER_CENTER, "GEN-LARP", 46.0 * unit, Weight::Light, d::white(n * out), spacing);
            let half = 150.0 * unit * n;
            let ly = y + 40.0 * unit;
            let left = Rect::from_min_max(pos2(center.x - half, ly), pos2(center.x, ly + 2.0 * unit));
            let right = Rect::from_min_max(pos2(center.x, ly), pos2(center.x + half, ly + 2.0 * unit));
            d::horizontal(p, left, Color32::TRANSPARENT, d::fade(d::CYAN, n * out));
            d::horizontal(p, right, d::fade(d::PINK, n * out), Color32::TRANSPARENT);
            d::spaced(p, pos2(center.x, ly + 30.0 * unit), Align2::CENTER_CENTER, "ENGINE", 15.0 * unit, Weight::Regular, d::fade(d::SUB, 0.8 * n * out), 6.0 * unit);
        }
        ctx.request_repaint();
    }
}

/// A band of light across the logo's glass at `at` (0 to 1, left to right):
/// the texture drawn added (alpha 0, so it only brightens), on a grid whose
/// vertices are lit by their distance from the band.
fn sweep(p: &Painter, tex: egui::TextureId, rect: Rect, at: f32, strength: f32) {
    const N: u32 = 40;
    let mut mesh = Mesh::with_texture(tex);
    // The band runs on a slant: x plus some of y.
    let pos = -0.4 + 1.8 * at;
    for j in 0..=N {
        for i in 0..=N {
            let u = i as f32 / N as f32;
            let v = j as f32 / N as f32;
            let k = u + 0.35 * v - pos;
            let light = (-(k * k) / (2.0 * 0.07 * 0.07)).exp() * strength;
            let c = (255.0 * light) as u8;
            mesh.vertices.push(Vertex {
                pos: Pos2::new(rect.left() + u * rect.width(), rect.top() + v * rect.height()),
                uv: pos2(u, v),
                color: Color32::from_rgba_premultiplied(c, c, c, 0),
            });
        }
    }
    for j in 0..N {
        for i in 0..N {
            let a = j * (N + 1) + i;
            mesh.add_triangle(a, a + 1, a + N + 1);
            mesh.add_triangle(a + 1, a + N + 2, a + N + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Smoothstep, clamped: a fade with no edge at either end.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
