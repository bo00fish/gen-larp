use super::layout::*;
use super::{Control, Row, Setting, SettingsView, Target, SIZE};
use crate::text::{baseline, fit, measure, Face, TextStyle};
use crate::widgets::{self, ButtonLook};
use crate::{Canvas, Picture, Point, Rect, Rgb, Theme, Vram};

/// GEN-LARP's sheet: the game shows at the top, night below, a pink glow in
/// one corner and a cyan one in the other.
fn veil(strength: f32) -> impl Fn(f32, f32) -> ([f32; 3], f32) {
    move |fx, fy| {
        let sheet = ((fy - 0.24) / 0.16).clamp(0.0, 1.0);
        let sheet = sheet * sheet * (3.0 - 2.0 * sheet);
        let across = if fx < 0.55 { 0.88 - 0.10 * fx / 0.55 } else { 0.78 - 0.12 * (fx - 0.55) / 0.45 };
        let mut rgb = [0.02, 0.015, 0.06];
        let glow = |x: f32, y: f32| (1.0 - (x * x + y * y).sqrt()).max(0.0);
        for (colour, a) in [
            ([1.0, 0.31, 0.64], glow(fx / 0.45, (1.0 - fy) / 0.45) * 0.10),
            ([0.31, 0.85, 1.0], glow((1.0 - fx) / 0.40, (1.0 - fy) / 0.40) * 0.08),
        ] {
            rgb = std::array::from_fn(|i| rgb[i] + (colour[i] - rgb[i]) * a);
        }
        (rgb, (across * strength).min(0.97) * sheet)
    }
}

pub(super) fn panel(view: &SettingsView, theme: &Theme, scale: f32, opacity: u32) -> Picture {
    // 80%, the default, is the look as it was drawn.
    let strength = opacity.clamp(40, 100) as f32 / 80.0;
    let mut canvas = Canvas::veiled(SIZE, scale, veil(strength));
    header(&mut canvas, theme, view);
    lead(&mut canvas, theme, view);
    list(&mut canvas, theme, view);
    info(&mut canvas, theme, view);
    footer(&mut canvas, theme, view);
    canvas.finish(0.0)
}

fn text(c: &mut Canvas, x: f32, y: f32, s: &str, style: TextStyle, colour: Rgb) -> f32 {
    c.text(Point::new(x, baseline(y, style)), s, style, colour)
}

fn centred(c: &mut Canvas, rect: Rect, s: &str, style: TextStyle, colour: Rgb) {
    let s = fit(s, style, rect.width);
    text(c, rect.center().x - measure(&s, style) / 2.0, rect.center().y, &s, style, colour);
}

/// GEN-LARP's line from pink to cyan.
fn gradient(c: &mut Canvas, t: &Theme, x: f32, y: f32, width: f32, height: f32) {
    const STEPS: usize = 48;
    for i in 0..STEPS {
        let (a, b) = (i as f32 / STEPS as f32, (i + 1) as f32 / STEPS as f32);
        c.fill(Rect::new(x + width * a, y, width * (b - a), height), Theme::PINK.mix(t.accent, (a + b) / 2.0));
    }
}

/// A pad's button: its letters in a light disc or pill, from `x`; its width.
fn cap(c: &mut Canvas, t: &Theme, x: f32, y: f32, label: &str, bright: bool) -> f32 {
    let style = TextStyle::new(Face::SemiBold, 9.5);
    let width = (measure(label, style) + 12.0).max(17.0);
    let rect = Rect::new(x, y - 8.5, width, 17.0);
    c.wash(rect, 8.5, t.fg, if bright { 0.9 } else { 0.5 });
    centred(c, rect, label, style, t.bg);
    width
}

fn header(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    let brand = TextStyle::new(Face::SemiBold, 15.0);
    let light = TextStyle::new(Face::Heading, 15.0);
    let width = text(c, EDGE, BRAND_Y, "GEN-LARP", brand, t.fg);
    gradient(c, t, EDGE, BRAND_Y + 11.0, width, 2.0);
    text(c, EDGE + width + 9.0, BRAND_Y, "Settings", light, t.muted);
    let mut right = END;
    if !view.clock.is_empty() {
        let style = TextStyle::new(Face::Heading, 16.0);
        right -= measure(&view.clock, style);
        text(c, right, BRAND_Y, &view.clock, style, t.fg);
        right -= 20.0;
    }
    if let Some(fps) = view.fps.filter(|v| v.is_finite() && *v >= 0.0) {
        let unit = measure("FPS", light);
        text(c, right - unit, BRAND_Y, "FPS", light, t.muted);
        let digits = format!("{:.0}", fps.min(9999.0));
        text(c, right - unit - 5.0 - measure(&digits, brand), BRAND_Y, &digits, brand, t.accent);
    }

    cap(c, t, EDGE, TABS_Y, "LB", false);
    let mut end = EDGE + SHOULDER;
    for (i, rect) in tabs(view) {
        let colour = if i == view.tab {
            c.rounded(rect, rect.height / 2.0, t.fg);
            t.bg
        } else if view.hover == Some(Target::Tab(i)) {
            c.wash(rect, rect.height / 2.0, t.fg, 0.10);
            t.fg
        } else {
            t.muted
        };
        centred(c, rect.inset(4.0), &view.tabs[i], TAB, colour);
        end = rect.right();
    }
    cap(c, t, end + 10.0, TABS_Y, "RB", false);
    let hover = view.hover == Some(Target::Close);
    if hover {
        c.wash(CLOSE, CLOSE.height / 2.0, t.fg, 0.12);
    }
    centred(c, CLOSE, "Close", TAB, if hover { t.fg } else { t.muted });
}

fn lead(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    if let Some(tab) = view.tabs.get(view.tab) {
        text(c, EDGE, HEAD_Y, tab, TextStyle::new(Face::Heading, 31.0), t.fg);
    }
    let settings = |rows: &[Row]| rows.iter().filter(|r| matches!(r, Row::Setting(_))).count();
    let total = settings(&view.rows);
    let at = settings(&view.rows[..view.rows.len().min(view.selected + 1)]);
    let mut right = LIST.right();
    if total > 0 {
        let count = format!("{at} / {total}");
        right -= measure(&count, NOTE);
        text(c, right, SUB_Y, &count, NOTE, t.subtle);
    }
    if let Some(limit) = &view.limiter {
        let words = [Some(&limit.headline), limit.figure.as_ref(), limit.tip.as_ref()];
        let line = words.into_iter().flatten().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("  ·  ");
        let colour = if limit.urgent { t.warn } else { t.subtle };
        text(c, EDGE, SUB_Y, &fit(&line, NOTE, right - EDGE - 20.0), NOTE, colour);
    }
}

fn list(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    let list = List::new(view);
    c.clipped(LIST, |c| {
        for (i, rect, line) in list.visible_rows() {
            match &view.rows[i] {
                Row::Heading { title, major, .. } => {
                    let style = TextStyle::new(Face::SemiBold, if *major { 15.0 } else { 12.5 });
                    // Wait until the heading clears the footer, including descenders.
                    let y = rect.y + line.title_middle;
                    if y + NOTE_HEIGHT / 2.0 > LIST.bottom() {
                        break;
                    }
                    let right = rect.right() - (LABEL_X - rect.x);
                    text(c, LABEL_X, y, &fit(title, style, right - LABEL_X), style, Theme::PINK);
                    let mut y = rect.y + line.note_top;
                    for note in &line.notes {
                        text(c, LABEL_X, y + NOTE_HEIGHT / 2.0, note, NOTE, t.muted);
                        y += NOTE_HEIGHT;
                    }
                }
                Row::Setting(setting) => row(c, t, view, i, rect, setting),
            }
        }
    });
    if let Some(thumb) = list.thumb() {
        let hover = matches!(view.hover, Some(Target::Scrollbar(_)));
        c.wash(Rect { y: LIST.y, height: LIST.height, ..thumb }, 2.0, t.fg, 0.10);
        c.wash(thumb, 2.0, t.fg, if hover { 1.0 } else { 0.7 });
    }
}

fn row(c: &mut Canvas, t: &Theme, view: &SettingsView, i: usize, rect: Rect, setting: &Setting) {
    let selected = view.selected == i;
    let body = Rect::new(rect.x, rect.y + 2.0, rect.width, rect.height - 4.0);
    if selected {
        c.wash(body, 9.0, t.fg, 0.13);
        c.outline(body, 9.0, 1.4, t.fg);
    } else if i % 2 == 0 {
        c.wash(body, 9.0, t.fg, 0.03);
    }
    let y = rect.center().y;
    let control = control_rect(&setting.control, y);
    let label = label(setting, control);
    text(c, LABEL_X, y, &label.text, LABEL, if selected { t.fg } else { t.muted });
    if let (Some(tag), Some(bounds)) = (&setting.tag, label.tag) {
        let (line, ink) = if tag.warn { (t.warn, t.warn) } else { (t.line_strong, t.muted) };
        c.outline(bounds, 5.0, 1.0, line);
        centred(c, bounds.inset(4.0), &tag.text, TAG, ink);
    }
    if let Some(dot) = label.dot {
        c.circle(dot, DOT_RADIUS, t.accent);
    }

    let hover = view.hover;
    let pressed = hover == Some(Target::Press(i));
    match &setting.control {
        Control::Stepper { value, index, count } => {
            let hover = match hover {
                Some(Target::Previous(n)) if n == i => -1,
                Some(Target::Next(n)) if n == i => 1,
                _ => 0,
            };
            let near = selected || matches!(view.hover, Some(Target::Row(n)) if n == i) || hover != 0;
            stepper(c, t, control, value, (*index, *count), hover, near, setting.changed);
        }
        Control::Switch(on) => {
            if hover == Some(Target::Switch(i)) {
                c.rounded(highlight(control), 16.0, t.hover);
            }
            widgets::switch(c, t, control, *on);
        }
        Control::Slider { value, fraction } => {
            if matches!(hover, Some(Target::Slider(n, _)) if n == i) {
                c.rounded(highlight(control), 7.0, t.hover);
            }
            widgets::slider(c, t, control, *fraction);
            let bounds = slider_value(control);
            let s = fit(value, VALUE, bounds.width);
            text(c, bounds.right() - measure(&s, VALUE), y, &s, VALUE, if setting.changed { t.accent } else { t.fg });
        }
        Control::Key { text, listening } => {
            let look = if *listening { ButtonLook::Listening } else { ButtonLook::Key };
            widgets::button(c, t, control, text, look, pressed, selected);
        }
        Control::Button(label) => {
            c.wash(control, control.height / 2.0, Theme::PINK, if pressed || selected { 0.95 } else { 0.35 });
            centred(c, control, label, VALUE, t.fg);
        }
        Control::Fixed(value) => {
            let s = fit(value, VALUE, control.width - 6.0);
            text(c, control.right() - 6.0 - measure(&s, VALUE), y, &s, VALUE, t.subtle);
        }
    }
}

/// The value on the right as plain words; on the row in hand, between
/// arrows, with a dot for each choice where there are few.
fn stepper(
    c: &mut Canvas, t: &Theme, rect: Rect, value: &str, (index, count): (usize, usize), hover: i8, near: bool,
    changed: bool,
) {
    let y = rect.center().y;
    let parts = widgets::stepper_parts(rect);
    let ink = if changed { t.accent } else if near { t.fg } else { t.muted };
    if !near {
        let s = fit(value, VALUE, rect.width - 6.0);
        text(c, rect.right() - 6.0 - measure(&s, VALUE), y, &s, VALUE, ink);
        return;
    }
    for (part, on, way) in [(parts.previous, index > 0, -1i8), (parts.next, index + 1 < count, 1)] {
        let m = part.center();
        if hover == way && on {
            c.wash(Rect::new(m.x - 11.0, m.y - 11.0, 22.0, 22.0), 11.0, t.fg, 0.18);
        }
        let d = 4.0 * f32::from(way);
        let points = [Point::new(m.x - d * 0.5, m.y - 5.0), Point::new(m.x + d * 0.7, m.y), Point::new(m.x - d * 0.5, m.y + 5.0)];
        c.line(&points, 1.8, if on { t.fg } else { t.line_strong });
    }
    let dots = (2..=16).contains(&count);
    let s = fit(value, VALUE, parts.value.width);
    text(c, parts.value.center().x - measure(&s, VALUE) / 2.0, if dots { y - 3.5 } else { y }, &s, VALUE, ink);
    if dots {
        let mut x = parts.value.center().x - (count as f32 * 7.0 - 3.5) / 2.0;
        for i in 0..count {
            c.wash(Rect::new(x, y + 7.5, 3.5, 3.5), 1.75, t.accent, if i == index { 1.0 } else { 0.3 });
            x += 7.0;
        }
    }
}

fn card(c: &mut Canvas, t: &Theme, rect: Rect) {
    c.wash(rect, 14.0, t.fg, 0.06);
    c.outline(rect, 14.0, 1.0, t.line_strong);
}

fn vram_suffix(target: Option<u64>, budget: u64) -> String {
    let (limit, label) = match target {
        Some(n) if n > 0 => (n, "target"),
        _ if budget > 0 => (budget, "budget"),
        _ => return " GiB".into(),
    };
    format!(" / {:.1} GiB {label}", limit as f64 / 1_073_741_824.0)
}

#[test]
fn vram_label_distinguishes_target_from_budget_and_fits_the_card() {
    let gib = 1u64 << 30;
    assert_eq!(vram_suffix(Some(12 * gib), 16 * gib), " / 12.0 GiB target");
    assert_eq!(vram_suffix(None, 16 * gib), " / 16.0 GiB budget");
    assert_eq!(vram_suffix(Some(0), 16 * gib), " / 16.0 GiB budget");
    assert_eq!(vram_suffix(Some(0), 0), " GiB");
    let bold = TextStyle::new(Face::Bold, BODY.size);
    for target in [None, Some(128 * gib)] {
        let suffix = vram_suffix(target, 128 * gib);
        let width = measure("VRAM used", bold) + measure("128.0", bold) + measure(&suffix, BODY);
        assert!(width + 8.0 <= BAR.width, "VRAM row needs {width} pixels");
    }
}

fn vram(c: &mut Canvas, t: &Theme, memory: &Vram) {
    let y = BAR.y - 12.0;
    let bold = TextStyle::new(Face::Bold, BODY.size);
    text(c, BAR.x, y, "VRAM used", bold, t.fg);
    let gb = |bytes: u64| bytes as f64 / 1_073_741_824.0;
    let suffix = vram_suffix(memory.target, memory.budget);
    let x = BAR.right() - measure(&suffix, BODY);
    let used = format!("{:.1}", gb(memory.used));
    text(c, x - measure(&used, bold), y, &used, bold, t.fg);
    text(c, x, y, &suffix, BODY, t.muted);
    widgets::vram_bar(c, t, BAR, memory);
}

fn info(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    let layout = InfoCard::new(view);
    card(c, t, layout.rect);
    if let Some(memory) = &view.vram {
        vram(c, t, memory);
    }
    if view.info == Default::default() {
        return;
    }
    let x = layout.rect.x + INSET;
    let mut y = layout.title_y + TITLE_HEIGHT / 2.0;
    for title in &layout.title {
        text(c, x, y, title, TITLE, t.fg);
        y += TITLE_HEIGHT;
    }
    gradient(c, t, x, y - TITLE_HEIGHT / 2.0 + 3.0, 26.0, 2.0);
    y = layout.notice_y + NOTE_HEIGHT / 2.0;
    for line in &layout.notice {
        text(c, x, y, line, BODY, t.warn);
        y += NOTE_HEIGHT;
    }
    y = layout.about_y + NOTE_HEIGHT / 2.0;
    for line in &layout.about {
        text(c, x, y, line, BODY, t.muted);
        y += NOTE_HEIGHT;
    }
    y = layout.facts_y + NOTE_HEIGHT / 2.0;
    for (label, value) in view.info.facts.iter().take(layout.fact_count) {
        let label = fit(label, BODY, INNER / 2.0);
        let width = text(c, x, y, &label, BODY, t.muted);
        let style = TextStyle::new(Face::SemiBold, BODY.size);
        let value = fit(value, style, INNER - width - 14.0);
        text(c, x + INNER - measure(&value, style), y, &value, style, t.fg);
        y += FACT_HEIGHT;
    }
    if let Some(rect) = layout.reset {
        c.wash(rect, rect.height / 2.0, t.fg, if view.hover == Some(Target::Reset) { 0.28 } else { 0.14 });
        centred(c, rect, RESET, VALUE, t.fg);
    }
}

fn footer(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    let style = TextStyle::new(Face::Regular, 11.5);
    let version = fit(&format!("GEN-LARP {}", view.version), style, 240.0);
    let left = EDGE + text(c, EDGE, FOOT_Y, &version, style, t.subtle) + 22.0;
    let words = TextStyle::new(Face::Regular, 12.0);
    let mut x = END;
    for hint in view.hints.iter().rev() {
        let start = x - hint_width(hint, words);
        if start < left {
            break;
        }
        let mut at = start;
        for key in &hint.keys {
            at += cap(c, t, at, FOOT_Y, key, true) + 4.0;
        }
        text(c, at + 3.0, FOOT_Y, &hint.action, words, t.muted);
        x = start - 20.0;
    }
    if let Some(status) = &view.status {
        let s = fit(&status.text, words, (x - left - 7.0).max(0.0));
        text(c, left, FOOT_Y, &s, words, if status.problem { t.danger } else { t.ok });
    }
}

fn hint_width(hint: &crate::KeyHint, words: TextStyle) -> f32 {
    let caps = TextStyle::new(Face::SemiBold, 9.5);
    hint.keys.iter().map(|k| (measure(k, caps) + 12.0).max(17.0) + 4.0).sum::<f32>() + 3.0 + measure(&hint.action, words)
}
