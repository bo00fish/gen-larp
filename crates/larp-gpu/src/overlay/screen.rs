//! The full-screen menu: the GEN-LARP launcher's look over the running
//! game. A see-through dark veil over the whole picture, the launcher's
//! tabs across the top, the options as a list on the left, the chosen
//! one's details in a glass card on the right, and the pad's hints at
//! the bottom. Also small notices ("toasts") at the top of the screen
//! (the benchmark's).
//!
//! Drawn on the CPU (tiny-skia shapes, fontdue text from the system's
//! Segoe UI) by a worker of its own whenever what shows changes, so a
//! present never waits on it; the present copies the finished picture
//! into a texture and blends it over the frame (premultiplied alpha,
//! `crate::planes`), as the title's own interface plane is.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, SpreadMode,
    Stroke, Transform,
};

/// The colour of a piece of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Text,
    Sub,
    Dim,
    /// A value changed from the default (the launcher's cyan).
    Accent,
    /// GEN-LARP's pink.
    Pink,
    /// "Takes effect now".
    Good,
    /// "Next start", or fixed elsewhere.
    Warn,
    Bad,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub label: String,
    pub value: String,
    /// The value differs from the default.
    pub changed: bool,
    /// The value is fixed (by the environment): drawn amber, with a lock.
    pub fixed: bool,
    /// While being chosen: the index of the choice shown and their count.
    pub choosing: Option<(usize, usize)>,
    /// An action (no value): drawn as a button.
    pub action: bool,
}

/// The chosen row's details, in the card on the right.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Details {
    pub title: String,
    pub about: String,
    /// When a change takes effect, and its colour.
    pub effect: Option<(String, Ink)>,
    /// A line of state (what this run uses).
    pub state: String,
    /// The last thing done (written, could not write...).
    pub note: Option<(String, Ink)>,
    /// Where it is kept, at the card's foot.
    pub file: String,
    /// Big figures (the benchmark's result): value, unit, label.
    pub figures: Vec<(String, String, String)>,
}

/// What the menu shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Screen {
    pub tabs: Vec<String>,
    pub tab: usize,
    pub heading: String,
    pub sub: String,
    pub items: Vec<Item>,
    pub cursor: usize,
    /// The first item shown; [`ROWS`] show at once.
    pub top: usize,
    pub details: Details,
    /// The pad's hints: button, words.
    pub hints: Vec<(String, String)>,
}

/// A notice at the top of the screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Toast {
    pub title: String,
    pub line: String,
    /// A dot before the title, and its colour (pulsing red while recording).
    pub dot: Option<Ink>,
    /// Big figures under the line: value, label.
    pub figures: Vec<(String, String)>,
    /// How far a bar under it is along (0..1).
    pub progress: Option<f32>,
}

/// Rows of the list shown at once.
pub const ROWS: usize = 11;

#[derive(Default)]
struct Want {
    number: u64,
    menu: Option<Screen>,
    toast: Option<Toast>,
}

static WANT: Mutex<Want> = Mutex::new(Want { number: 0, menu: None, toast: None });
static WAKE: Condvar = Condvar::new();
static SHOWN: AtomicBool = AtomicBool::new(false);
/// The output's size the present last asked for: width << 32 | height.
static OUTPUT: AtomicU64 = AtomicU64::new(0);
/// The first picture's number of the current showing: one drawn before
/// it (a stale one, of the last showing) is not drawn.
static SHOW_FROM: AtomicU64 = AtomicU64::new(0);

/// A finished picture: its number and size, premultiplied RGBA rows.
struct Ready {
    number: u64,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

static READY: Mutex<Option<Ready>> = Mutex::new(None);

fn change(f: impl FnOnce(&mut Want)) {
    let mut w = WANT.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut w);
    w.number += 1;
    let now = w.menu.is_some() || w.toast.is_some();
    if now && !SHOWN.load(Ordering::Acquire) {
        SHOW_FROM.store(w.number, Ordering::Release);
    }
    SHOWN.store(now, Ordering::Release);
    drop(w);
    worker();
    WAKE.notify_all();
}

/// Shows the menu as `screen` has it, from the next pictures on.
pub fn show_menu(screen: Screen) {
    change(|w| w.menu = Some(screen));
}

/// Shows no menu.
pub fn hide_menu() {
    change(|w| w.menu = None);
}

/// When the toast shown goes, if it goes by itself.
static TOAST_UNTIL: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Shows `toast` at the top of the screen.
pub fn show_toast(toast: Toast) {
    *TOAST_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = None;
    change(|w| w.toast = Some(toast));
}

/// Shows `toast` at the top of the screen for `time`.
pub fn show_toast_for(toast: Toast, time: Duration) {
    change(|w| w.toast = Some(toast));
    *TOAST_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now() + time);
}

/// Takes away a toast whose time is up (each present while one shows).
fn toast_time() {
    let mut until = TOAST_UNTIL.lock().unwrap_or_else(|e| e.into_inner());
    if until.is_some_and(|t| std::time::Instant::now() >= t) {
        *until = None;
        drop(until);
        hide_toast();
    }
}

/// Shows no toast.
pub fn hide_toast() {
    change(|w| w.toast = None);
}

/// Whether anything of this module shows.
pub(crate) fn shown() -> bool {
    SHOWN.load(Ordering::Acquire)
}

/// Starts the worker that draws the pictures, once.
fn worker() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new().name("larp menu painter".into()).spawn(paint_loop);
    });
}

fn paint_loop() {
    let mut last: (u64, u64) = (0, 0);
    let mut fonts: Option<Fonts> = None;
    loop {
        let (number, menu, toast) = {
            let mut w = WANT.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let output = OUTPUT.load(Ordering::Acquire);
                if (w.menu.is_some() || w.toast.is_some()) && output != 0 && (w.number, output) != last {
                    break;
                }
                w = WAKE.wait_timeout(w, Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
            }
            (w.number, w.menu.clone(), w.toast.clone())
        };
        let output = OUTPUT.load(Ordering::Acquire);
        last = (number, output);
        let (width, height) = ((output >> 32) as u32, output as u32);
        let fonts = fonts.get_or_insert_with(Fonts::load);
        let Some(pixmap) = paint(fonts, width, height, menu.as_ref(), toast.as_ref()) else { continue };
        *READY.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Ready { number, width, height, pixels: pixmap.take() });
    }
}

// ---------------------------------------------------------------- text

struct Fonts {
    light: Option<fontdue::Font>,
    regular: Option<fontdue::Font>,
    semi: Option<fontdue::Font>,
    glyphs: HashMap<(u8, char, u32), (fontdue::Metrics, Vec<u8>)>,
}

#[derive(Clone, Copy)]
enum Weight {
    Light,
    Regular,
    Semi,
}

impl Fonts {
    fn load() -> Fonts {
        let dir = std::env::var_os("WINDIR").map_or_else(|| std::path::PathBuf::from(r"C:\Windows"), Into::into).join("Fonts");
        let font = |name: &str| {
            let bytes = std::fs::read(dir.join(name)).ok()?;
            fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
        };
        let regular = font("segoeui.ttf");
        let fonts = Fonts { light: font("segoeuil.ttf"), semi: font("seguisb.ttf"), regular, glyphs: HashMap::new() };
        if fonts.regular.is_none() {
            tracing::warn!("menu: no Segoe UI in the system's fonts; the menu's text is not drawn");
        }
        fonts
    }

    fn font(&self, w: Weight) -> Option<(&fontdue::Font, u8)> {
        let pick = match w {
            Weight::Light => self.light.as_ref().map(|f| (f, 0)),
            Weight::Regular => None,
            Weight::Semi => self.semi.as_ref().map(|f| (f, 2)),
        };
        pick.or_else(|| self.regular.as_ref().map(|f| (f, 1)))
    }

    /// The width of `s` at `size` pixels.
    fn width(&self, s: &str, size: f32, w: Weight) -> f32 {
        let Some((font, _)) = self.font(w) else { return 0.0 };
        let mut x = 0.0;
        let mut prev = None;
        for c in s.chars() {
            if let Some(p) = prev {
                x += font.horizontal_kern(p, c, size).unwrap_or(0.0);
            }
            x += font.metrics(c, size).advance_width;
            prev = Some(c);
        }
        x
    }

    /// Draws `s` with its left end at `x` and its baseline at `y`; returns
    /// its width.
    fn draw(&mut self, pm: &mut Pixmap, x: f32, y: f32, s: &str, size: f32, w: Weight, rgba: [f32; 4]) -> f32 {
        let Some((font, id)) = self.font(w) else { return 0.0 };
        let font = font.clone();
        let mut pen = x;
        let mut prev = None;
        for c in s.chars() {
            if let Some(p) = prev {
                pen += font.horizontal_kern(p, c, size).unwrap_or(0.0);
            }
            let key = (id, c, size.to_bits());
            let (metrics, bitmap) =
                self.glyphs.entry(key).or_insert_with(|| font.rasterize(c, size)).clone();
            let gx = (pen + metrics.xmin as f32).round() as i32;
            let gy = (y - metrics.height as f32 - metrics.ymin as f32).round() as i32;
            blit(pm, gx, gy, metrics.width, metrics.height, &bitmap, rgba);
            pen += metrics.advance_width;
            prev = Some(c);
        }
        if self.glyphs.len() > 4096 {
            self.glyphs.clear();
        }
        pen - x
    }
}

/// Lays a coverage bitmap over the pixmap in `rgba` (straight alpha).
fn blit(pm: &mut Pixmap, x0: i32, y0: i32, w: usize, h: usize, cover: &[u8], rgba: [f32; 4]) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let data = pm.data_mut();
    for gy in 0..h as i32 {
        let y = y0 + gy;
        if y < 0 || y >= ph {
            continue;
        }
        for gx in 0..w as i32 {
            let x = x0 + gx;
            if x < 0 || x >= pw {
                continue;
            }
            let c = f32::from(cover[(gy as usize) * w + gx as usize]) / 255.0;
            if c <= 0.0 {
                continue;
            }
            let a = c * rgba[3];
            let i = ((y * pw + x) * 4) as usize;
            for k in 0..3 {
                let d = f32::from(data[i + k]) / 255.0;
                data[i + k] = ((rgba[k] * a + d * (1.0 - a)) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            let d = f32::from(data[i + 3]) / 255.0;
            data[i + 3] = ((a + d * (1.0 - a)) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn wrap(fonts: &Fonts, text: &str, size: f32, w: Weight, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("a line");
        let tried = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if !line.is_empty() && fonts.width(&tried, size, w) > width {
            lines.push(word.to_owned());
        } else {
            *line = tried;
        }
    }
    lines
}

/// `s` cut with an ellipsis to fit `width`.
fn fit(fonts: &Fonts, s: &str, size: f32, w: Weight, width: f32) -> String {
    if fonts.width(s, size, w) <= width {
        return s.to_owned();
    }
    let mut out: String = s.to_owned();
    while !out.is_empty() && fonts.width(&format!("{out}…"), size, w) > width {
        out.pop();
    }
    format!("{}…", out.trim_end())
}

// ---------------------------------------------------------------- colours and shapes

fn ink(i: Ink, alpha: f32) -> [f32; 4] {
    let [r, g, b] = match i {
        Ink::Text => [1.0, 1.0, 1.0],
        Ink::Sub => [0.80, 0.82, 0.88],
        Ink::Dim => [0.58, 0.60, 0.68],
        Ink::Accent => [0.31, 0.85, 1.0],
        Ink::Pink => [1.0, 0.31, 0.64],
        Ink::Good => [0.40, 0.90, 0.58],
        Ink::Warn => [1.0, 0.76, 0.32],
        Ink::Bad => [1.0, 0.40, 0.40],
    };
    [r, g, b, alpha]
}

fn color(c: [f32; 4]) -> Color {
    Color::from_rgba(c[0], c[1], c[2], c[3].clamp(0.0, 1.0)).unwrap_or(Color::TRANSPARENT)
}

fn solid(c: [f32; 4]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color(c));
    p.anti_alias = true;
    p
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish()
}

fn fill_round(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: [f32; 4]) {
    if let Some(path) = rounded(x, y, w, h, r) {
        pm.fill_path(&path, &solid(c), FillRule::Winding, Transform::identity(), None);
    }
}

fn stroke_round(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, c: [f32; 4]) {
    if let Some(path) = rounded(x, y, w, h, r) {
        let stroke = Stroke { width, ..Stroke::default() };
        pm.stroke_path(&path, &solid(c), &stroke, Transform::identity(), None);
    }
}

fn gradient_rect(pm: &mut Pixmap, rect: Rect, from: Point, to: Point, stops: Vec<GradientStop>) {
    let Some(shader) = LinearGradient::new(from, to, stops, SpreadMode::Pad, Transform::identity()) else { return };
    let paint = Paint { shader, anti_alias: true, ..Paint::default() };
    pm.fill_rect(rect, &paint, Transform::identity(), None);
}

fn stop(at: f32, c: [f32; 4]) -> GradientStop {
    GradientStop::new(at, color(c))
}

/// The glow of a focused thing: rings fading outwards.
fn glow(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, k: f32) {
    for i in 1..=6 {
        let g = i as f32 * 2.0 * k;
        let a = 0.10 * (1.0 - i as f32 / 7.0);
        stroke_round(pm, x - g, y - g, w + 2.0 * g, h + 2.0 * g, r + g, 2.0 * k, [1.0, 1.0, 1.0, a]);
    }
}

/// A pad button: a light disc (a pill for two letters) with its letter
/// cut out dark. Returns its width.
fn button(pm: &mut Pixmap, fonts: &mut Fonts, x: f32, mid: f32, label: &str, k: f32, alpha: f32) -> f32 {
    let wide = label.chars().count() > 1;
    let h = 26.0 * k;
    let w = if wide { fonts.width(label, 12.0 * k, Weight::Semi) + 18.0 * k } else { h };
    fill_round(pm, x, mid - h / 2.0, w, h, h / 2.0, [0.92, 0.93, 0.97, alpha]);
    let size = if wide { 12.0 } else { 14.0 } * k;
    let tw = fonts.width(label, size, Weight::Semi);
    fonts.draw(pm, x + (w - tw) / 2.0, mid + size * 0.36, label, size, Weight::Semi, [0.04, 0.03, 0.10, alpha]);
    w
}

// ---------------------------------------------------------------- the picture

fn paint(fonts: &mut Fonts, width: u32, height: u32, menu: Option<&Screen>, toast: Option<&Toast>) -> Option<Pixmap> {
    let mut pm = Pixmap::new(width, height)?;
    let k = (height as f32 / 1080.0).min(width as f32 / 1920.0).max(0.4);
    if let Some(menu) = menu {
        paint_menu(&mut pm, fonts, k, menu);
    }
    if let Some(toast) = toast {
        paint_toast(&mut pm, fonts, k, toast, menu.is_some());
    }
    Some(pm)
}

fn paint_menu(pm: &mut Pixmap, fonts: &mut Fonts, k: f32, s: &Screen) {
    let (w, h) = (pm.width() as f32, pm.height() as f32);
    let night = |a: f32| [0.02, 0.015, 0.06, a];
    // The veil: darkest behind the list, the game showing through on the right.
    let Some(all) = Rect::from_xywh(0.0, 0.0, w, h) else { return };
    gradient_rect(pm, all, Point::from_xy(0.0, 0.0), Point::from_xy(w, 0.0), vec![
        stop(0.0, night(0.86)),
        stop(0.55, night(0.74)),
        stop(1.0, night(0.58)),
    ]);
    gradient_rect(pm, all, Point::from_xy(0.0, 0.0), Point::from_xy(0.0, h), vec![
        stop(0.0, night(0.35)),
        stop(0.18, night(0.0)),
        stop(0.82, night(0.0)),
        stop(1.0, night(0.45)),
    ]);
    // A faint pink glow low on the left, cyan high on the right.
    if let Some(r) = Rect::from_xywh(0.0, h * 0.55, w * 0.5, h * 0.45) {
        gradient_rect(pm, r, Point::from_xy(0.0, h), Point::from_xy(w * 0.4, h * 0.55), vec![
            stop(0.0, [1.0, 0.31, 0.64, 0.10]),
            stop(1.0, [1.0, 0.31, 0.64, 0.0]),
        ]);
    }
    if let Some(r) = Rect::from_xywh(w * 0.6, 0.0, w * 0.4, h * 0.4) {
        gradient_rect(pm, r, Point::from_xy(w, 0.0), Point::from_xy(w * 0.65, h * 0.35), vec![
            stop(0.0, [0.31, 0.85, 1.0, 0.08]),
            stop(1.0, [0.31, 0.85, 1.0, 0.0]),
        ]);
    }

    let left = 88.0 * k;
    let right = w - 88.0 * k;

    // The brand, with its pink-to-cyan line.
    let bw = fonts.draw(pm, left, 64.0 * k, "GEN-LARP", 22.0 * k, Weight::Semi, ink(Ink::Text, 1.0));
    if let Some(r) = Rect::from_xywh(left, 74.0 * k, bw, 3.0 * k) {
        gradient_rect(pm, r, Point::from_xy(left, 0.0), Point::from_xy(left + bw, 0.0), vec![
            stop(0.0, ink(Ink::Pink, 1.0)),
            stop(1.0, ink(Ink::Accent, 1.0)),
        ]);
    }
    fonts.draw(pm, left + bw + 14.0 * k, 64.0 * k, "Settings", 22.0 * k, Weight::Light, ink(Ink::Sub, 1.0));
    // The clock.
    let clock = local_clock();
    let cw = fonts.width(&clock, 24.0 * k, Weight::Light);
    fonts.draw(pm, right - cw, 64.0 * k, &clock, 24.0 * k, Weight::Light, ink(Ink::Text, 1.0));

    // The tabs: the chosen one a white pill.
    let ty = 128.0 * k;
    let mut x = left;
    let lb = button(pm, fonts, x, ty, "LB", k, 0.55);
    x += lb + 16.0 * k;
    for (i, tab) in s.tabs.iter().enumerate() {
        let size = 18.0 * k;
        let tw = fonts.width(tab, size, Weight::Semi);
        let pw = tw + 36.0 * k;
        let ph = 40.0 * k;
        if i == s.tab {
            fill_round(pm, x, ty - ph / 2.0, pw, ph, ph / 2.0, [1.0, 1.0, 1.0, 0.96]);
            fonts.draw(pm, x + 18.0 * k, ty + size * 0.36, tab, size, Weight::Semi, [0.04, 0.03, 0.10, 1.0]);
        } else {
            fonts.draw(pm, x + 18.0 * k, ty + size * 0.36, tab, size, Weight::Semi, ink(Ink::Sub, 0.85));
        }
        x += pw + 6.0 * k;
    }
    button(pm, fonts, x + 10.0 * k, ty, "RB", k, 0.55);

    // The heading.
    fonts.draw(pm, left, 236.0 * k, &s.heading, 46.0 * k, Weight::Light, ink(Ink::Text, 1.0));
    fonts.draw(pm, left, 272.0 * k, &s.sub, 18.0 * k, Weight::Regular, ink(Ink::Dim, 1.0));

    // The list.
    let list_x = left;
    let list_w = (w * 0.56 - left).max(400.0 * k);
    let row_h = 56.0 * k;
    let list_y = 308.0 * k;
    for slot in 0..ROWS {
        let i = s.top + slot;
        let Some(item) = s.items.get(i) else { break };
        let y = list_y + slot as f32 * row_h;
        let mid = y + row_h / 2.0;
        let focused = i == s.cursor;
        let inner = (list_x, y + 3.0 * k, list_w, row_h - 6.0 * k);
        if focused {
            glow(pm, inner.0, inner.1, inner.2, inner.3, 14.0 * k, k);
            fill_round(pm, inner.0, inner.1, inner.2, inner.3, 14.0 * k, [1.0, 1.0, 1.0, 0.13]);
            stroke_round(pm, inner.0, inner.1, inner.2, inner.3, 14.0 * k, 2.0 * k, [1.0, 1.0, 1.0, 0.95]);
        } else if slot % 2 == 0 {
            fill_round(pm, inner.0, inner.1, inner.2, inner.3, 14.0 * k, [1.0, 1.0, 1.0, 0.025]);
        }
        let size = 20.0 * k;
        let label_ink = if focused { ink(Ink::Text, 1.0) } else { ink(Ink::Sub, 0.92) };
        let pad = 24.0 * k;
        if item.action {
            let c = if focused { ink(Ink::Text, 1.0) } else { ink(Ink::Pink, 1.0) };
            let t = 7.0 * k;
            let mut pb = PathBuilder::new();
            pb.move_to(list_x + pad, mid - t);
            pb.line_to(list_x + pad + t * 1.6, mid);
            pb.line_to(list_x + pad, mid + t);
            pb.close();
            if let Some(path) = pb.finish() {
                pm.fill_path(&path, &solid(c), FillRule::Winding, Transform::identity(), None);
            }
            fonts.draw(pm, list_x + pad + 26.0 * k, mid + size * 0.36, &item.label, size, Weight::Semi, c);
            continue;
        }
        let value_room = list_w * 0.42;
        let label = fit(fonts, &item.label, size, Weight::Regular, list_w - value_room - 2.0 * pad);
        fonts.draw(pm, list_x + pad, mid + size * 0.36, &label, size, Weight::Regular, label_ink);
        // The value, on the right; while chosen, between arrows, with dots.
        let (text, vink) = match item.choosing {
            Some(_) => (format!("‹  {}  ›", item.value), ink(Ink::Accent, 1.0)),
            None if item.fixed => (format!("{}  ·  locked", item.value), ink(Ink::Warn, 1.0)),
            None if item.changed => (item.value.clone(), ink(Ink::Accent, 1.0)),
            None => (item.value.clone(), if focused { ink(Ink::Text, 1.0) } else { ink(Ink::Sub, 0.8) }),
        };
        let text = fit(fonts, &text, size, Weight::Semi, value_room - pad);
        let vw = fonts.width(&text, size, Weight::Semi);
        let vx = list_x + list_w - pad - vw;
        let base = if item.choosing.is_some() { mid + size * 0.2 } else { mid + size * 0.36 };
        fonts.draw(pm, vx, base, &text, size, Weight::Semi, vink);
        if let Some((at, count)) = item.choosing.filter(|c| c.1 <= 24) {
            let dot = 5.0 * k;
            let gap = 5.0 * k;
            let total = count as f32 * dot + (count.max(1) - 1) as f32 * gap;
            let mut dx = list_x + list_w - pad - total;
            for d in 0..count {
                let a = if d == at { 1.0 } else { 0.3 };
                fill_round(pm, dx, mid + 12.0 * k, dot, dot, dot / 2.0, ink(Ink::Accent, a));
                dx += dot + gap;
            }
        }
    }
    // The scroll bar.
    if s.items.len() > ROWS {
        let track_h = ROWS as f32 * row_h;
        let x = list_x + list_w + 14.0 * k;
        fill_round(pm, x, list_y, 4.0 * k, track_h, 2.0 * k, [1.0, 1.0, 1.0, 0.10]);
        let thumb = (track_h * ROWS as f32 / s.items.len() as f32).max(30.0 * k);
        let at = list_y + (track_h - thumb) * s.top as f32 / (s.items.len() - ROWS) as f32;
        fill_round(pm, x, at, 4.0 * k, thumb, 2.0 * k, [1.0, 1.0, 1.0, 0.7]);
    }
    let count = format!("{} / {}", (s.cursor + 1).min(s.items.len()), s.items.len());
    let cw = fonts.width(&count, 15.0 * k, Weight::Regular);
    fonts.draw(pm, list_x + list_w - cw, 272.0 * k, &count, 15.0 * k, Weight::Regular, ink(Ink::Dim, 1.0));

    // The card.
    let cx = list_x + list_w + 48.0 * k;
    let cwid = right - cx;
    let cy = list_y + 3.0 * k;
    let ch = ROWS as f32 * row_h - 6.0 * k;
    if cwid > 200.0 * k {
        paint_card(pm, fonts, k, &s.details, cx, cy, cwid, ch);
    }

    // The hints, at the bottom right.
    let hy = h - 56.0 * k;
    let mut x = right;
    for (glyph, words) in s.hints.iter().rev() {
        let size = 17.0 * k;
        let ww = fonts.width(words, size, Weight::Regular);
        x -= ww;
        fonts.draw(pm, x, hy + size * 0.36, words, size, Weight::Regular, ink(Ink::Sub, 1.0));
        let bw = if glyph.chars().count() > 1 { fonts.width(glyph, 12.0 * k, Weight::Semi) + 18.0 * k } else { 26.0 * k };
        x -= 10.0 * k + bw;
        button(pm, fonts, x, hy, glyph, k, 0.9);
        x -= 32.0 * k;
    }
    fonts.draw(pm, left, hy + 6.0 * k, "F10  close", 15.0 * k, Weight::Regular, ink(Ink::Dim, 1.0));
}

#[allow(clippy::too_many_arguments)]
fn paint_card(pm: &mut Pixmap, fonts: &mut Fonts, k: f32, d: &Details, x: f32, y: f32, w: f32, h: f32) {
    let r = 22.0 * k;
    fill_round(pm, x, y, w, h, r, [0.08, 0.07, 0.16, 0.55]);
    if let Some(rect) = Rect::from_xywh(x, y, w, h * 0.5) {
        let mut mask_pm = Pixmap::new(pm.width(), pm.height());
        if let Some(m) = mask_pm.as_mut() {
            fill_round(m, x, y, w, h, r, [1.0, 1.0, 1.0, 1.0]);
        }
        let mask = mask_pm.as_ref().map(|m| tiny_skia::Mask::from_pixmap(m.as_ref(), tiny_skia::MaskType::Alpha));
        if let Some(shader) = LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x, y + h * 0.5),
            vec![stop(0.0, [1.0, 1.0, 1.0, 0.08]), stop(1.0, [1.0, 1.0, 1.0, 0.0])],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let paint = Paint { shader, anti_alias: true, ..Paint::default() };
            pm.fill_rect(rect, &paint, Transform::identity(), mask.as_ref());
        }
    }
    stroke_round(pm, x, y, w, h, r, 1.2 * k, [1.0, 1.0, 1.0, 0.16]);
    let pad = 32.0 * k;
    let inner = w - 2.0 * pad;
    let mut at = y + pad + 30.0 * k;
    for line in wrap(fonts, &d.title, 30.0 * k, Weight::Semi, inner).iter().take(2) {
        fonts.draw(pm, x + pad, at, line, 30.0 * k, Weight::Semi, ink(Ink::Text, 1.0));
        at += 38.0 * k;
    }
    if let Some(rect) = Rect::from_xywh(x + pad, at - 18.0 * k, 48.0 * k, 3.0 * k) {
        gradient_rect(pm, rect, Point::from_xy(x + pad, 0.0), Point::from_xy(x + pad + 48.0 * k, 0.0), vec![
            stop(0.0, ink(Ink::Pink, 1.0)),
            stop(1.0, ink(Ink::Accent, 1.0)),
        ]);
    }
    at += 14.0 * k;
    // Big figures (the benchmark's result) in a row.
    if !d.figures.is_empty() {
        let cols = d.figures.len().min(3);
        let cw = inner / cols as f32;
        for (i, (value, unit, label)) in d.figures.iter().enumerate() {
            let (row, col) = (i / cols, i % cols);
            let fx = x + pad + col as f32 * cw;
            let fy = at + row as f32 * 104.0 * k + 52.0 * k;
            let vw = fonts.draw(pm, fx, fy, value, 52.0 * k, Weight::Light, ink(if i == 0 { Ink::Accent } else { Ink::Text }, 1.0));
            fonts.draw(pm, fx + vw + 6.0 * k, fy, unit, 17.0 * k, Weight::Regular, ink(Ink::Dim, 1.0));
            fonts.draw(pm, fx, fy + 28.0 * k, label, 15.0 * k, Weight::Regular, ink(Ink::Sub, 1.0));
        }
        at += d.figures.len().div_ceil(cols) as f32 * 104.0 * k + 12.0 * k;
    }
    let size = 18.0 * k;
    let line_h = 27.0 * k;
    let foot = y + h - pad;
    for line in wrap(fonts, &d.about, size, Weight::Regular, inner) {
        if at > foot - 4.0 * line_h {
            break;
        }
        fonts.draw(pm, x + pad, at, &line, size, Weight::Regular, ink(Ink::Sub, 1.0));
        at += line_h;
    }
    at += 10.0 * k;
    if let Some((text, i)) = &d.effect {
        let dot = 9.0 * k;
        for (n, line) in wrap(fonts, text, 17.0 * k, Weight::Semi, inner - 20.0 * k).iter().take(2).enumerate() {
            if n == 0 {
                fill_round(pm, x + pad, at - dot - 3.0 * k, dot, dot, dot / 2.0, ink(*i, 1.0));
            }
            fonts.draw(pm, x + pad + 20.0 * k, at, line, 17.0 * k, Weight::Semi, ink(*i, 1.0));
            at += 25.0 * k;
        }
    }
    if !d.state.is_empty() {
        for line in wrap(fonts, &d.state, 16.0 * k, Weight::Regular, inner).iter().take(2) {
            fonts.draw(pm, x + pad, at, line, 16.0 * k, Weight::Regular, ink(Ink::Dim, 1.0));
            at += 23.0 * k;
        }
    }
    if let Some((text, i)) = &d.note {
        at += 6.0 * k;
        for line in wrap(fonts, text, 16.0 * k, Weight::Semi, inner).iter().take(3) {
            fonts.draw(pm, x + pad, at, line, 16.0 * k, Weight::Semi, ink(*i, 1.0));
            at += 23.0 * k;
        }
    }
    if !d.file.is_empty() {
        let file = fit(fonts, &d.file, 14.0 * k, Weight::Regular, inner);
        fonts.draw(pm, x + pad, foot, &file, 14.0 * k, Weight::Regular, ink(Ink::Dim, 0.9));
    }
}

fn paint_toast(pm: &mut Pixmap, fonts: &mut Fonts, k: f32, t: &Toast, under_menu: bool) {
    let w = pm.width() as f32;
    let tw = (fonts.width(&t.title, 20.0 * k, Weight::Semi) + 40.0 * k)
        .max(fonts.width(&t.line, 16.0 * k, Weight::Regular))
        .max(t.figures.len() as f32 * 150.0 * k)
        .max(360.0 * k)
        + 64.0 * k;
    let th = 92.0 * k + if t.figures.is_empty() { 0.0 } else { 86.0 * k } + if t.progress.is_some() { 16.0 * k } else { 0.0 };
    let x = (w - tw) / 2.0;
    let y = if under_menu { 160.0 * k } else { 36.0 * k };
    // A soft shadow, then the glass.
    for i in 1..=8 {
        let g = i as f32 * 3.0 * k;
        fill_round(pm, x - g, y - g + 6.0 * k, tw + 2.0 * g, th + 2.0 * g, 24.0 * k + g, [0.0, 0.0, 0.0, 0.035]);
    }
    fill_round(pm, x, y, tw, th, 24.0 * k, [0.05, 0.04, 0.12, 0.82]);
    stroke_round(pm, x, y, tw, th, 24.0 * k, 1.2 * k, [1.0, 1.0, 1.0, 0.18]);
    let pad = 32.0 * k;
    let mut tx = x + pad;
    if let Some(dot) = t.dot {
        let d = 12.0 * k;
        fill_round(pm, tx, y + 42.0 * k - d, d, d, d / 2.0, ink(dot, 1.0));
        tx += d + 12.0 * k;
    }
    fonts.draw(pm, tx, y + 42.0 * k, &t.title, 20.0 * k, Weight::Semi, ink(Ink::Text, 1.0));
    fonts.draw(pm, x + pad, y + 72.0 * k, &t.line, 16.0 * k, Weight::Regular, ink(Ink::Sub, 1.0));
    let mut at = y + 92.0 * k;
    if !t.figures.is_empty() {
        let cw = (tw - 2.0 * pad) / t.figures.len() as f32;
        for (i, (value, label)) in t.figures.iter().enumerate() {
            let fx = x + pad + i as f32 * cw;
            fonts.draw(pm, fx, at + 44.0 * k, value, 44.0 * k, Weight::Light, ink(if i == 0 { Ink::Accent } else { Ink::Text }, 1.0));
            fonts.draw(pm, fx, at + 70.0 * k, label, 14.0 * k, Weight::Regular, ink(Ink::Dim, 1.0));
        }
        at += 86.0 * k;
    }
    if let Some(p) = t.progress {
        let bw = tw - 2.0 * pad;
        fill_round(pm, x + pad, at, bw, 4.0 * k, 2.0 * k, [1.0, 1.0, 1.0, 0.12]);
        let done = bw * p.clamp(0.0, 1.0);
        if done > 1.0
            && let Some(rect) = Rect::from_xywh(x + pad, at, done, 4.0 * k)
        {
            gradient_rect(pm, rect, Point::from_xy(x + pad, 0.0), Point::from_xy(x + pad + bw, 0.0), vec![
                stop(0.0, ink(Ink::Pink, 1.0)),
                stop(1.0, ink(Ink::Accent, 1.0)),
            ]);
        }
    }
}

/// The local time for people ("2026-12-10 21:04") and for a file name
/// ("20261210-210400").
pub(crate) fn local_stamp() -> (String, String) {
    #[cfg(windows)]
    {
        // SAFETY: fills a plain struct.
        let t = unsafe {
            let mut t = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            t
        };
        (
            format!("{:04}-{:02}-{:02} {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute),
            format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond),
        )
    }
    #[cfg(not(windows))]
    (String::new(), String::from("0"))
}

/// The local time as HH:MM.
fn local_clock() -> String {
    #[cfg(windows)]
    {
        // SAFETY: fills a plain struct.
        let t = unsafe {
            let mut t = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            t
        };
        format!("{:02}:{:02}", t.wHour, t.wMinute)
    }
    #[cfg(not(windows))]
    String::new()
}

// ---------------------------------------------------------------- the present's part

pub(crate) use gpu::record;

mod gpu {
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    use super::{OUTPUT, READY, SHOW_FROM, SHOWN, WAKE, toast_time};

    /// The texture the picture is copied into, its size and number.
    struct Drawn {
        texture: ID3D12Resource,
        size: (u32, u32),
        number: u64,
        readable: bool,
    }

    // SAFETY: D3D12 objects are free-threaded.
    unsafe impl Send for Drawn {}

    static DRAWN: Mutex<Option<Drawn>> = Mutex::new(None);

    fn texture(device: &ID3D12Device, width: u32, height: u32) -> Option<ID3D12Resource> {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(width),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
            ..Default::default()
        };
        let mut texture: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a texture.
        let made = unsafe {
            device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut texture)
        };
        if let Err(e) = made {
            tracing::warn!(error = %e, width, height, "menu: no texture for it, not shown");
        }
        texture
    }

    fn barrier(list: &ID3D12GraphicsCommandList, texture: &ID3D12Resource, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES) {
        // SAFETY: an open list; the texture is in `from`.
        unsafe { list.ResourceBarrier(&[crate::host::transition(texture, from, to)]) };
    }

    /// Records into `list` the menu's picture blended over `back` (of
    /// `format`, `width` x `height`): `to` moves `back` into a state (here
    /// the render target's). Returns what the list reads, to be kept until
    /// it has run; `None` if nothing was drawn.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
        to: &mut dyn FnMut(D3D12_RESOURCE_STATES),
    ) -> Option<Vec<ID3D12Resource>> {
        if !SHOWN.load(Ordering::Acquire) {
            return None;
        }
        toast_time();
        let output = (u64::from(width) << 32) | u64::from(height);
        if OUTPUT.swap(output, Ordering::AcqRel) != output {
            WAKE.notify_all();
        }
        let mut keep = Vec::new();
        let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
        let ready = {
            let mut r = READY.lock().unwrap_or_else(|e| e.into_inner());
            match r.as_ref() {
                Some(p) if (p.width, p.height) == (width, height) => r.take(),
                Some(_) => {
                    r.take();
                    None
                }
                None => None,
            }
        };
        if let Some(picture) = ready {
            if drawn.as_ref().is_none_or(|d| d.size != (width, height)) {
                *drawn = texture(&host.device, width, height)
                    .map(|texture| Drawn { texture, size: (width, height), number: 0, readable: false });
            }
            let d = drawn.as_mut()?;
            let pitch = (u64::from(width) * 4).next_multiple_of(u64::from(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT));
            let (buffer, data) = host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(height))?;
            for y in 0..height as usize {
                let row = &picture.pixels[y * width as usize * 4..(y + 1) * width as usize * 4];
                // SAFETY: the mapped buffer holds `pitch` bytes for each row.
                unsafe { std::ptr::copy_nonoverlapping(row.as_ptr(), data.add(y * pitch as usize), row.len()) };
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer the location never releases.
                pResource: unsafe { std::mem::transmute_copy(&buffer) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                            Width: width,
                            Height: height,
                            Depth: 1,
                            RowPitch: pitch as u32,
                        },
                    },
                },
            };
            let into = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(&d.texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            if d.readable {
                barrier(list, &d.texture, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST);
            }
            // SAFETY: an open list; the texture is a copy destination of
            // the footprint's size; the buffer is kept until the list ran.
            unsafe { list.CopyTextureRegion(&into, 0, 0, 0, &from, None) };
            barrier(list, &d.texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
            d.readable = true;
            d.number = picture.number;
            keep.push(buffer);
        }
        let d = drawn
            .as_ref()
            .filter(|d| d.readable && d.size == (width, height) && d.number >= SHOW_FROM.load(Ordering::Acquire))?;
        to(D3D12_RESOURCE_STATE_RENDER_TARGET);
        if crate::planes::record(host, list, back, [width, height], format, &d.texture, DXGI_FORMAT_R8G8B8A8_UNORM, true) {
            keep.push(d.texture.clone());
        }
        (!keep.is_empty()).then_some(keep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws a sample menu and toast to `LARP_MENU_SAMPLE` (a PNG), when set.
    #[test]
    fn paints_a_sample() {
        let Some(path) = std::env::var_os("LARP_MENU_SAMPLE") else { return };
        let mut fonts = Fonts::load();
        let mut items: Vec<Item> = [
            ("Window mode", "borderless", false, false),
            ("HDR10", "on", true, false),
            ("Frame-rate cap", "unlimited", true, false),
            ("Upscaler", "dlss", true, false),
            ("Upscaler mode", "quality", false, false),
            ("DLSS preset", "default (M (Transformer v2))", false, false),
            ("Upscaler sharpening", "default (0.2)", false, false),
            ("Ray Reconstruction", "on", true, false),
            ("Frame generation", "2x", true, false),
            ("Frame generator", "dlss", false, true),
            ("NVIDIA Reflex", "default (on)", false, false),
            ("Texture detail", "default (full)", false, false),
        ]
        .iter()
        .map(|&(l, v, c, f)| Item { label: l.into(), value: v.into(), changed: c, fixed: f, ..Item::default() })
        .collect();
        items[2].choosing = Some((7, 8));
        let tabs = ["Picture", "Lighting & RT", "World", "Textures", "Advanced", "Controls", "Benchmark"];
        let screen = Screen {
            tabs: tabs.iter().map(|t| (*t).to_owned()).collect(),
            tab: 0,
            heading: "Picture & Upscaling".into(),
            sub: "The same settings as the GEN-LARP launcher.".into(),
            items,
            cursor: 2,
            top: 0,
            details: Details {
                title: "Frame-rate cap".into(),
                about: "Frames a second the title aims for: the frame interval it asks for and the least step of its game clock.".into(),
                effect: Some(("Takes effect at once".into(), Ink::Good)),
                state: "This run: 60.".into(),
                note: Some(("Written to settings.ini".into(), Ink::Accent)),
                file: "AppData/Local/GEN-LARP/data/7952987A/settings.ini".into(),
                figures: Vec::new(),
            },
            hints: vec![("A".into(), "Change".into()), ("B".into(), "Close".into()), ("RB".into(), "Next tab".into())],
        };
        let toast = Toast {
            title: "Benchmark  ·  42 s left".into(),
            line: "Recording every frame  ·  71 fps so far".into(),
            dot: Some(Ink::Bad),
            figures: Vec::new(),
            progress: Some(0.3),
        };
        let with_toast = std::env::var_os("LARP_MENU_SAMPLE_TOAST").is_some();
        let pm = paint(&mut fonts, 2560, 1440, Some(&screen), with_toast.then_some(&toast)).unwrap();
        pm.save_png(path).unwrap();
    }
}

#[cfg(test)]
mod bench_sample {
    use super::*;

    /// Draws the benchmark tab with a result to `LARP_MENU_SAMPLE2`, when set.
    #[test]
    fn paints_the_benchmark() {
        let Some(path) = std::env::var_os("LARP_MENU_SAMPLE2") else { return };
        let mut fonts = Fonts::load();
        let screen = Screen {
            tabs: ["Game", "Picture", "Lighting & RT", "World", "Textures", "Advanced", "Controls", "Benchmark"].iter().map(|t| (*t).to_owned()).collect(),
            tab: 7,
            heading: "Benchmark".into(),
            sub: "Simple and quick: play, and see how it runs.".into(),
            items: vec![
                Item { label: "Start benchmark".into(), action: true, ..Item::default() },
                Item { label: "Length".into(), value: "60 s".into(), ..Item::default() },
            ],
            cursor: 0,
            top: 0,
            details: Details {
                title: "Last result".into(),
                about: "4312 frames recorded. Start another run to compare.".into(),
                figures: vec![
                    ("72".into(), "fps".into(), "Average".into()),
                    ("58".into(), "fps".into(), "1% low".into()),
                    ("49".into(), "fps".into(), "0.1% low".into()),
                    ("141".into(), "fps".into(), "Shown (with FG)".into()),
                    ("31".into(), "ms".into(), "Longest frame".into()),
                    ("60".into(), "s".into(), "2026-12-10 03:10".into()),
                ],
                file: "Results: %LOCALAPPDATA%/GEN-LARP/benchmarks".into(),
                ..Details::default()
            },
            hints: vec![("A".into(), "Select".into()), ("B".into(), "Close".into()), ("LB".into(), "RB  Tabs".into())],
        };
        let toast = Toast {
            title: "Benchmark complete".into(),
            line: "Saved to latest.txt".into(),
            dot: Some(Ink::Good),
            figures: vec![("72".into(), "average fps".into()), ("58".into(), "1% low".into()), ("49".into(), "0.1% low".into()), ("141".into(), "shown fps (with FG)".into())],
            progress: None,
        };
        paint(&mut fonts, 2560, 1440, Some(&screen), None).unwrap().save_png(&path).unwrap();
        let mut p3 = std::path::PathBuf::from(&path);
        p3.set_extension("toast.png");
        paint(&mut fonts, 2560, 1440, None, Some(&toast)).unwrap().save_png(p3).unwrap();
    }
}
