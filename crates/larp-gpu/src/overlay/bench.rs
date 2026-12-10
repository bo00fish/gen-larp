//! The benchmark: a three-second count, then every frame of the title for
//! a set time (played as you like, or standing still), then the result:
//! the average frame rate, the 1% and 0.1% lows, and the frame rate shown
//! with frame generation. Shown as a notice at the top of the screen
//! (`super::screen`) while it runs and for a while after, kept for the
//! menu's Benchmark tab, and written for the GEN-LARP launcher to
//! `%LOCALAPPDATA%\GEN-LARP\benchmarks\latest.txt` (and a dated copy).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::screen::{self, Ink, Toast};

/// A finished run.
#[derive(Debug, Clone, PartialEq)]
pub struct Result {
    pub seconds: f32,
    pub frames: u64,
    pub avg_fps: f32,
    pub low1_fps: f32,
    pub low01_fps: f32,
    pub worst_ms: f32,
    /// What the screen showed, frame generation's pictures counted.
    pub shown_fps: f32,
    /// The local time it ended, as text.
    pub when: String,
    /// Where it was written, or why it was not.
    pub saved: String,
}

enum Phase {
    Idle,
    Counting { until: Instant, length: Duration },
    Running { from: Instant, length: Duration, last: Instant, times: Vec<f32>, presents: u64, shown_second: u64 },
    Done { hide_at: Instant },
}

struct Bench {
    phase: Phase,
    last: Option<Result>,
}

static BENCH: Mutex<Bench> = Mutex::new(Bench { phase: Phase::Idle, last: None });

const COUNT: Duration = Duration::from_secs(3);
const SHOW_RESULT: Duration = Duration::from_secs(12);

/// Starts a run of `seconds` (after a three-second count).
pub fn start(seconds: u32) {
    let mut b = BENCH.lock().unwrap_or_else(|e| e.into_inner());
    b.phase = Phase::Counting { until: Instant::now() + COUNT, length: Duration::from_secs(u64::from(seconds.max(5))) };
    screen::show_toast(Toast {
        title: "Benchmark".into(),
        line: "Starting in 3…".into(),
        dot: Some(Ink::Warn),
        ..Toast::default()
    });
}

/// Stops a run without a result.
pub fn cancel() {
    let mut b = BENCH.lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(b.phase, Phase::Idle) {
        b.phase = Phase::Idle;
        screen::hide_toast();
    }
}

/// Whether a run is counting down or running.
pub fn running() -> bool {
    matches!(BENCH.lock().unwrap_or_else(|e| e.into_inner()).phase, Phase::Counting { .. } | Phase::Running { .. })
}

/// The last finished run.
pub fn last() -> Option<Result> {
    BENCH.lock().unwrap_or_else(|e| e.into_inner()).last.clone()
}

/// One of the title's frames was presented (the host's present).
pub(crate) fn frame() {
    hello();
    let mut guard = BENCH.lock().unwrap_or_else(|e| e.into_inner());
    let b = &mut *guard;
    let now = Instant::now();
    match &mut b.phase {
        Phase::Idle => {}
        Phase::Counting { until, length } => {
            if now >= *until {
                let length = *length;
                b.phase = Phase::Running {
                    from: now,
                    length,
                    last: now,
                    times: Vec::with_capacity(length.as_secs() as usize * 240),
                    presents: super::perf::presents(),
                    shown_second: u64::MAX,
                };
            } else {
                let left = (*until - now).as_secs() + 1;
                drop(guard);
                screen::show_toast(Toast {
                    title: format!("Benchmark starts in {left}"),
                    line: "Play as usual: every frame is measured".into(),
                    dot: Some(Ink::Warn),
                    ..Toast::default()
                });
            }
        }
        Phase::Running { from, length, last, times, presents, shown_second } => {
            times.push((now - *last).as_secs_f32() * 1000.0);
            *last = now;
            let elapsed = now - *from;
            if elapsed >= *length {
                let seconds = elapsed.as_secs_f32();
                let shown = super::perf::presents().saturating_sub(*presents);
                let times = std::mem::take(times);
                let result = finish(&times, seconds, shown);
                b.last = Some(result.clone());
                b.phase = Phase::Done { hide_at: now + SHOW_RESULT };
                drop(guard);
                // One answer first: does it hold a steady 30?
                let (title, dot) = if result.avg_fps >= 29.5 && result.low1_fps >= 28.0 {
                    ("Steady 30 FPS", Ink::Good)
                } else if result.avg_fps >= 28.5 {
                    ("Almost steady: some dips under 30", Ink::Warn)
                } else {
                    ("Under 30 FPS", Ink::Bad)
                };
                let mut figures = vec![
                    (format!("{:.0}", result.avg_fps), "FPS average".into()),
                    (format!("{:.0}", result.low1_fps), "1% low".into()),
                    (format!("{:.0} ms", result.worst_ms), "longest frame".into()),
                ];
                if result.shown_fps > result.avg_fps * 1.3 {
                    figures.push((format!("{:.0}", result.shown_fps), "shown with FG".into()));
                }
                screen::show_toast(Toast { title: title.into(), line: result.saved.clone(), dot: Some(dot), figures, progress: None });
                return;
            }
            let second = elapsed.as_secs();
            if second != *shown_second {
                *shown_second = second;
                let n = times.len().max(1) as f32;
                let fps = n / elapsed.as_secs_f32().max(0.001);
                let left = length.saturating_sub(elapsed).as_secs() + 1;
                let progress = elapsed.as_secs_f32() / length.as_secs_f32();
                let dot = if second.is_multiple_of(2) { Ink::Bad } else { Ink::Pink };
                drop(guard);
                screen::show_toast(Toast {
                    title: format!("Benchmark  {fps:.0} FPS"),
                    line: format!("{left} s left"),
                    dot: Some(dot),
                    figures: Vec::new(),
                    progress: Some(progress),
                });
            }
        }
        Phase::Done { hide_at } => {
            if now >= *hide_at {
                b.phase = Phase::Idle;
                drop(guard);
                screen::hide_toast();
            }
        }
    }
}

/// At the game's first frame: how to open the menu and how to quit.
/// `LARP_START_HINT=0` shows nothing.
fn hello() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if std::env::var("LARP_START_HINT").is_ok_and(|v| v.trim() == "0") {
            return;
        }
        screen::show_toast_for(
            Toast {
                title: "GEN-LARP".into(),
                line: "F10 menu  ·  Alt+F10 quit".into(),
                dot: Some(Ink::Pink),
                ..Toast::default()
            },
            Duration::from_secs(6),
        );
    });
}

fn finish(times: &[f32], seconds: f32, shown: u64) -> Result {
    let frames = times.len() as u64;
    let avg_fps = frames as f32 / seconds.max(0.001);
    let lows = super::perf::frame_lows(times.iter().copied()).unwrap_or([0.0; 3]);
    let fps = |ms: f32| if ms > 0.0 { 1000.0 / ms } else { avg_fps };
    let when = super::screen::local_stamp();
    let mut r = Result {
        seconds,
        frames,
        avg_fps,
        low1_fps: fps(lows[0]),
        low01_fps: fps(lows[1]),
        worst_ms: lows[2],
        shown_fps: shown as f32 / seconds.max(0.001),
        when: when.0,
        saved: String::new(),
    };
    r.saved = match save(&r, &when.1) {
        Ok(path) => format!("Saved to {}", path.display()),
        Err(e) => format!("Not saved ({e})"),
    };
    println!(
        "benchmark      {:.0} s, {} frames: {:.1} fps average, 1% low {:.1}, 0.1% low {:.1}, longest {:.1} ms, shown {:.1} fps",
        r.seconds, r.frames, r.avg_fps, r.low1_fps, r.low01_fps, r.worst_ms, r.shown_fps
    );
    r
}

fn save(r: &Result, stamp: &str) -> std::io::Result<std::path::PathBuf> {
    let dir = std::env::var_os("LARP_BENCH_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("GEN-LARP").join("benchmarks")))
        .ok_or_else(|| std::io::Error::other("no LOCALAPPDATA"))?;
    std::fs::create_dir_all(&dir)?;
    let text = format!(
        "# GEN-LARP benchmark\nwhen={}\nseconds={:.1}\nframes={}\navg_fps={:.1}\nlow1_fps={:.1}\nlow01_fps={:.1}\nworst_ms={:.1}\nshown_fps={:.1}\n",
        r.when, r.seconds, r.frames, r.avg_fps, r.low1_fps, r.low01_fps, r.worst_ms, r.shown_fps
    );
    std::fs::write(dir.join(format!("bench-{stamp}.txt")), &text)?;
    let latest = dir.join("latest.txt");
    std::fs::write(&latest, &text)?;
    Ok(latest)
}
