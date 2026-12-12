//! The settings menu over the game: toggled with F10, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). While it is open, and
//! until everything is let go after it closes, the title is given no pad
//! or keyboard input. Drawn full-screen by `larp_gpu::overlay::screen`,
//! in the GEN-LARP launcher's look, with its sounds (`super::sound`).

use std::time::{Duration, Instant};

use larp_game::settings::{Target, When};
use larp_gpu::overlay::screen::{Details, Ink, Item, Screen};
use larp_gpu::overlay::{self, bench};

use crate::modules::gameinput::mnk;
use crate::vehicle::AutoCenterMode;

use super::sound::{self, Sound};
use super::{Opt, Pick, QUEUED, State, file, groups, save, state};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// F7 switches the `first_person` option even when the menu is closed.
pub const FIRST_PERSON: u32 = 0x200;

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);

/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = overlay::screen::ROWS;

/// The pages (tabs): the game, the launcher's five groups of options, the
/// controls and the benchmark.
const GAME_PAGE: usize = 0;
const FIRST_GROUP: usize = 1;
const CONTROLS_PAGE: usize = FIRST_GROUP + groups::GROUPS.len();
const BENCH_PAGE: usize = CONTROLS_PAGE + 1;
const PAGE_COUNT: usize = BENCH_PAGE + 1;

/// The benchmark's lengths, in seconds.
const BENCH_LENGTHS: [u32; 4] = [30, 60, 120, 180];

const AIM_SENS_STEPS: &[f32] = &[
    0.0004, 0.0006, 0.0008, 0.0010, 0.0012, 0.0015, 0.0018, 0.0022, 0.0026, 0.0030, 0.0040, 0.0050,
    0.0060,
];

const STICK_SENS_STEPS: &[f32] = &[0.045, 0.075, 0.100, 0.135, 0.175, 0.220, 0.280, 0.350];

#[derive(Clone, Copy, Debug)]
enum ControlRow {
    AimSensitivity,
    StickSensitivity,
    InvertY,
    SprintMode,
    KeyboardDriving,
    VehicleAutoCenter,
    NativeActions,
    WheelWeaponSwitch,
    PromptStyle,
    Bind(usize),
    ResetDefaults,
}

fn control_rows() -> Vec<ControlRow> {
    let mut rows = vec![
        ControlRow::AimSensitivity,
        ControlRow::StickSensitivity,
        ControlRow::InvertY,
        ControlRow::SprintMode,
        ControlRow::KeyboardDriving,
        ControlRow::VehicleAutoCenter,
        ControlRow::NativeActions,
        ControlRow::WheelWeaponSwitch,
        ControlRow::PromptStyle,
    ];
    for i in 0..mnk::CONTROLS.len() {
        rows.push(ControlRow::Bind(i));
    }
    rows.push(ControlRow::ResetDefaults);
    rows
}

fn nearest_idx(steps: &[f32], cur: f32) -> usize {
    steps
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - cur).abs().total_cmp(&(*b - cur).abs()))
        .map_or(0, |(i, _)| i)
}

#[derive(Clone, Copy, Debug)]
struct Rebind {
    control_idx: usize,
    /// Wait for the Enter/A press that started rebinding to be released first.
    wait_release: bool,
}

pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per page: the option the cursor is on and the first one shown.
    cursor: [usize; PAGE_COUNT],
    top: [usize; PAGE_COUNT],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default on settings pages).
    edit: Option<usize>,
    /// While listening for a key or Mouse1..Mouse5 click to rebind.
    rebind: Option<Rebind>,
    /// Swallow keys until all keys are released after a rebind finishes.
    rebind_swallow: bool,
    /// What was held at the last poll.
    held: u32,
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    /// Closed, and the title gets nothing until all is let go.
    swallow: bool,
    /// A line for the next panel (status / feedback note).
    note: Option<String>,
    /// The benchmark's length, an index into [`BENCH_LENGTHS`].
    bench_len: usize,
    /// "Quit game" was chosen once: chosen again, the game ends.
    quit_armed: bool,
    /// While a value shows live: the one before, for B to put back.
    edit_from: Option<(usize, Pick)>,
}

impl Default for Menu {
    fn default() -> Menu {
        Menu {
            open: false,
            // The first group of options (picture) the first time.
            page: FIRST_GROUP,
            cursor: [0; PAGE_COUNT],
            top: [0; PAGE_COUNT],
            edit: None,
            rebind: None,
            rebind_swallow: false,
            held: 0,
            repeat: None,
            swallow: false,
            note: None,
            bench_len: 1,
            quit_armed: false,
            edit_from: None,
        }
    }
}

/// The options of group page `page`, by index into the state's, in the
/// launcher's groups (`groups`); one given at the launch alone shows
/// locked.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    let Some(group) = page.checked_sub(FIRST_GROUP).filter(|g| *g < groups::GROUPS.len()) else { return Vec::new() };
    let mut list: Vec<usize> = (0..s.opts.len())
        .filter(|&i| groups::of(s.opts[i].def.key).0 == group && !s.opts[i].def.ini_only())
        .collect();
    // What is given at the launch alone first.
    list.sort_by_key(|&i| !s.opts[i].def.at_launch());
    list
}

fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// Hide Native when the active profile, output or backend cannot use it.
/// Recheck on confirmation too, in case the backend changed while editing.
fn hidden(def: &larp_game::settings::Setting, index: usize) -> bool {
    matches!(def.target, Target::UpscalerScale)
        && pick(index).is_some_and(|i| def.choices[i].value == 1.0)
        && !larp_gpu::dlss::native_available()
}

/// The next choice from `from` by `step` (1 or `n - 1`) of `n`, past those
/// the menu leaves out.
fn step_choice(def: &larp_game::settings::Setting, from: usize, step: usize, n: usize) -> usize {
    let mut at = from;
    for _ in 0..n {
        at = (at + step) % n;
        if !hidden(def, at) {
            break;
        }
    }
    at
}

/// The menu's share of a poll of the input (without raw keyboard keys).
pub fn input(held: u32, anything: bool) -> bool {
    input_with_keys(held, anything, &[])
}

/// The menu's share of a poll of the input: `held` actions, `anything` pressed,
/// and `raw_vks` (currently held keyboard virtual keys for live key rebinding).
/// Returns true if the title is to get no input from this poll.
pub fn input_with_keys(held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return false;
    };

    // While listening for a rebind, capture the next keyboard key or Mouse1..Mouse5 click.
    if s.menu.open
        && let Some(mut rb) = s.menu.rebind
    {
        if rb.wait_release {
            mnk::set_capturing_rebind(false);
            let _ = mnk::take_rebind_mouse_vk();
            if (held & CONFIRM) == 0 && raw_vks.is_empty() {
                rb.wait_release = false;
                s.menu.rebind = Some(rb);
                mnk::set_capturing_rebind(true);
            }
            s.menu.held = held;
            return true;
        }
        let is_modifier = |vk: u8| matches!(vk, 0x10..=0x12 | 0xA0..=0xA5);
        let key_vk = mnk::take_rebind_mouse_vk()
            .or_else(|| raw_vks.iter().copied().find(|&vk| vk != 0 && !is_modifier(vk)))
            .or_else(|| raw_vks.iter().copied().find(|&vk| vk != 0));
        if let Some(vk) = key_vk {
            mnk::set_capturing_rebind(false);
            if vk == 0x79 /* VK_F10 */ {
                close(s);
                s.menu.held = held;
                return true;
            }
            s.menu.rebind = None;
            s.menu.rebind_swallow = true;
            let meta = mnk::CONTROLS[rb.control_idx];
            if vk == 0x1B /* Esc */ {
                s.menu.note = Some("Rebind cancelled.".to_owned());
            } else if vk == 0x2E /* Delete */ {
                s.menu.note = Some(match mnk::set_binding(meta.key, None) {
                    Ok(path) => format!(
                        "Cleared {} (saved {}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Cleared {}, could not save ({e}).", meta.label),
                });
            } else {
                let name = mnk::vk_name(vk);
                s.menu.note = Some(match mnk::set_binding(meta.key, Some(vk)) {
                    Ok(path) => format!(
                        "Bound {} -> {name} ({}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not bind {} -> {name} ({e}).", meta.label),
                });
            }
            show(s);
        }
        s.menu.held = held;
        return true;
    }

    if s.menu.open && s.menu.rebind_swallow {
        let _ = mnk::take_rebind_mouse_vk();
        if raw_vks.is_empty() && held == 0 {
            s.menu.rebind_swallow = false;
        }
        s.menu.held = held;
        return true;
    }

    let pressed = held & !s.menu.held;
    s.menu.held = held;
    if pressed & FIRST_PERSON != 0
        && let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FirstPerson)
    {
        change(s, o, Some(usize::from(!crate::firstperson::on())));
        if s.menu.open {
            show(s);
        }
    }
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            close(s);
            sound::play(Sound::Back);
        } else {
            s.menu.open = true;
            s.menu.swallow = false;
            s.menu.quit_armed = false;
            show(s);
            sound::play(Sound::Open);
        }
        return true;
    }
    if !s.menu.open {
        if s.menu.swallow && anything {
            return true;
        }
        s.menu.swallow = false;
        return false;
    }
    let now = Instant::now();
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        let before = (s.menu.page, s.menu.cursor, s.menu.edit, s.menu.rebind.is_some(), s.menu.quit_armed);
        act_on(s, act);
        let after = (s.menu.page, s.menu.cursor, s.menu.edit, s.menu.rebind.is_some(), s.menu.quit_armed);
        let sound = if !s.menu.open {
            Some(Sound::Back)
        } else if before.0 != after.0 {
            Some(Sound::Tick)
        } else if before.2.is_some() && after.2.is_none() {
            Some(if act & BACK != 0 { Sound::Back } else { Sound::Select })
        } else if before.2 != after.2 {
            Some(if before.2.is_none() { Sound::Select } else { Sound::Tick })
        } else if before.1 != after.1 {
            Some(Sound::Move)
        } else if (!before.3 && after.3) || (!before.4 && after.4) || act & CONFIRM != 0 {
            Some(Sound::Select)
        } else {
            None
        };
        if let Some(sound) = sound {
            sound::play(sound);
        }
        if s.menu.open {
            show(s);
        }
    }
    true
}

fn close(s: &mut State) {
    mnk::set_capturing_rebind(false);
    s.menu.open = false;
    s.menu.edit = None;
    s.menu.rebind = None;
    s.menu.rebind_swallow = false;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = true;
    s.menu.quit_armed = false;
    // A value being tried, not kept: the one before goes back.
    if let Some((o, from)) = s.menu.edit_from.take() {
        change(s, o, from);
    }
    overlay::screen::hide_menu();
}

fn control_choice_count(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => AIM_SENS_STEPS.len(),
        ControlRow::StickSensitivity => STICK_SENS_STEPS.len(),
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::WheelWeaponSwitch => 2,
        ControlRow::SprintMode => mnk::SprintMode::ALL.len(),
        ControlRow::VehicleAutoCenter => 3,
        ControlRow::PromptStyle => mnk::PromptMode::ALL.len(),
        ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_current_idx(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => nearest_idx(AIM_SENS_STEPS, mnk::aim_sensitivity()),
        ControlRow::StickSensitivity => nearest_idx(STICK_SENS_STEPS, mnk::stick_sensitivity()),
        ControlRow::InvertY => usize::from(mnk::invert_y()),
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .iter()
            .position(|&m| m == mnk::sprint_mode())
            .unwrap_or(0),
        ControlRow::KeyboardDriving => usize::from(mnk::keyboard_driving_setting()),
        ControlRow::VehicleAutoCenter => match mnk::vehicle_auto_center_mode() {
            AutoCenterMode::Off => 0,
            AutoCenterMode::Auto => 1,
            AutoCenterMode::On => 2,
        },
        ControlRow::NativeActions => usize::from(mnk::native_actions_enabled()),
        ControlRow::WheelWeaponSwitch => usize::from(mnk::wheel_weapon_switch_enabled()),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .iter()
            .position(|&m| m == mnk::prompt_mode())
            .unwrap_or(0),
        ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_choice_text(row: ControlRow, idx: usize) -> String {
    match row {
        ControlRow::AimSensitivity => {
            format!("{:.4}", AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)])
        }
        ControlRow::StickSensitivity => {
            format!("{:.3}", STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)])
        }
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::WheelWeaponSwitch => {
            if idx != 0 { "on" } else { "off" }.to_owned()
        }
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::VehicleAutoCenter => match idx {
            0 => "off",
            1 => "auto (1.5s)",
            _ => "on",
        }
        .to_owned(),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::Bind(_) | ControlRow::ResetDefaults => String::new(),
    }
}

fn apply_control_choice(s: &mut State, row: ControlRow, idx: usize) {
    let file_label = |p: &std::path::Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bindings.ini")
            .to_owned()
    };
    let res = match row {
        ControlRow::AimSensitivity => {
            let v = AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)];
            mnk::set_aim_sensitivity(v).map(|p| format!("AimSensitivity -> {v:.4} ({})", file_label(&p)))
        }
        ControlRow::StickSensitivity => {
            let v = STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)];
            mnk::set_stick_sensitivity(v).map(|p| format!("Sensitivity -> {v:.3} ({})", file_label(&p)))
        }
        ControlRow::InvertY => {
            let on = idx != 0;
            mnk::set_invert_y(on).map(|p| {
                format!("InvertY -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::SprintMode => {
            let mode = mnk::SprintMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_sprint_mode(mode)
                .map(|p| format!("SprintMode -> {} ({})", mode.as_str(), file_label(&p)))
        }
        ControlRow::KeyboardDriving => {
            let on = idx != 0;
            mnk::set_keyboard_driving(on).map(|p| {
                format!("KeyboardDriving -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::VehicleAutoCenter => {
            let mode = match idx {
                0 => AutoCenterMode::Off,
                1 => AutoCenterMode::Auto,
                _ => AutoCenterMode::On,
            };
            mnk::set_vehicle_auto_center_mode(mode)
                .map(|p| format!("VehicleAutoCenter -> {} ({})", mode.as_str(), file_label(&p)))
        }
        ControlRow::NativeActions => {
            let on = idx != 0;
            mnk::set_native_actions_enabled(on).map(|p| {
                format!("NativeActions -> {} ({})", if on { "on" } else { "off" }, file_label(&p))
            })
        }
        ControlRow::WheelWeaponSwitch => {
            let on = idx != 0;
            mnk::set_wheel_weapon_switch_enabled(on).map(|p| {
                format!(
                    "WheelWeaponSwitch -> {} ({})",
                    if on { "on" } else { "off" },
                    file_label(&p)
                )
            })
        }
        ControlRow::PromptStyle => {
            let mode = mnk::PromptMode::ALL.get(idx).copied().unwrap_or_default();
            mnk::set_prompt_mode(mode).map(|p| {
                format!("Prompts -> {} (next start, {})", mode.as_str(), file_label(&p))
            })
        }
        ControlRow::Bind(_) | ControlRow::ResetDefaults => return,
    };
    s.menu.note = Some(match res {
        Ok(msg) => msg,
        Err(e) => format!("Could not save bindings.ini ({e})."),
    });
}

fn act_on_controls(s: &mut State, act: u32) {
    let list = control_rows();
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let Some(&row) = list.get(at) else { return };
    s.menu.note = None;

    if let Some(e) = s.menu.edit {
        let n = control_choice_count(row).max(1);
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            apply_control_choice(s, row, e);
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }

    if act & UP != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + 1) % list.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = (s.menu.page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = (s.menu.page + 1) % PAGE_COUNT;
    } else if act & CONFIRM != 0 {
        if !mnk::enabled() {
            s.menu.note = Some("Mouse & Keyboard inactive (check Enabled=1 or bindings.ini syntax).".to_owned());
            return;
        }
        match row {
            ControlRow::Bind(i) => {
                s.menu.rebind = Some(Rebind { control_idx: i, wait_release: true });
                return;
            }
            ControlRow::ResetDefaults => {
                s.menu.note = Some(match mnk::reset_defaults() {
                    Ok(p) => format!(
                        "Reset controls to defaults ({}).",
                        p.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not reset bindings.ini ({e})."),
                });
            }
            _ => s.menu.edit = Some(control_current_idx(row)),
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }

    scroll(s);
}

fn act_on(s: &mut State, act: u32) {
    let page = s.menu.page;
    match page {
        GAME_PAGE => return act_on_game(s, act),
        CONTROLS_PAGE => return act_on_controls(s, act),
        BENCH_PAGE => return act_on_bench(s, act),
        _ => {}
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let Some(&o) = list.get(at) else { return };
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        let def = s.opts[o].def;
        let n = def.choices.len() + 1;
        let tried = if act & (UP | LEFT) != 0 {
            Some(step_choice(def, e, n - 1, n))
        } else if act & (DOWN | RIGHT) != 0 {
            Some(step_choice(def, e, 1, n))
        } else {
            None
        };
        if let Some(next) = tried {
            s.menu.edit = Some(next);
            // Shown at once where it can be: the game behind the side
            // panel shows what the value does.
            if live(s, o) {
                s.menu.edit_from.get_or_insert((o, s.opts[o].wanted));
                change(s, o, pick(next));
            }
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            s.menu.edit_from = None;
            if !hidden(def, e) {
                change(s, o, pick(e));
            }
        } else if act & BACK != 0 {
            s.menu.edit = None;
            if let Some((_, from)) = s.menu.edit_from.take() {
                change(s, o, from);
            }
        }
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = (at + 1) % list.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = (page + PAGE_COUNT - 1) % PAGE_COUNT;
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = (page + 1) % PAGE_COUNT;
    } else if act & CONFIRM != 0 && s.opts[o].def.at_launch() {
        s.menu.note = Some("Locked while the game runs: change it in the GEN-LARP launcher before you start the game.".to_owned());
    } else if act & CONFIRM != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(format!(
                    "Fixed by {var} in the environment: not changed here."
                ))
            }
            None => {
                let opt = &s.opts[o];
                let current = index(opt.wanted);
                // A saved Native may have come from a different profile.
                // Open on the effective choice without overwriting the file.
                s.menu.edit = Some(if hidden(opt.def, current) {
                    index(opt.def.choices.iter().position(|c| c.text == "quality"))
                } else {
                    current
                });
            }
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
    scroll(s);
}

/// Whether a change of option `o` shows at once (a live preview).
fn live(s: &State, o: usize) -> bool {
    let opt = &s.opts[o];
    opt.env.is_none() && !opt.def.at_launch() && matches!(opt.when(s.live), When::Now | When::Reset)
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    opt.wanted = to;
    let text = to.map_or("default", |i| def.choices[i].text);
    s.file.set(def.key, text, def.page);
    let saved = match save(&s.path, &s.file.text()) {
        Ok(()) => format!("written to {}", s.path.display()),
        Err(e) => format!("not written to {} ({e})", s.path.display()),
    };
    let opt = &mut s.opts[o];
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, to.map(|i| def.choices[i].value));
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        opt.text(to)
    );
}

fn control_row_view(r: ControlRow) -> (&'static str, String, &'static str, &'static str) {
    match r {
        ControlRow::AimSensitivity => (
            "Aim sensitivity",
            format!("{:.4}", mnk::aim_sensitivity()),
            "now",
            "1:1 native mouse sensitivity (rad/count). Hotkeys: [ / ] adjust live.",
        ),
        ControlRow::StickSensitivity => (
            "Stick sensitivity",
            format!("{:.3}", mnk::stick_sensitivity()),
            "now",
            "Mouse-to-right-stick speed (used on weapon wheel and Alt RightStickMouse).",
        ),
        ControlRow::InvertY => (
            "Invert Y",
            if mnk::invert_y() { "on" } else { "off" }.to_owned(),
            "now",
            "Invert vertical 1:1 mouse aiming.",
        ),
        ControlRow::SprintMode => (
            "Sprint mode",
            mnk::sprint_mode().as_str().to_owned(),
            "now",
            "Optional Auto-Sprint mode: tap (auto-tap A), holda (hold A), click/hold (LS for Standard FPS).",
        ),
        ControlRow::KeyboardDriving => (
            "Keyboard driving",
            if mnk::keyboard_driving_setting() { "on" } else { "off" }.to_owned(),
            "now",
            "W/S gas/brake, Shift/Ctrl lean, Space handbrake (boats keep jump), Q/E aircraft yaw. F5 toggles.",
        ),
        ControlRow::VehicleAutoCenter => (
            "Vehicle auto-center",
            match mnk::vehicle_auto_center_mode() {
                AutoCenterMode::Off => "off",
                AutoCenterMode::Auto => "auto (1.5s)",
                AutoCenterMode::On => "on",
            }
            .to_owned(),
            if crate::vehicle::auto_center_hook_active() { "now" } else { "next start" },
            "Vehicle follow camera: auto (1.5s mouse hold), off (never), or on (stock). F8 cycles live.",
        ),
        ControlRow::NativeActions => (
            "Native PC actions",
            if mnk::native_actions_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Surgical GTA VI native controls: wheel weapon switch, H headlights, G quick-throw, X shoulder, Ctrl dive, RMB car aim.",
        ),
        ControlRow::WheelWeaponSwitch => (
            "Wheel weapon switch",
            if mnk::wheel_weapon_switch_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Scroll wheel cycles weapons on foot and items inside Weapon Wheel (Map zoom and Menus unaffected).",
        ),
        ControlRow::PromptStyle => (
            "Button prompts",
            mnk::prompt_mode().as_str().to_owned(),
            "next start",
            "On-screen icon style: auto (PC key caps with bindings.ini), keys, xbox, or playstation.",
        ),
        ControlRow::Bind(i) => {
            let m = mnk::CONTROLS[i];
            (m.label, mnk::format_binding(m.key), "rebind", m.about)
        }
        ControlRow::ResetDefaults => (
            "Reset controls to defaults",
            "press A".to_owned(),
            "now",
            "Restore all default Mouse & Keyboard settings and bindings in bindings.ini.",
        ),
    }
}

/// The tabs, in order: the game, the launcher's five groups, the controls
/// and the benchmark.
fn tabs() -> Vec<String> {
    let mut t = vec!["Game".to_owned()];
    t.extend(groups::GROUPS.iter().map(|g| g.1.to_owned()));
    t.push("Controls".to_owned());
    t.push("Benchmark".to_owned());
    t
}

fn hints(s: &State) -> Vec<(String, String)> {
    let h = |b: &str, w: &str| (b.to_owned(), w.to_owned());
    if s.menu.rebind.is_some() {
        vec![h("Esc", "Cancel"), h("Del", "Clear")]
    } else if s.menu.edit.is_some() {
        vec![h("‹ ›", "Try"), h("A", "Keep"), h("B", "Undo")]
    } else {
        vec![h("A", "Select"), h("B", "Close"), h("LB", "RB  Tabs")]
    }
}

fn screen(s: &State, heading: String, sub: String, items: Vec<Item>, cursor: usize, details: Details) -> Screen {
    Screen {
        tabs: tabs(),
        tab: s.menu.page,
        heading,
        sub,
        items,
        cursor,
        top: s.menu.top[s.menu.page],
        details,
        hints: hints(s),
    }
}

fn file_line(s: &State) -> String {
    format!("Saved in {}", s.path.display())
}

/// The rows of the Game tab.
#[derive(Clone, Debug)]
enum GameRow {
    Resume,
    /// What this run uses: a name, its value, and whether it is fixed
    /// until the next start (the resolution).
    Info(String, String, bool),
    Quit,
}

fn game_rows() -> Vec<GameRow> {
    // What the launcher started this run with, set there alone (the
    // options of the other tabs are not repeated here).
    let mut rows = vec![GameRow::Resume];
    if let Ok(run) = std::env::var("GEN_LARP_RUN") {
        for part in run.split('|') {
            if let Some((k, v)) = part.split_once('=') {
                let (k, v) = (k.trim(), v.trim());
                if matches!(k, "Fullscreen" | "FG Unlocker") {
                    continue;
                }
                rows.push(GameRow::Info(k.to_owned(), v.to_owned(), false));
            }
        }
    }
    rows.push(GameRow::Info("FG Unlocker".to_owned(), larp_gpu::streamline::mfg_unlocker_status().to_owned(), false));
    rows.push(GameRow::Quit);
    rows
}

fn show_game(s: &State) {
    let rows = game_rows();
    let at = s.menu.cursor[GAME_PAGE].min(rows.len() - 1);
    let items = rows
        .iter()
        .map(|r| match r {
            GameRow::Resume => Item { label: "Resume game".into(), action: true, ..Item::default() },
            GameRow::Quit => Item {
                label: if s.menu.quit_armed { "Quit game: press A again".into() } else { "Quit game".into() },
                action: true,
                ..Item::default()
            },
            GameRow::Info(k, v, locked) => Item { label: k.clone(), value: v.clone(), fixed: *locked, ..Item::default() },
        })
        .collect();
    let details = match &rows[at] {
        GameRow::Resume => Details {
            title: "Resume game".into(),
            about: "Close the menu and go back to the game. F10 opens and closes the menu at any time.".into(),
            ..Details::default()
        },
        GameRow::Quit => Details {
            title: "Quit game".into(),
            about: "Close the game and go back to the GEN-LARP launcher. Progress since your last save is lost. Alt+F10 also quits, from anywhere.".into(),
            effect: Some((
                if s.menu.quit_armed { "Press A again to quit now".into() } else { "Asks once more before quitting".into() },
                if s.menu.quit_armed { Ink::Bad } else { Ink::Warn },
            )),
            ..Details::default()
        },
        GameRow::Info(k, v, locked) => Details {
            title: k.clone(),
            about: if k == "FG Unlocker" {
                "Lets DLSS frame generation make 3x and 4x on RTX 40 cards: choose them with Frame Generation on the Picture tab. Turned on or off in the GEN-LARP launcher (Picture & Upscaling), before the game starts.".to_owned()
            } else {
                format!("This run plays with {k}: {v}.")
            },
            effect: Some(if *locked {
                ("Locked while the game runs: change it in the GEN-LARP launcher before you start the game".into(), Ink::Warn)
            } else {
                ("Set in the GEN-LARP launcher before the game starts".into(), Ink::Dim)
            }),
            ..Details::default()
        },
    };
    let details = Details { note: s.menu.note.clone().map(|n| (n, Ink::Accent)), ..details };
    overlay::screen::show_menu(screen(s, "Game".into(), "What the launcher started this run with, and leaving it.".into(), items, at, details));
}

fn act_on_game(s: &mut State, act: u32) {
    let rows = game_rows();
    let at = s.menu.cursor[GAME_PAGE].min(rows.len() - 1);
    let armed = std::mem::take(&mut s.menu.quit_armed);
    s.menu.note = None;
    if act & UP != 0 {
        s.menu.cursor[GAME_PAGE] = (at + rows.len() - 1) % rows.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[GAME_PAGE] = (at + 1) % rows.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = PAGE_COUNT - 1;
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = 1;
    } else if act & BACK != 0 {
        close(s);
        return;
    } else if act & CONFIRM != 0 {
        match &rows[at] {
            GameRow::Resume => {
                close(s);
                return;
            }
            GameRow::Quit if armed => {
                println!("settings       menu: quit the game");
                sound::play(sound::Sound::Back);
                std::thread::sleep(Duration::from_millis(250));
                std::process::exit(0);
            }
            GameRow::Quit => s.menu.quit_armed = true,
            GameRow::Info(_, _, true) => {
                s.menu.note = Some("The resolution is chosen in the GEN-LARP launcher before the game starts.".into());
            }
            GameRow::Info(..) => {}
        }
    }
    scroll(s);
}

const BENCH_ROWS: usize = 2;

fn show_bench(s: &State) {
    let at = s.menu.cursor[BENCH_PAGE].min(BENCH_ROWS - 1);
    let running = bench::running();
    let length = BENCH_LENGTHS[s.menu.bench_len.min(BENCH_LENGTHS.len() - 1)];
    let choosing = s.menu.edit.filter(|_| at == 1);
    let items = vec![
        Item { label: if running { "Stop benchmark".into() } else { "Start benchmark".into() }, action: true, ..Item::default() },
        Item {
            label: "Length".into(),
            value: format!("{} s", choosing.map_or(length, |e| BENCH_LENGTHS[e])),
            choosing: choosing.map(|e| (e, BENCH_LENGTHS.len())),
            ..Item::default()
        },
    ];
    let mut details = Details {
        title: "Benchmark".into(),
        about: format!(
            "Closes the menu, counts down from three, then records every frame for {length} seconds while you play or stand still. Drive the same street each time to compare settings. The result shows on screen when the run ends."
        ),
        file: "Results: GEN-LARP\\USERDATA\\benchmarks".into(),
        note: s.menu.note.clone().map(|n| (n, Ink::Accent)),
        ..Details::default()
    };
    if running {
        details.effect = Some(("A run is going on now".into(), Ink::Bad));
    }
    overlay::screen::show_menu(screen(s, "Benchmark".into(), "Simple and quick: play, and see how it runs.".into(), items, at, details));
}

fn act_on_bench(s: &mut State, act: u32) {
    let at = s.menu.cursor[BENCH_PAGE].min(BENCH_ROWS - 1);
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        let n = BENCH_LENGTHS.len();
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            s.menu.bench_len = e;
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[BENCH_PAGE] = (at + BENCH_ROWS - 1) % BENCH_ROWS;
    } else if act & DOWN != 0 {
        s.menu.cursor[BENCH_PAGE] = (at + 1) % BENCH_ROWS;
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = BENCH_PAGE - 1;
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = GAME_PAGE;
    } else if act & BACK != 0 {
        close(s);
    } else if act & CONFIRM != 0 {
        if at == 1 {
            s.menu.edit = Some(s.menu.bench_len);
        } else if bench::running() {
            bench::cancel();
            s.menu.note = Some("Benchmark stopped.".into());
        } else {
            let length = BENCH_LENGTHS[s.menu.bench_len.min(BENCH_LENGTHS.len() - 1)];
            close(s);
            bench::start(length);
        }
    }
}

fn show_controls(s: &State) {
    let list = control_rows();
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let items = list
        .iter()
        .enumerate()
        .map(|(i, &item)| {
            let selected = i == at;
            let (label, value, _, _) = control_row_view(item);
            if selected && s.menu.rebind.is_some() {
                return Item { label: label.to_owned(), value: "Press a key…".into(), choosing: Some((0, 1)), ..Item::default() };
            }
            if let Some(e) = s.menu.edit.filter(|_| selected) {
                return Item {
                    label: label.to_owned(),
                    value: control_choice_text(item, e),
                    choosing: Some((e, control_choice_count(item).max(1))),
                    ..Item::default()
                };
            }
            let action = matches!(item, ControlRow::ResetDefaults);
            Item { label: label.to_owned(), value, action, ..Item::default() }
        })
        .collect();
    let (title, _, when, about) = list.get(at).map_or(("", String::new(), "", ""), |&i| control_row_view(i));
    let effect_text = if s.menu.rebind.is_some() {
        "Press any key or Mouse1..Mouse5 to bind. Esc cancels; Delete clears.".to_owned()
    } else if let Some(ControlRow::Bind(i)) = list.get(at).copied() {
        format!("Default: {}. Applies at once.", mnk::CONTROLS[i].default_text)
    } else if when == "next start" {
        "Takes effect at the next start".to_owned()
    } else {
        "Applies at once. Hotkeys: F5 on-foot, F6 cursor, F8 auto-center, [ ] sensitivity.".to_owned()
    };
    let effect_ink = if s.menu.rebind.is_some() || when == "next start" { Ink::Warn } else { Ink::Good };
    let file = match mnk::bindings_path() {
        Some(p) => format!("Saved in {}", p.display()),
        None => "Inactive: Mouse & Keyboard disabled (LARP_MNK=0, Enabled=0, or invalid bindings.ini).".to_owned(),
    };
    let details = Details {
        title: title.to_owned(),
        about: about.to_owned(),
        effect: Some((effect_text, effect_ink)),
        state: String::new(),
        note: s.menu.note.clone().map(|n| (n, Ink::Accent)),
        file,
        figures: Vec::new(),
    };
    overlay::screen::show_menu(screen(
        s,
        "Controls".into(),
        "Live mouse & keyboard (set the game's Controls preset to Classic).".into(),
        items,
        at,
        details,
    ));
}

/// The menu as it stands, shown from the next present.
fn show(s: &State) {
    let page = s.menu.page;
    match page {
        GAME_PAGE => return show_game(s),
        CONTROLS_PAGE => return show_controls(s),
        BENCH_PAGE => return show_bench(s),
        _ => {}
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let name = |o: &Opt| groups::of(o.def.key).1.map_or(o.def.label, |n| n.0);
    let items = list
        .iter()
        .enumerate()
        .map(|(i, &o)| {
            let opt = &s.opts[o];
            let selected = i == at;
            let label = name(opt).to_owned();
            if opt.def.at_launch() {
                // The resolution this run renders at is the launcher's (LARP_RESOLUTION),
                // not the title's own figure, which stays its console size.
                let run = (opt.def.key == "resolution").then(|| std::env::var("LARP_RESOLUTION").ok()).flatten();
                let value = run.unwrap_or_else(|| opt.text(opt.running));
                return Item { label, value, fixed: true, ..Item::default() };
            }
            match (&opt.env, s.menu.edit.filter(|_| selected)) {
                (Some((text, _)), _) => Item { label, value: text.clone(), fixed: true, ..Item::default() },
                (None, Some(e)) => Item {
                    label,
                    value: opt.text(pick(e)),
                    choosing: Some((e, opt.def.choices.len() + 1)),
                    ..Item::default()
                },
                (None, None) => Item { label, value: opt.text(opt.wanted), changed: opt.wanted.is_some(), ..Item::default() },
            }
        })
        .collect();
    let mut details = Details { file: file_line(s), ..Details::default() };
    if let Some(o) = list.get(at).map(|&o| &s.opts[o]) {
        details.title = name(o).to_owned();
        details.about = groups::of(o.def.key).1.map_or(o.def.about, |n| n.1).to_owned();
        if o.def.at_launch() {
            details.effect = Some((
                "Locked while the game runs: change it in the GEN-LARP launcher before you start the game".into(),
                Ink::Warn,
            ));
        } else if let (Some((text, _)), Some(var)) = (&o.env, o.def.env) {
            details.effect = Some((format!("Fixed by {var}={text} in the environment"), Ink::Warn));
        } else {
            let when = o.when(s.live);
            let now = matches!(when, When::Now | When::Reset);
            details.effect = Some(match (s.menu.edit.is_some(), now) {
                (true, true) => ("Live: the game shows it now. A keeps it, B puts back the last value".to_owned(), Ink::Good),
                (true, false) => (format!("{}: A sets it", file::when(when)), Ink::Warn),
                _ => (file::when(when), if now { Ink::Good } else { Ink::Warn }),
            });
            details.state = if o.wanted != o.running && !now {
                format!("This run: {}.", o.text(o.running))
            } else {
                super::ours_status(o.def.target)
            };
        }
        if s.manager.is_none() && o.def.target.in_block() {
            details.note = Some(("No hooks for this build: the title's settings are not changed.".into(), Ink::Bad));
        }
    }
    if let Some(n) = &s.menu.note {
        details.note = Some((n.clone(), Ink::Accent));
    }
    let (full, _) = groups::GROUPS[page - FIRST_GROUP];
    let sub = format!("{}  ·  the same settings as the GEN-LARP launcher", list.len());
    overlay::screen::show_menu(screen(s, full.to_owned(), sub, items, at, details));
}

/// Keeps the cursor of the page shown among the rows shown.
fn scroll(s: &mut State) {
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every option of the launcher's catalog is one of the game's, but
    /// the launcher's own (the panels' look, read from the environment).
    #[test]
    fn the_launchers_groups_name_the_games_options() {
        for (key, group, _, _) in groups::OPTIONS.iter().filter(|o| !matches!(o.0, "menu_theme" | "perf_corner")) {
            assert!(larp_game::settings::SETTINGS.iter().any(|s| s.key == *key), "{key}");
            assert!(usize::from(*group) < groups::GROUPS.len(), "{key}");
        }
    }
}
