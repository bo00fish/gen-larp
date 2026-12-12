//! The Menu tab: weather, wind, time and game speed, carried out in the game
//! by `crate::trainer` (the title's own natives). What is chosen here lasts
//! for this run.

use std::sync::Mutex;

use larp_gpu::overlay::{
    self,
    screen::{Details, Ink, Item},
};

use super::{BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PAGE_COUNT, PREV_PAGE, RIGHT, State, UP, close, screen, scroll};
use crate::trainer::{self, Ask, SPEEDS, WEATHERS, WINDS};

pub(super) const PAGE: usize = super::MENU_PAGE;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Weather,
    Keep,
    Wind,
    GameWeather,
    Time,
    Freeze,
    Speed,
}

const ROWS: [Row; 7] = [Row::Weather, Row::Keep, Row::Wind, Row::GameWeather, Row::Time, Row::Freeze, Row::Speed];

/// What the tab has asked for this run.
struct Chosen {
    weather: Option<usize>,
    keep: bool,
    wind: usize,
    /// The last time set, in half hours from midnight.
    time: Option<usize>,
    freeze: bool,
    speed: usize,
    /// While a value is tried: what it was, for B to put back.
    before: Option<usize>,
}

static CHOSEN: Mutex<Chosen> =
    Mutex::new(Chosen { weather: None, keep: false, wind: 0, time: None, freeze: false, speed: 0, before: None });

fn chosen() -> std::sync::MutexGuard<'static, Chosen> {
    CHOSEN.lock().unwrap_or_else(|e| e.into_inner())
}

const SWITCH: [&str; 2] = ["Off", "On"];

fn half_hour(i: usize) -> String {
    format!("{:02}:{:02}", i / 2, (i % 2) * 30)
}

fn count(row: Row) -> usize {
    match row {
        Row::Weather => WEATHERS.len(),
        Row::Keep | Row::Freeze => 2,
        Row::Wind => WINDS.len(),
        Row::Time => 48,
        Row::Speed => SPEEDS.len(),
        Row::GameWeather => 1,
    }
}

/// The index a row's value stands at now.
fn current(row: Row) -> usize {
    let c = chosen();
    match row {
        Row::Weather => c.weather.or_else(|| {
            let w = trainer::state().weather;
            WEATHERS.iter().position(|x| trainer::joaat(x.0) == w)
        })
        .unwrap_or(0),
        Row::Keep => usize::from(c.keep),
        Row::Wind => c.wind,
        Row::Time => c.time.unwrap_or_else(|| trainer::state().clock.map_or(24, |(h, m)| (h as usize * 2 + usize::from(m >= 30)) % 48)),
        Row::Freeze => usize::from(c.freeze),
        Row::Speed => c.speed,
        Row::GameWeather => 0,
    }
}

fn text(row: Row, i: usize) -> String {
    match row {
        Row::Weather => WEATHERS.get(i).map_or("", |w| w.1).to_owned(),
        Row::Keep | Row::Freeze => SWITCH[i.min(1)].to_owned(),
        Row::Wind => WINDS.get(i).map_or("", |w| w.0).to_owned(),
        Row::Time => half_hour(i),
        Row::Speed => SPEEDS.get(i).map_or("", |s| s.0).to_owned(),
        Row::GameWeather => String::new(),
    }
}

/// What the row shows when it is not being chosen.
fn value(row: Row) -> String {
    let st = trainer::state();
    let c = chosen();
    match row {
        Row::Weather => match c.weather {
            Some(i) => WEATHERS[i].1.to_owned(),
            None => match trainer::weather_name(st.weather) {
                Some(n) => format!("game's ({n})"),
                None => "game's".to_owned(),
            },
        },
        Row::Time => match st.clock {
            Some((h, m)) => format!("{h:02}:{m:02}"),
            None => "--:--".to_owned(),
        },
        Row::GameWeather => String::new(),
        _ => {
            drop(c);
            text(row, current(row))
        }
    }
}

fn changed(row: Row) -> bool {
    let c = chosen();
    match row {
        Row::Weather => c.weather.is_some(),
        Row::Keep => c.keep,
        Row::Wind => c.wind != 0,
        Row::Time => c.time.is_some(),
        Row::Freeze => c.freeze,
        Row::Speed => c.speed != 0,
        Row::GameWeather => false,
    }
}

/// Asks the game for value `i` of `row`.
fn set(row: Row, i: usize) {
    let mut c = chosen();
    match row {
        Row::Weather => {
            c.weather = Some(i);
            trainer::ask(Ask::Weather(i));
        }
        Row::Keep => {
            c.keep = i == 1;
            trainer::ask(Ask::Keep(c.keep));
        }
        Row::Wind => {
            c.wind = i;
            trainer::ask(Ask::Wind(i));
        }
        Row::Time => {
            c.time = Some(i);
            trainer::ask(Ask::Clock((i / 2) as i32, ((i % 2) * 30) as i32));
        }
        Row::Freeze => {
            c.freeze = i == 1;
            trainer::ask(Ask::Freeze(c.freeze));
        }
        Row::Speed => {
            c.speed = i;
            trainer::ask(Ask::Speed(i));
        }
        Row::GameWeather => {
            c.weather = None;
            c.keep = false;
            trainer::ask(Ask::GameWeather);
        }
    }
}

/// Whether trying a value shows it at once (B puts the one before back).
fn live(row: Row) -> bool {
    matches!(row, Row::Weather | Row::Wind | Row::Speed)
}

fn about(row: Row) -> (&'static str, &'static str) {
    match row {
        Row::Weather => (
            "Weather",
            "Every weather of the game's main list, and the classic ones it still has. Chosen here, it is forced at once and kept: the weather cycle stops until you give the weather back. Left/Right try one live, A keeps it, B goes back.",
        ),
        Row::Keep => (
            "Keep this weather",
            "Also stops the game's own weather changes (missions and scripts) while a weather is chosen here. Off: a mission can still change it.",
        ),
        Row::Wind => ("Wind", "How hard the wind blows: trees, flags, water and rain follow it. Weather decides: the weather's own wind."),
        Row::GameWeather => (
            "Back to the game's weather",
            "Gives the weather back to the game: its cycle carries on from here. Wind and the Keep switch are let go too.",
        ),
        Row::Time => ("Time", "Sets the game's clock, in half hours. Lighting and the sky follow at once."),
        Row::Freeze => ("Freeze clock", "Stops time from passing, or lets it run again."),
        Row::Speed => ("Game speed", "Slows the whole game down: slow motion. Normal puts it back."),
    }
}

pub(super) fn show(s: &State) {
    let at = s.menu.cursor[PAGE].min(ROWS.len() - 1);
    let items = ROWS
        .iter()
        .enumerate()
        .map(|(i, &row)| {
            let (label, _) = about(row);
            if let Some(e) = s.menu.edit.filter(|_| i == at) {
                return Item { label: label.into(), value: text(row, e), choosing: Some((e, count(row))), ..Item::default() };
            }
            if row == Row::GameWeather {
                return Item { label: label.into(), action: true, ..Item::default() };
            }
            Item { label: label.into(), value: value(row), changed: changed(row), ..Item::default() }
        })
        .collect();
    let row = ROWS[at];
    let (title, text_about) = about(row);
    let st = trainer::state();
    let effect = if !trainer::available() {
        ("Not available in this run: the game's script functions were not found (see the log)".to_owned(), Ink::Bad)
    } else if !st.ticking {
        ("Carried out as soon as the game's scripts run (once you are in the game)".to_owned(), Ink::Warn)
    } else {
        ("Takes effect at once, for this run".to_owned(), Ink::Good)
    };
    let clock = st.clock.map_or_else(|| "--:--".to_owned(), |(h, m)| format!("{h:02}:{m:02}"));
    let weather = trainer::weather_name(st.weather).map_or_else(|| format!("{:#010x}", st.weather), str::to_owned);
    let details = Details {
        title: title.into(),
        about: text_about.into(),
        effect: Some(effect),
        state: if st.ticking { format!("Game clock {clock} · weather {weather}") } else { String::new() },
        note: s.menu.note.clone().map(|n| (n, Ink::Accent)),
        file: "Weather and time ways after Kerosene and ViceHook (MIT).".into(),
        figures: Vec::new(),
    };
    overlay::screen::show_menu(screen(
        s,
        "Menu".into(),
        "Weather, wind, time and game speed, in the game at once.".into(),
        items,
        at,
        details,
    ));
}

pub(super) fn act_on(s: &mut State, act: u32) {
    let at = s.menu.cursor[PAGE].min(ROWS.len() - 1);
    let row = ROWS[at];
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        let n = count(row).max(1);
        let tried = if act & (UP | LEFT) != 0 {
            Some((e + n - 1) % n)
        } else if act & (DOWN | RIGHT) != 0 {
            Some((e + 1) % n)
        } else {
            None
        };
        if let Some(next) = tried {
            s.menu.edit = Some(next);
            if live(row) {
                let from = current(row);
                let had = row != Row::Weather || chosen().weather.is_some();
                chosen().before.get_or_insert(if had { from } else { usize::MAX });
                set(row, next);
            }
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            chosen().before = None;
            set(row, e);
        } else if act & BACK != 0 {
            s.menu.edit = None;
            let before = chosen().before.take();
            match before {
                Some(usize::MAX) => set(Row::GameWeather, 0),
                Some(i) => set(row, i),
                None => {}
            }
        }
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[PAGE] = (at + ROWS.len() - 1) % ROWS.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[PAGE] = (at + 1) % ROWS.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = (PAGE + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = (PAGE + 1) % PAGE_COUNT;
    } else if act & CONFIRM != 0 {
        if !trainer::available() {
            s.menu.note = Some("Not available in this run: the game's script functions were not found.".into());
        } else if row == Row::GameWeather {
            set(row, 0);
            s.menu.note = Some("The weather is the game's again.".into());
        } else {
            chosen().before = None;
            s.menu.edit = Some(current(row));
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
    scroll(s);
}
