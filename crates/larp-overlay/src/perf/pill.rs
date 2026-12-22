//! GEN-LARP's performance line: one dark pill, the figures side by side.

use super::PerfView;
use super::layout::gb;
use crate::text::{Face, TextStyle, baseline, measure};
use crate::{Canvas, Picture, Point, Rect, Rgb, Size, Theme};

const LABEL: TextStyle = TextStyle::new(Face::SemiBold, 14.0);
const VALUE: TextStyle = TextStyle::new(Face::SemiBold, 17.0);
const UNIT: TextStyle = TextStyle::new(Face::Regular, 12.0);
/// A figure with no label is a detail of the one before: smaller, close to it.
const DETAIL: TextStyle = TextStyle::new(Face::Regular, 14.0);
const HEIGHT: f32 = 38.0;
const PAD: f32 = 20.0;
/// Between two figures, and inside one.
const GAP: f32 = 20.0;
const CLOSE: f32 = 8.0;
const INNER: f32 = 7.0;

struct Part {
    label: &'static str,
    value: String,
    unit: &'static str,
    warn: bool,
    /// The widest the value gets, so the pill keeps its size as it changes.
    room: &'static str,
}

impl Part {
    fn style(&self) -> TextStyle {
        if self.label.is_empty() { DETAIL } else { VALUE }
    }

    fn value_width(&self) -> f32 {
        measure(&self.value, self.style()).max(measure(self.room, self.style()))
    }

    /// The space before it.
    fn before(&self) -> f32 {
        if self.label.is_empty() { CLOSE } else { GAP }
    }

    fn width(&self) -> f32 {
        let label = if self.label.is_empty() { 0.0 } else { measure(self.label, LABEL) + INNER };
        let unit = if self.unit.is_empty() { 0.0 } else { measure(self.unit, UNIT) + 3.0 };
        label + self.value_width() + unit
    }
}

fn parts(view: &PerfView) -> Vec<Part> {
    let whole = |v: f32| if v.is_finite() { format!("{:.0}", v.clamp(0.0, 9999.0)) } else { "-".into() };
    let mut parts = Vec::with_capacity(8);
    let mut add = |label, value, unit, room, warn| parts.push(Part { label, value, unit, warn, room });
    if let Some(fps) = view.fps {
        add("FPS", whole(fps), "", "00", fps < 29.0);
    }
    if let Some(ms) = view.frame_ms.filter(|ms| ms.is_finite()) {
        add("", format!("{:.1}", ms.min(999.0)), "ms", "00.0", false);
    }
    if let Some(fg) = &view.frame_generation {
        add("FG", whole(fg.fps), "", "00", false);
    }
    if let Some(lows) = view.lows.filter(|l| l.one_percent_ms > 0.0) {
        add("1%", whole(1000.0 / lows.one_percent_ms), "", "00", false);
    }
    if let Some(full) = view.full.as_deref() {
        if let Some(gpu) = full.gpu_percent.filter(|v| v.is_finite()) {
            add("GPU", whole(gpu.min(100.0)), "%", "00", false);
        }
        if let Some(cpu) = full.cpu.filter(|c| c.own.is_finite()) {
            add("CPU", whole(cpu.own.min(100.0)), "%", "00", cpu.own >= 90.0);
        }
        add("RAM", format!("{:.1}", gb(full.ram)), "GB", "0.0", false);
        if let Some(vram) = &full.vram {
            let over = vram.target.filter(|&t| t > 0).is_some_and(|t| vram.used > t);
            add("VRAM", format!("{:.1}", gb(vram.used)), "GB", "0.0", over);
        }
    }
    parts
}

pub(super) fn size(view: &PerfView) -> Size {
    let parts = parts(view);
    let inside: f32 = parts.iter().map(Part::width).sum::<f32>() + parts.iter().skip(1).map(Part::before).sum::<f32>();
    Size::new((inside + 2.0 * PAD).ceil().max(HEIGHT), HEIGHT)
}

pub(super) fn draw(view: &PerfView, t: &Theme, scale: f32, opacity: u32) -> Picture {
    let size = size(view);
    let mut c = Canvas::panel(size, scale, t.bg, opacity);
    let middle = HEIGHT / 2.0;
    let y = baseline(middle, VALUE);
    let mut x = PAD;
    let put = |c: &mut Canvas, x: f32, s: &str, style: TextStyle, ink: Rgb| {
        c.text(Point::new(x, y), s, style, ink);
    };
    for (i, part) in parts(view).into_iter().enumerate() {
        if i > 0 {
            x += part.before();
        }
        let start = x;
        if !part.label.is_empty() {
            put(&mut c, x, part.label, LABEL, t.accent);
            x += measure(part.label, LABEL) + INNER;
        }
        let ink = if part.warn { t.warn } else if part.label.is_empty() { t.muted } else { t.fg };
        let own = measure(&part.value, part.style());
        put(&mut c, x + part.value_width() - own, &part.value, part.style(), ink);
        x += part.value_width() + 3.0;
        put(&mut c, x, part.unit, UNIT, t.subtle);
        x = start + part.width();
    }
    c.outline(Rect::new(0.0, 0.0, size.width, size.height), HEIGHT / 2.0, 1.0, t.line_strong);
    c.finish(HEIGHT / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf::{Cpu, FrameGeneration, Full, Lows};

    #[test]
    fn the_pill_keeps_its_size_while_the_figures_move() {
        let view = |fps: f32, ram: u64| PerfView {
            pill: true,
            fps: Some(fps),
            frame_ms: Some(1000.0 / fps),
            frame_generation: Some(FrameGeneration { backend: "DLSS".into(), ratio: 2.0, fps: fps * 2.0 }),
            lows: Some(Lows { one_percent_ms: 40.0, tenth_percent_ms: 50.0, longest_ms: 60.0 }),
            full: Some(Box::new(Full {
                gpu_percent: Some(97.0),
                cpu: Some(Cpu { own: 42.0, pc: 50.0, busiest_thread: None }),
                ram,
                ..Full::default()
            })),
            ..PerfView::default()
        };
        let a = view(31.0, 4 << 30);
        assert_eq!(a.size(), view(48.0, 6 << 30).size());
        let picture = a.draw(&Theme::GEN_LARP, 1.5);
        assert_eq!(picture.height, (HEIGHT * 1.5).round() as u32);
        assert!(a.size().width > 300.0);
    }

    #[test]
    fn nothing_measured_yet_still_draws() {
        let view = PerfView { pill: true, ..PerfView::default() };
        assert!(view.draw(&Theme::GEN_LARP, 1.0).width >= HEIGHT as u32);
    }
}
