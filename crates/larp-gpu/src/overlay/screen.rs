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
pub const ROWS: usize = 7;

#[derive(Default)]
struct Want {
    number: u64,
    menu: Option<Screen>,
    toast: Option<Toast>,
    /// The layer's panels: the performance panel in the corner, a
    /// progress panel at the top.
    corner: Option<super::Panel>,
    top: Option<super::Panel>,
}

impl Want {
    fn any(&self) -> bool {
        self.menu.is_some() || self.toast.is_some() || self.corner.is_some() || self.top.is_some()
    }
}

static WANT: Mutex<Want> = Mutex::new(Want { number: 0, menu: None, toast: None, corner: None, top: None });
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
    let now = w.any();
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

/// Shows `panel` in the top left corner (the performance panel).
pub(crate) fn show_corner(panel: super::Panel) {
    change(|w| w.corner = Some(panel));
}

/// Shows no panel in the corner.
pub(crate) fn hide_corner() {
    change(|w| w.corner = None);
}

/// Shows `panel` in the middle of the top (progress).
pub(crate) fn show_top(panel: super::Panel) {
    change(|w| w.top = Some(panel));
}

/// Shows no panel at the top.
pub(crate) fn hide_top() {
    change(|w| w.top = None);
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

/// What moves between pictures: the highlight's row (from the first row
/// shown) and the preview panel's share (0 the whole menu, 1 the side
/// panel of a value being chosen).
#[derive(Clone, Copy, Debug)]
struct Anim {
    row: f32,
    panel: f32,
}

impl Anim {
    const REST: Anim = Anim { row: f32::NAN, panel: 0.0 };
}

fn targets(menu: Option<&Screen>) -> (f32, f32, (usize, usize)) {
    match menu {
        Some(m) => {
            let preview = m.items.get(m.cursor).is_some_and(|i| i.choosing.is_some());
            ((m.cursor.saturating_sub(m.top)) as f32, if preview { 1.0 } else { 0.0 }, (m.tab, m.top))
        }
        None => (0.0, 0.0, (usize::MAX, 0)),
    }
}

fn paint_loop() {
    let mut last: (u64, u64) = (0, 0);
    let mut fonts: Option<Fonts> = None;
    let mut anim = Anim::REST;
    let mut place = (usize::MAX, 0);
    let mut moving = false;
    let mut then = std::time::Instant::now();
    loop {
        let started = std::time::Instant::now();
        let (number, menu, toast, corner, top) = {
            let mut w = WANT.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let output = OUTPUT.load(Ordering::Acquire);
                let any = w.any();
                if any && output != 0 && ((w.number, output) != last || moving) {
                    break;
                }
                if !any {
                    moving = false;
                }
                w = WAKE.wait_timeout(w, Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
            }
            (w.number, w.menu.clone(), w.toast.clone(), w.corner.clone(), w.top.clone())
        };
        let output = OUTPUT.load(Ordering::Acquire);
        last = (number, output);
        let (width, height) = ((output >> 32) as u32, output as u32);
        // Step the motion: eased, about a tenth of a second.
        let (row, panel, at) = targets(menu.as_ref());
        let dt = then.elapsed().as_secs_f32().min(0.05);
        then = std::time::Instant::now();
        if menu.is_none() {
            anim = Anim::REST;
        }
        if at != place || anim.row.is_nan() || !moving && (anim.row - row).abs() > 3.0 {
            anim.row = row;
        }
        place = at;
        let ease = |now: &mut f32, to: f32, rate: f32| {
            *now += (to - *now) * (dt * rate).min(1.0);
            if (to - *now).abs() < 0.01 {
                *now = to;
            }
        };
        ease(&mut anim.row, row, 22.0);
        ease(&mut anim.panel, panel, 14.0);
        moving = anim.row != row || anim.panel != panel;
        let fonts = fonts.get_or_insert_with(Fonts::load);
        let Some(mut pixmap) = paint(fonts, width, height, menu.as_ref(), toast.as_ref(), anim) else { continue };
        // The panels, under the menu's veil: not while it shows.
        if menu.is_none() {
            let k = (height as f32 / 1080.0).min(width as f32 / 1920.0).max(0.4);
            if let Some(p) = &corner {
                paint_panel(&mut pixmap, fonts, k, p, false);
            }
            if let Some(p) = &top {
                paint_progress(&mut pixmap, fonts, k, p);
            }
        }
        *READY.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Ready { number, width, height, pixels: pixmap.take() });
        if moving {
            // About 60 pictures a second while something moves.
            let frame = Duration::from_millis(16);
            if let Some(rest) = frame.checked_sub(started.elapsed()) {
                std::thread::sleep(rest);
            }
        }
    }
}

// ---------------------------------------------------------------- text

struct Fonts {
    light: Option<fontdue::Font>,
    regular: Option<fontdue::Font>,
    semi: Option<fontdue::Font>,
    glyphs: HashMap<(u8, char, u32), (fontdue::Metrics, Vec<u8>)>,
    /// The menu's veil for one size, premultiplied RGBA: made once.
    veil: Option<(u32, u32, Vec<u8>)>,
    /// The side panel's veil, likewise.
    side: Option<(u32, u32, Vec<u8>)>,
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
        let fonts = Fonts { light: font("segoeuil.ttf"), semi: font("seguisb.ttf"), regular, glyphs: HashMap::new(), veil: None, side: None };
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
        let (light, regular, semi, glyphs) = (&self.light, &self.regular, &self.semi, &mut self.glyphs);
        let pick = match w {
            Weight::Light => light.as_ref().map(|f| (f, 0u8)),
            Weight::Regular => None,
            Weight::Semi => semi.as_ref().map(|f| (f, 2u8)),
        };
        let Some((font, id)) = pick.or_else(|| regular.as_ref().map(|f| (f, 1u8))) else { return 0.0 };
        if glyphs.len() > 4096 {
            glyphs.clear();
        }
        let mut pen = x;
        let mut prev = None;
        for c in s.chars() {
            if let Some(p) = prev {
                pen += font.horizontal_kern(p, c, size).unwrap_or(0.0);
            }
            let (metrics, bitmap) = glyphs.entry((id, c, size.to_bits())).or_insert_with(|| font.rasterize(c, size));
            let gx = (pen + metrics.xmin as f32).round() as i32;
            let gy = (y - metrics.height as f32 - metrics.ymin as f32).round() as i32;
            blit(pm, gx, gy, metrics.width, metrics.height, bitmap, rgba);
            pen += metrics.advance_width;
            prev = Some(c);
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

fn paint(fonts: &mut Fonts, width: u32, height: u32, menu: Option<&Screen>, toast: Option<&Toast>, anim: Anim) -> Option<Pixmap> {
    let mut pm = Pixmap::new(width, height)?;
    let k = (height as f32 / 1080.0).min(width as f32 / 1920.0).max(0.4);
    if let Some(menu) = menu {
        if anim.panel > 0.0 {
            paint_preview(&mut pm, fonts, k, menu, anim.panel);
        } else {
            paint_menu(&mut pm, fonts, k, menu, anim.row);
        }
    }
    if let Some(toast) = toast {
        paint_toast(&mut pm, fonts, k, toast, menu.is_some());
    }
    Some(pm)
}

/// The menu's veil: darkest behind the list, the game showing through on
/// the right, darker at the top and bottom, a faint pink glow low on the
/// left and cyan high on the right. Premultiplied RGBA.
fn veil(width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as f32, height as f32);
    let night = [0.02f32, 0.015, 0.06];
    let mut out = vec![0u8; width as usize * height as usize * 4];
    let over = |rgb: [f32; 3], a: f32, px: &mut [f32; 4]| {
        for i in 0..3 {
            px[i] = rgb[i] * a + px[i] * (1.0 - a);
        }
        px[3] = a + px[3] * (1.0 - a);
    };
    for y in 0..height as usize {
        let fy = y as f32 / h;
        // Clear at the top (the game shows), dark under the sheet.
        let sheet = ((fy - 0.20) / 0.16).clamp(0.0, 1.0);
        let sheet = sheet * sheet * (3.0 - 2.0 * sheet);
        for x in 0..width as usize {
            let fx = x as f32 / w;
            let across = sheet * if fx < 0.55 { 0.88 - 0.10 * fx / 0.55 } else { 0.78 - 0.12 * (fx - 0.55) / 0.45 };
            let mut px = [0.0f32; 4];
            over(night, across, &mut px);
            // Glows: by distance from their corners.
            let pink = (1.0 - ((fx / 0.45).powi(2) + ((1.0 - fy) / 0.45).powi(2)).sqrt()).max(0.0) * 0.10 * sheet;
            let cyan = (1.0 - (((1.0 - fx) / 0.40).powi(2) + ((1.0 - fy) / 0.40).powi(2)).sqrt()).max(0.0) * 0.08 * sheet;
            over([1.0, 0.31, 0.64], pink, &mut px);
            over([0.31, 0.85, 1.0], cyan, &mut px);
            let i = (y * width as usize + x) * 4;
            for c in 0..4 {
                out[i + c] = (px[c] * 255.0).round() as u8;
            }
        }
    }
    out
}

/// The side panel's veil: dark on the left, clear from 45% of the width,
/// so the game shows what a value does. Premultiplied RGBA.
fn side_veil(width: u32, height: u32) -> Vec<u8> {
    let w = width as f32;
    let mut row = vec![0u8; width as usize * 4];
    for x in 0..width as usize {
        let f = x as f32 / (w * 0.45);
        let a = if f >= 1.0 { 0.0 } else { 0.90 * (1.0 - f * f * (3.0 - 2.0 * f)) };
        let px = [0.02 * a, 0.015 * a, 0.06 * a, a];
        for c in 0..4 {
            row[x * 4 + c] = (px[c] * 255.0).round() as u8;
        }
    }
    row.repeat(height as usize)
}

/// While a value is chosen: a side panel on the left with the option and
/// its value, the game clear beside it to show what the value does.
/// `t` is how far the panel has slid in.
fn paint_preview(pm: &mut Pixmap, fonts: &mut Fonts, k: f32, s: &Screen, t: f32) {
    let (pw, ph) = (pm.width(), pm.height());
    if fonts.side.as_ref().is_none_or(|v| (v.0, v.1) != (pw, ph)) {
        fonts.side = Some((pw, ph, side_veil(pw, ph)));
    }
    if let Some((_, _, v)) = &fonts.side {
        pm.data_mut().copy_from_slice(v);
    }
    let (w, h) = (pw as f32, ph as f32);
    let eased = 1.0 - (1.0 - t).powi(3);
    let panel_w = (w * 0.30).max(460.0 * k);
    let x = 88.0 * k - (1.0 - eased) * (panel_w + 120.0 * k);
    let Some(item) = s.items.get(s.cursor) else { return };
    let live = matches!(s.details.effect, Some((_, Ink::Good)));

    let bw = fonts.draw(pm, x, 64.0 * k, "GEN-LARP", 22.0 * k, Weight::Semi, ink(Ink::Text, 1.0));
    if let Some(r) = Rect::from_xywh(x, 74.0 * k, bw, 3.0 * k) {
        gradient_rect(pm, r, Point::from_xy(x, 0.0), Point::from_xy(x + bw, 0.0), vec![stop(0.0, ink(Ink::Pink, 1.0)), stop(1.0, ink(Ink::Accent, 1.0))]);
    }
    fonts.draw(pm, x + bw + 14.0 * k, 64.0 * k, &s.heading, 22.0 * k, Weight::Light, ink(Ink::Sub, 1.0));

    // A pill on the right, over the game: live or not.
    let (pill, pill_ink) = if live { ("LIVE PREVIEW", Ink::Good) } else { ("APPLIES WHEN SET", Ink::Warn) };
    let size = 15.0 * k;
    let tw = fonts.width(pill, size, Weight::Semi);
    let pwid = tw + 56.0 * k;
    let px = w - 88.0 * k - pwid;
    fill_round(pm, px, 40.0 * k, pwid, 40.0 * k, 20.0 * k, [0.02, 0.015, 0.06, 0.7]);
    stroke_round(pm, px, 40.0 * k, pwid, 40.0 * k, 20.0 * k, 1.2 * k, ink(pill_ink, 0.6));
    fill_round(pm, px + 18.0 * k, 56.0 * k, 9.0 * k, 9.0 * k, 4.5 * k, ink(pill_ink, 1.0));
    fonts.draw(pm, px + 36.0 * k, 60.0 * k + size * 0.36 - 6.0 * k, pill, size, Weight::Semi, ink(Ink::Text, 1.0));

    // The option's name.
    let mut at = 250.0 * k;
    for line in wrap(fonts, &item.label, 40.0 * k, Weight::Light, panel_w).iter().take(2) {
        fonts.draw(pm, x, at, line, 40.0 * k, Weight::Light, ink(Ink::Text, 1.0));
        at += 50.0 * k;
    }
    // The value, between arrows, in a glass box.
    at += 10.0 * k;
    let box_h = 96.0 * k;
    glow(pm, x, at, panel_w, box_h, 20.0 * k, k);
    fill_round(pm, x, at, panel_w, box_h, 20.0 * k, [1.0, 1.0, 1.0, 0.12]);
    stroke_round(pm, x, at, panel_w, box_h, 20.0 * k, 2.0 * k, [1.0, 1.0, 1.0, 0.95]);
    let mid = at + box_h / 2.0;
    let arrow = 34.0 * k;
    fonts.draw(pm, x + 22.0 * k, mid + arrow * 0.36, "‹", arrow, Weight::Light, ink(Ink::Text, 0.9));
    let aw = fonts.width("›", arrow, Weight::Light);
    fonts.draw(pm, x + panel_w - 22.0 * k - aw, mid + arrow * 0.36, "›", arrow, Weight::Light, ink(Ink::Text, 0.9));
    let vs = 30.0 * k;
    let value = fit(fonts, &item.value, vs, Weight::Semi, panel_w - 120.0 * k);
    let vw = fonts.width(&value, vs, Weight::Semi);
    fonts.draw(pm, x + (panel_w - vw) / 2.0, mid + vs * 0.30, &value, vs, Weight::Semi, ink(Ink::Accent, 1.0));
    at += box_h + 18.0 * k;
    if let Some((i, n)) = item.choosing.filter(|c| c.1 > 1 && c.1 <= 24) {
        let dot = 8.0 * k;
        let gap = 8.0 * k;
        let total = n as f32 * dot + (n - 1) as f32 * gap;
        let mut dx = x + (panel_w - total) / 2.0;
        for d in 0..n {
            let wide = if d == i { dot * 2.6 } else { dot };
            if d == i {
                dx -= (wide - dot) / 2.0;
            }
            fill_round(pm, dx, at, wide, dot, dot / 2.0, ink(Ink::Accent, if d == i { 1.0 } else { 0.3 }));
            dx += wide + gap - if d == i { (wide - dot) / 2.0 } else { 0.0 };
        }
        at += dot + 26.0 * k;
    } else {
        at += 12.0 * k;
    }
    // When it takes effect, then what it does.
    if let Some((text, i)) = &s.details.effect {
        let dot = 9.0 * k;
        for (n, line) in wrap(fonts, text, 17.0 * k, Weight::Semi, panel_w - 20.0 * k).iter().take(2).enumerate() {
            if n == 0 {
                fill_round(pm, x, at - dot - 3.0 * k, dot, dot, dot / 2.0, ink(*i, 1.0));
            }
            fonts.draw(pm, x + 20.0 * k, at, line, 17.0 * k, Weight::Semi, ink(*i, 1.0));
            at += 25.0 * k;
        }
        at += 12.0 * k;
    }
    for line in wrap(fonts, &s.details.about, 18.0 * k, Weight::Regular, panel_w).iter().take(8) {
        fonts.draw(pm, x, at, line, 18.0 * k, Weight::Regular, ink(Ink::Sub, 1.0));
        at += 27.0 * k;
    }
    if let Some((text, i)) = &s.details.note {
        at += 10.0 * k;
        for line in wrap(fonts, text, 16.0 * k, Weight::Semi, panel_w).iter().take(3) {
            fonts.draw(pm, x, at, line, 16.0 * k, Weight::Semi, ink(*i, 1.0));
            at += 23.0 * k;
        }
    }
    // The hints, at the bottom left.
    let hy = h - 56.0 * k;
    let mut hx = x;
    for (glyph, words) in &s.hints {
        let bw = button(pm, fonts, hx, hy, glyph, k, 0.9);
        hx += bw + 10.0 * k;
        hx += fonts.draw(pm, hx, hy + 17.0 * k * 0.36, words, 17.0 * k, Weight::Regular, ink(Ink::Sub, 1.0)) + 30.0 * k;
    }
}

fn paint_menu(pm: &mut Pixmap, fonts: &mut Fonts, k: f32, s: &Screen, row: f32) {
    let (pw, ph) = (pm.width(), pm.height());
    if fonts.veil.as_ref().is_none_or(|v| (v.0, v.1) != (pw, ph)) {
        fonts.veil = Some((pw, ph, veil(pw, ph)));
    }
    if let Some((_, _, v)) = &fonts.veil {
        pm.data_mut().copy_from_slice(v);
    }
    let (w, h) = (pm.width() as f32, pm.height() as f32);
    // A sheet at the bottom: the top of the screen keeps the game. The
    // layout's figures are from a 1080-high screen; `oy` moves them down so
    // the list ends just above the hints.
    let oy = ((h / k - 96.0 - (308.0 + ROWS as f32 * 56.0)).max(0.0)) * k;
    let left = 88.0 * k;
    let right = w - 88.0 * k;

    // The brand, with its pink-to-cyan line.
    let bw = fonts.draw(pm, left, oy + 64.0 * k, "GEN-LARP", 22.0 * k, Weight::Semi, ink(Ink::Text, 1.0));
    if let Some(r) = Rect::from_xywh(left, oy + 74.0 * k, bw, 3.0 * k) {
        gradient_rect(pm, r, Point::from_xy(left, 0.0), Point::from_xy(left + bw, 0.0), vec![
            stop(0.0, ink(Ink::Pink, 1.0)),
            stop(1.0, ink(Ink::Accent, 1.0)),
        ]);
    }
    fonts.draw(pm, left + bw + 14.0 * k, oy + 64.0 * k, "Settings", 22.0 * k, Weight::Light, ink(Ink::Sub, 1.0));
    // The clock.
    let clock = local_clock();
    let cw = fonts.width(&clock, 24.0 * k, Weight::Light);
    fonts.draw(pm, right - cw, oy + 64.0 * k, &clock, 24.0 * k, Weight::Light, ink(Ink::Text, 1.0));

    // The tabs: the chosen one a white pill.
    let ty = oy + 128.0 * k;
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
    fonts.draw(pm, left, oy + 236.0 * k, &s.heading, 46.0 * k, Weight::Light, ink(Ink::Text, 1.0));
    fonts.draw(pm, left, oy + 272.0 * k, &s.sub, 18.0 * k, Weight::Regular, ink(Ink::Dim, 1.0));

    // The list.
    let list_x = left;
    let list_w = (w * 0.56 - left).max(400.0 * k);
    let row_h = 56.0 * k;
    let list_y = oy + 308.0 * k;
    // The highlight, sliding to its row.
    if s.items.get(s.cursor).is_some() {
        let row = if row.is_nan() { s.cursor.saturating_sub(s.top) as f32 } else { row };
        let y = list_y + row * row_h + 3.0 * k;
        let hh = row_h - 6.0 * k;
        glow(pm, list_x, y, list_w, hh, 14.0 * k, k);
        fill_round(pm, list_x, y, list_w, hh, 14.0 * k, [1.0, 1.0, 1.0, 0.13]);
        stroke_round(pm, list_x, y, list_w, hh, 14.0 * k, 2.0 * k, [1.0, 1.0, 1.0, 0.95]);
    }
    for slot in 0..ROWS {
        let i = s.top + slot;
        let Some(item) = s.items.get(i) else { break };
        let y = list_y + slot as f32 * row_h;
        let mid = y + row_h / 2.0;
        let focused = i == s.cursor;
        let inner = (list_x, y + 3.0 * k, list_w, row_h - 6.0 * k);
        if !focused && slot % 2 == 0 {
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
    fonts.draw(pm, list_x + list_w - cw, oy + 272.0 * k, &count, 15.0 * k, Weight::Regular, ink(Ink::Dim, 1.0));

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
    // A sheen down from the top edge.
    if let (Some(path), Some(shader)) = (
        rounded(x, y, w, h, r),
        LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x, y + h * 0.5),
            vec![stop(0.0, [1.0, 1.0, 1.0, 0.08]), stop(1.0, [1.0, 1.0, 1.0, 0.0])],
            SpreadMode::Pad,
            Transform::identity(),
        ),
    ) {
        let paint = Paint { shader, anti_alias: true, ..Paint::default() };
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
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
    let y = if under_menu { 36.0 * k } else { pm.height() as f32 - th - 56.0 * k };
    // A soft shadow, then the glass.
    for i in 1..=8 {
        let g = i as f32 * 3.0 * k;
        fill_round(pm, x - g, y - g + 6.0 * k, tw + 2.0 * g, th + 2.0 * g, 24.0 * k + g, [0.0, 0.0, 0.0, 0.035]);
    }
    fill_round(pm, x, y, tw, th, 24.0 * k, [0.05, 0.04, 0.12, 0.82]);
    stroke_round(pm, x, y, tw, th, 24.0 * k, 1.2 * k, [1.0, 1.0, 1.0, 0.18]);
    // The launcher's pink-to-cyan line, short, at the card's top inside.
    if let Some(r) = Rect::from_xywh(x + 32.0 * k, y + 14.0 * k, 48.0 * k, 3.0 * k) {
        gradient_rect(pm, r, Point::from_xy(x + 32.0 * k, 0.0), Point::from_xy(x + 80.0 * k, 0.0), vec![
            stop(0.0, ink(Ink::Pink, 1.0)),
            stop(1.0, ink(Ink::Accent, 1.0)),
        ]);
    }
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


// ---------------------------------------------------------------- panels (performance, progress)

/// The colour of a panel's tone.
fn tone_ink(t: super::Tone) -> [f32; 4] {
    use super::Tone;
    let rgb = |c: [u8; 3]| [f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0, 1.0];
    match t {
        Tone::Heading => ink(Ink::Text, 1.0),
        Tone::Text => ink(Ink::Sub, 1.0),
        Tone::Dim => ink(Ink::Dim, 1.0),
        Tone::Value => ink(Ink::Text, 1.0),
        Tone::Fixed => ink(Ink::Warn, 1.0),
        Tone::Now => ink(Ink::Good, 1.0),
        Tone::Later => ink(Ink::Warn, 1.0),
        Tone::Rgb(c) => rgb(c),
    }
}

fn band_height(band: &super::Band, k: f32) -> f32 {
    use super::Band;
    match band {
        Band::Plain | Band::Selected => 22.0 * k,
        Band::Title => 30.0 * k,
        Band::Head => 48.0 * k,
        Band::Rule => 10.0 * k,
        Band::Bars(_) => 46.0 * k,
        Band::Meter { thick, .. } => (f32::from(*thick) + 7.0) * k,
    }
}

/// Draws one of the layer's panels as a glass card: at the top left
/// (`top` false) or the middle of the top.
/// The shader progress (the top panel: its first row's title and count,
/// its meter's fill) as a card in the launcher's look, at the top middle.
fn paint_progress(pm: &mut Pixmap, fonts: &mut Fonts, k: f32, panel: &super::Panel) {
    use super::Band;
    let title = panel.rows.first().and_then(|r| r.spans.first()).map_or("Preparing shaders", |s| s.text.as_str());
    let count = panel.rows.first().and_then(|r| r.spans.get(1)).map_or("", |s| s.text.as_str());
    let fill = panel
        .rows
        .iter()
        .find_map(|r| match &r.band {
            Band::Meter { parts, .. } => parts.first().map(|p| f32::from(p.0) / f32::from(u16::MAX)),
            _ => None,
        })
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let w = pm.width() as f32;
    let (cw, ch) = (560.0 * k, 132.0 * k);
    let x = (w - cw) / 2.0;
    let y = 32.0 * k;
    for i in 1..=8 {
        let g = i as f32 * 3.0 * k;
        fill_round(pm, x - g, y - g + 6.0 * k, cw + 2.0 * g, ch + 2.0 * g, 24.0 * k + g, [0.0, 0.0, 0.0, 0.035]);
    }
    fill_round(pm, x, y, cw, ch, 24.0 * k, [0.05, 0.04, 0.12, 0.84]);
    stroke_round(pm, x, y, cw, ch, 24.0 * k, 1.2 * k, [1.0, 1.0, 1.0, 0.18]);
    let pad = 32.0 * k;
    if let Some(r) = Rect::from_xywh(x + pad, y + 14.0 * k, 48.0 * k, 3.0 * k) {
        gradient_rect(pm, r, Point::from_xy(x + pad, 0.0), Point::from_xy(x + pad + 48.0 * k, 0.0), vec![
            stop(0.0, ink(Ink::Pink, 1.0)),
            stop(1.0, ink(Ink::Accent, 1.0)),
        ]);
    }
    fonts.draw(pm, x + pad, y + 50.0 * k, title, 20.0 * k, Weight::Semi, ink(Ink::Text, 1.0));
    let line = if count.is_empty() { "Built once, then kept for every start".to_owned() } else { format!("{count}  ·  built once, then kept") };
    fonts.draw(pm, x + pad, y + 78.0 * k, &line, 15.0 * k, Weight::Regular, ink(Ink::Sub, 1.0));
    let pct = format!("{:.0}%", fill * 100.0);
    let pw = fonts.width(&pct, 40.0 * k, Weight::Light);
    fonts.draw(pm, x + cw - pad - pw, y + 66.0 * k, &pct, 40.0 * k, Weight::Light, ink(Ink::Accent, 1.0));
    let bw = cw - 2.0 * pad;
    let by = y + ch - 30.0 * k;
    fill_round(pm, x + pad, by, bw, 6.0 * k, 3.0 * k, [1.0, 1.0, 1.0, 0.12]);
    let done = bw * fill;
    if done > 1.0
        && let Some(r) = Rect::from_xywh(x + pad, by, done, 6.0 * k)
    {
        gradient_rect(pm, r, Point::from_xy(x + pad, 0.0), Point::from_xy(x + pad + bw, 0.0), vec![
            stop(0.0, ink(Ink::Pink, 1.0)),
            stop(1.0, ink(Ink::Accent, 1.0)),
        ]);
    }
}

fn paint_panel(pm: &mut Pixmap, fonts: &mut Fonts, k: f32, panel: &super::Panel, top: bool) {
    use super::Band;
    let size = 15.0 * k;
    let cw = fonts.width("0", size, Weight::Regular) * 1.08;
    let pad = 18.0 * k;
    let inner = f32::from(panel.columns) * cw;
    let w = inner + 2.0 * pad;
    let h: f32 = panel.rows.iter().map(|r| band_height(&r.band, k)).sum::<f32>() + 2.0 * pad + 4.0 * k;
    let x = if top { (pm.width() as f32 - w) / 2.0 } else { 24.0 * k };
    let y = 24.0 * k;
    for i in 1..=6 {
        let g = i as f32 * 2.5 * k;
        fill_round(pm, x - g, y - g + 4.0 * k, w + 2.0 * g, h + 2.0 * g, 18.0 * k + g, [0.0, 0.0, 0.0, 0.03]);
    }
    fill_round(pm, x, y, w, h, 18.0 * k, [0.03, 0.025, 0.09, 0.72]);
    stroke_round(pm, x, y, w, h, 18.0 * k, 1.2 * k, [1.0, 1.0, 1.0, 0.14]);
    let left = x + pad;
    let right = left + inner;
    let mut at = y + pad - 2.0 * k;
    for row in &panel.rows {
        let rh = band_height(&row.band, k);
        match &row.band {
            Band::Rule => {
                fill_round(pm, left, at + rh / 2.0, inner, 1.0 * k, 0.5 * k, [1.0, 1.0, 1.0, 0.12]);
            }
            Band::Bars(bars) => {
                let n = bars.len().max(1) as f32;
                let bw = inner / n;
                let base = at + rh - 6.0 * k;
                let full = rh - 10.0 * k;
                for (i, &(height, tone)) in bars.iter().enumerate() {
                    let bh = (f32::from(height) / 255.0 * full).max(1.5 * k);
                    let c = if tone == super::Tone::Fixed { ink(Ink::Pink, 1.0) } else { ink(Ink::Accent, 0.85) };
                    fill_round(pm, left + i as f32 * bw, base - bh, (bw - 1.0 * k).max(1.0), bh, (bw / 2.0).min(1.5 * k), c);
                }
            }
            Band::Meter { parts, mark, thick } => {
                let th = f32::from(*thick) * k;
                let ty = at + 2.0 * k;
                fill_round(pm, left, ty, inner, th, th / 2.0, [1.0, 1.0, 1.0, 0.10]);
                let mut px = left;
                for &(share, c) in parts {
                    let pw = inner * f32::from(share) / 65535.0;
                    if pw > 0.5 {
                        let rgba = [f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0, 1.0];
                        fill_round(pm, px, ty, pw, th, (th / 2.0).min(pw / 2.0), rgba);
                    }
                    px += pw;
                }
                if let Some(m) = mark {
                    let mx = left + inner * f32::from(*m) / 65535.0;
                    fill_round(pm, mx - 1.0 * k, ty - 2.0 * k, 2.0 * k, th + 4.0 * k, 1.0 * k, [1.0, 1.0, 1.0, 0.9]);
                }
            }
            band => {
                if *band == Band::Selected {
                    fill_round(pm, left - 6.0 * k, at, inner + 12.0 * k, rh, 6.0 * k, [1.0, 1.0, 1.0, 0.12]);
                }
                let head = *band == Band::Head;
                let base = at + rh * 0.5 + size * 0.36;
                let mut after_big: Option<f32> = None;
                for (n, span) in row.spans.iter().enumerate() {
                    let chars = span.text.chars().count() as u16;
                    let big = head && n == 0;
                    let (sz, wt) = if big { (40.0 * k, Weight::Light) } else if *band == Band::Title || span.tone == super::Tone::Heading { (size, Weight::Semi) } else { (size, Weight::Regular) };
                    let c = if big { ink(Ink::Text, 1.0) } else { tone_ink(span.tone) };
                    let by = if big { at + rh * 0.5 + 40.0 * k * 0.36 } else { base };
                    let ends_right = span.column + chars >= panel.columns;
                    let tx = if ends_right && !big {
                        right - fonts.width(&span.text, sz, wt)
                    } else if head && n > 0 && !ends_right {
                        // After the big figure, by its own width.
                        let x0 = after_big.unwrap_or(left);
                        x0 + 8.0 * k
                    } else {
                        left + f32::from(span.column) * cw
                    };
                    let drawn = fonts.draw(pm, tx, by, &span.text, sz, wt, c);
                    if head {
                        after_big = Some(tx + drawn);
                    }
                }
            }
        }
        at += rh;
    }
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
        paint(&mut fonts, 2560, 1440, Some(&screen), None, Anim::REST).unwrap();
        let t = std::time::Instant::now();
        for _ in 0..10 {
            paint(&mut fonts, 2560, 1440, Some(&screen), None, Anim::REST).unwrap();
        }
        println!("PAINT {:?} each", t.elapsed() / 10);
        let pm = paint(&mut fonts, 2560, 1440, Some(&screen), with_toast.then_some(&toast), Anim::REST).unwrap();
        pm.save_png(&path).unwrap();
        let mut p2 = std::path::PathBuf::from(&path);
        p2.set_extension("preview.png");
        paint(&mut fonts, 2560, 1440, Some(&screen), None, Anim { row: 2.0, panel: 1.0 }).unwrap().save_png(p2).unwrap();
        // The performance panel and a progress panel.
        use super::super::{Band, Panel, Row, Span, Tone};
        let sp = |column: u16, text: &str, tone: Tone| Span { column, text: text.into(), tone };
        let line = |l: &str, v: &str, t: Tone| Row { band: Band::Plain, spans: vec![sp(0, l, Tone::Dim), sp(30 - v.chars().count() as u16, v, t)] };
        let mut rows = vec![
            Row { band: Band::Head, spans: vec![sp(0, "72", Tone::Heading), sp(5, "(141)", Tone::Rgb([0x4a, 0xde, 0x80])), sp(11, "fps", Tone::Dim), sp(23, "13.9 ms", Tone::Value)] },
            Row { band: Band::Bars((0..120).map(|i| (((i * 37) % 90 + 60) as u8, if i % 41 == 0 { Tone::Fixed } else { Tone::Value })).collect()), spans: vec![] },
        ];
        rows.push(line("1% low", " 58 fps   17.2 ms", Tone::Value));
        rows.push(line("0.1% low", " 49 fps   20.4 ms", Tone::Value));
        rows.push(line("GPU", "96%  0 MB/frame", Tone::Value));
        rows.push(line("CPU", "41%  PC 55%", Tone::Value));
        rows.push(line("VRAM", "9.4 / 10.3 / 11.0 GB", Tone::Value));
        rows.push(Row { band: Band::Meter { parts: vec![(20000, [0xf9, 0x73, 0x16]), (15000, [0x38, 0xbd, 0xf8]), (9000, [0xc0, 0x84, 0xfc])], mark: Some(60000), thick: 4 }, spans: vec![] });
        rows.push(line("pipelines", "4753", Tone::Value));
        let perf = Panel { columns: 30, rows };
        let progress = Panel { columns: 40, rows: vec![
            Row { band: Band::Plain, spans: vec![sp(0, "Preparing shaders", Tone::Text), sp(25, "65770 / 100191", Tone::Value)] },
            Row { band: Band::Meter { parts: vec![(42000, [0xff, 0x4f, 0xa3])], mark: None, thick: 4 }, spans: vec![] },
        ] };
        let mut hud = Pixmap::new(2560, 1440).unwrap();
        paint_panel(&mut hud, &mut fonts, 1440.0 / 1080.0, &perf, false);
        paint_progress(&mut hud, &mut fonts, 1440.0 / 1080.0, &progress);
        paint_toast(&mut hud, &mut fonts, 1440.0 / 1080.0, &Toast { title: "GEN-LARP".into(), line: "F10 menu  ·  Alt+F10 quit".into(), dot: Some(Ink::Pink), ..Toast::default() }, false);
        let mut p4 = std::path::PathBuf::from(&path);
        p4.set_extension("hud.png");
        hud.save_png(p4).unwrap();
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
                file: "Results: GEN-LARP\\USERDATA\\benchmarks".into(),
                ..Details::default()
            },
            hints: vec![("A".into(), "Select".into()), ("B".into(), "Close".into()), ("LB".into(), "RB  Tabs".into())],
        };
        let toast = Toast {
            title: "Steady 30 FPS".into(),
            line: "Saved to latest.txt".into(),
            dot: Some(Ink::Good),
            figures: vec![("30".into(), "FPS average".into()), ("29".into(), "1% low".into()), ("41 ms".into(), "longest frame".into())],
            progress: None,
        };
        paint(&mut fonts, 2560, 1440, Some(&screen), None, Anim::REST).unwrap().save_png(&path).unwrap();
        let mut p3 = std::path::PathBuf::from(&path);
        p3.set_extension("toast.png");
        paint(&mut fonts, 2560, 1440, None, Some(&toast), Anim::REST).unwrap().save_png(p3).unwrap();
    }
}
