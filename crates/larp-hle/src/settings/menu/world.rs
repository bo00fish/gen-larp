//! GEN-LARP's Menu tab: weather, wind, time and game speed, carried out in
//! the game by `crate::trainer` (the title's own natives). What is chosen
//! here lasts for this run.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use larp_overlay::settings::Control;

use crate::trainer::{self, Ask, SPEEDS, WEATHERS, WINDS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Weather,
    Keep,
    Wind,
    GameWeather,
    Time,
    Freeze,
    Speed,
    /// Ends the game, back to the launcher. Asks once more.
    Quit,
}

/// What the tab has asked for this run.
struct Chosen {
    weather: Option<usize>,
    keep: bool,
    wind: usize,
    freeze: bool,
    speed: usize,
    quit_armed: Option<Instant>,
}

static CHOSEN: Mutex<Chosen> =
    Mutex::new(Chosen { weather: None, keep: false, wind: 0, freeze: false, speed: 0, quit_armed: None });

fn chosen() -> std::sync::MutexGuard<'static, Chosen> {
    CHOSEN.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn words(row: Row) -> (&'static str, &'static str) {
    match row {
        Row::Weather => (
            "Weather",
            "Every weather of the game, tried live. The one you stop on stays until you give the weather back to the game.",
        ),
        Row::Keep => (
            "Keep this weather",
            "Also stops missions and scripts from changing the weather you chose.",
        ),
        Row::Wind => ("Wind", "How hard the wind blows. Trees, flags, water and rain follow it."),
        Row::GameWeather => ("Back to the game's weather", "The game's own weather cycle carries on from here."),
        Row::Time => ("Time", "Sets the game's clock in half hours. The light and the sky follow at once."),
        Row::Freeze => ("Freeze clock", "Stops time from passing, or lets it run again."),
        Row::Quit => (
            "Quit game",
            "Closes the game and goes back to the GEN-LARP launcher. Progress since your last save is lost.",
        ),
        Row::Speed => ("Game speed", "Slows the whole game down. Normal puts it back."),
    }
}

pub(super) fn count(row: Row) -> usize {
    match row {
        Row::Weather => WEATHERS.len(),
        Row::Keep | Row::Freeze => 2,
        Row::Wind => WINDS.len(),
        Row::Time => 48,
        Row::Speed => SPEEDS.len(),
        Row::GameWeather | Row::Quit => 1,
    }
}

/// The index a row stands at now.
pub(super) fn index(row: Row) -> usize {
    let c = chosen();
    match row {
        Row::Weather => c.weather.or_else(|| {
            let now = trainer::state().weather;
            WEATHERS.iter().position(|w| trainer::joaat(w.0) == now)
        }).unwrap_or(0),
        Row::Keep => usize::from(c.keep),
        Row::Wind => c.wind,
        Row::Time => trainer::state().clock.map_or(24, |(h, m)| {
            (h.clamp(0, 23) as usize * 2 + usize::from(m >= 30)) % 48
        }),
        Row::Freeze => usize::from(c.freeze),
        Row::Speed => c.speed,
        Row::GameWeather | Row::Quit => 0,
    }
}

pub(super) fn is_default(row: Row) -> bool {
    let c = chosen();
    match row {
        Row::Weather => c.weather.is_none(),
        Row::Keep => !c.keep,
        Row::Wind => c.wind == 0,
        Row::Freeze => !c.freeze,
        Row::Speed => c.speed == 0,
        Row::Time | Row::GameWeather | Row::Quit => true,
    }
}

pub(super) fn control(row: Row, pending: Option<usize>) -> Control {
    let i = pending.unwrap_or_else(|| index(row)).min(count(row) - 1);
    let stepper = |value: String| Control::Stepper { value, index: i, count: count(row) };
    match row {
        Row::Weather => {
            let own = pending.is_none() && chosen().weather.is_none();
            stepper(if own {
                trainer::weather_name(trainer::state().weather)
                    .map_or_else(|| "Game".into(), |name| format!("Game ({name})"))
            } else {
                WEATHERS[i].1.into()
            })
        }
        Row::Keep | Row::Freeze => Control::Switch(i == 1),
        Row::Wind => stepper(WINDS[i].0.into()),
        Row::Speed => stepper(SPEEDS[i].0.into()),
        Row::Time => stepper(match (pending, trainer::state().clock) {
            (None, Some((h, m))) => format!("{h:02}:{m:02}"),
            (None, None) => "--:--".into(),
            (Some(i), _) => format!("{:02}:{:02}", i / 2, (i % 2) * 30),
        }),
        Row::GameWeather => Control::Button("Give it back".into()),
        Row::Quit => Control::Button(if armed() { "Press again to quit" } else { "Quit" }.into()),
    }
}

/// Whether the quit button was pressed once, a moment ago.
fn armed() -> bool {
    chosen().quit_armed.is_some_and(|t| t.elapsed() < Duration::from_secs(5))
}

/// The quit button: arms at the first press; at the second the title's
/// window is asked to close, so the title and the layer end as they do when
/// a player closes the window.
pub(super) fn quit() {
    if !armed() {
        chosen().quit_armed = Some(Instant::now());
        return;
    }
    println!("settings       menu: quit the game");
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    // SAFETY: a posted message to the title's own window; no pointers.
    unsafe { PostMessageW(larp_gpu::foreground_window() as _, WM_CLOSE, 0, 0) };
}

/// Why the row cannot work yet, if it cannot.
pub(super) fn active(row: Row) -> Result<(), &'static str> {
    if row == Row::Quit {
        Ok(())
    } else if !trainer::available() {
        Err("Not available in this run: the game's script functions were not found.")
    } else if !trainer::state().ticking {
        Err("Works once you are in the game.")
    } else {
        Ok(())
    }
}

/// Asks the game for value `i` of `row`.
pub(super) fn apply(row: Row, i: usize) {
    let mut c = chosen();
    let i = i.min(count(row) - 1);
    trainer::ask(match row {
        Row::Weather => {
            c.weather = Some(i);
            Ask::Weather(i)
        }
        Row::Keep => {
            c.keep = i == 1;
            Ask::Keep(c.keep)
        }
        Row::Wind => {
            c.wind = i;
            Ask::Wind(i)
        }
        Row::Time => Ask::Clock((i / 2) as i32, ((i % 2) * 30) as i32),
        Row::Freeze => {
            c.freeze = i == 1;
            Ask::Freeze(c.freeze)
        }
        Row::Speed => {
            c.speed = i;
            Ask::Speed(i)
        }
        Row::Quit => return,
        Row::GameWeather => {
            c.weather = None;
            c.keep = false;
            Ask::GameWeather
        }
    });
}

/// The row's own default asked for.
pub(super) fn reset(row: Row) {
    match row {
        Row::Weather | Row::GameWeather => apply(Row::GameWeather, 0),
        Row::Time | Row::Quit => {}
        _ => apply(row, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_draws_each_of_its_values() {
        for row in [Row::Weather, Row::Keep, Row::Wind, Row::GameWeather, Row::Time, Row::Freeze, Row::Speed, Row::Quit] {
            assert!(!words(row).0.is_empty() && !words(row).1.is_empty());
            for i in 0..count(row) {
                let _ = control(row, Some(i));
            }
            let _ = control(row, None);
        }
    }
}
