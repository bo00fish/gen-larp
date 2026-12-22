//! The title's first-person view, which no control of its reaches
//! (`larp_game::hooks::FirstPerson`): the settings' `first_person`, its
//! row of the menu, or F7.
//!
//! The title's own test for that view is true when its view mode is 2; its
//! camera selector then picks the first-person camera. While the option is
//! on, the mode is kept at 2 from the selector's entry ([`selecting`]),
//! which runs on the title's camera thread; switched off, the value found
//! there is put back. A short black cut, as when the title changes view.
//! The hook: `apps/larp` `hooks.rs` `first_person`.
//!
//! GEN-LARP: a zoom in that view while Z or the right stick's click is held
//! (`first_person_zoom`); with the stick, the right trigger zooms further. The lens is narrowed where the first-person FOV is
//! set (`apps/larp` `first_person_fov.rs`), eased in and out, and the look
//! turns slower by as much.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

const FIRST_PERSON: u32 = 2;

static ON: AtomicBool = AtomicBool::new(false);
/// The mode is ours, and what the title's was.
static HELD: AtomicBool = AtomicBool::new(false);
static SAVED: AtomicU32 = AtomicU32::new(0);

/// The option's value (`crate::settings`).
pub fn set(on: bool) {
    ON.store(on, Ordering::Release);
    larp_gpu::framewarp::set_first_person(on);
}

pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

/// The pad's button that switches the view when held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    Off,
    LeftStick,
    View,
}

static PAD: AtomicU32 = AtomicU32::new(1);

/// The option's value: 0 off, 1 the left stick's click, 2 View.
pub fn set_pad(which: u32) {
    PAD.store(which, Ordering::Relaxed);
}

/// The button now: in a vehicle the left stick's click is the horn, and View stands in.
pub(crate) fn pad_switch(in_vehicle: bool) -> Switch {
    match PAD.load(Ordering::Relaxed) {
        0 => Switch::Off,
        1 if !in_vehicle => Switch::LeftStick,
        _ => Switch::View,
    }
}

/// The most the zoom enlarges, with the right trigger all the way in.
const ZOOM_MOST: f32 = 8.0;
/// How far the right trigger is in while the zoom is held on the pad, as bits.
static ZOOM_PUSH: AtomicU32 = AtomicU32::new(0);

pub(crate) fn push_zoom(push: f32) {
    ZOOM_PUSH.store(push.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

/// `times`, and up to [`ZOOM_MOST`] with the trigger.
fn pushed(times: f32, push: f32) -> f32 {
    times + (ZOOM_MOST - times).max(0.0) * push
}

/// How much the zoom enlarges, as bits; 1 is off.
static ZOOM: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static ZOOM_HELD: AtomicBool = AtomicBool::new(false);
/// The enlargement now, as bits.
static ZOOM_NOW: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
/// When it was shown ([`started_ms`]).
static ZOOM_AT: AtomicU64 = AtomicU64::new(0);

/// The option's value: 1 for off.
pub fn set_zoom(times: f32) {
    ZOOM.store(times.clamp(1.0, 6.0).to_bits(), Ordering::Relaxed);
}

/// Whether the zoom's buttons are the zoom's now.
pub(crate) fn zoom_ready() -> bool {
    on() && f32::from_bits(ZOOM.load(Ordering::Relaxed)) > 1.0
}

pub(crate) fn hold_zoom(held: bool) {
    ZOOM_HELD.store(held, Ordering::Relaxed);
}

/// The enlargement of the last camera frame, for the look's speed: 1 out of
/// the view, or when no first-person frame came for a while (a cutscene, a
/// scope), whatever the zoom was at.
pub(crate) fn zoom_now() -> f32 {
    if !zoom_ready() || started_ms().saturating_sub(ZOOM_AT.load(Ordering::Relaxed)) > 250 {
        return 1.0;
    }
    f32::from_bits(ZOOM_NOW.load(Ordering::Relaxed))
}

/// Says that a first-person frame was drawn enlarged `times`.
pub fn zoom_shown(times: f32) {
    ZOOM_NOW.store(times.to_bits(), Ordering::Relaxed);
    ZOOM_AT.store(started_ms(), Ordering::Relaxed);
}

fn started_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1000
}

/// The enlargement for this frame of the camera, on its thread.
pub fn zoom_frame() -> f32 {
    static LAST: Mutex<Option<(Instant, f32)>> = Mutex::new(None);
    let times = if zoom_ready() { f32::from_bits(ZOOM.load(Ordering::Relaxed)) } else { 1.0 };
    let target = if times > 1.0 && ZOOM_HELD.load(Ordering::Relaxed) {
        pushed(times, f32::from_bits(ZOOM_PUSH.load(Ordering::Relaxed)))
    } else {
        1.0
    };
    let now = Instant::now();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let value = match *last {
        // The camera was not first person for a while: nothing to ease from.
        Some((at, from)) if now.duration_since(at).as_millis() < 500 => eased(from, target, now.duration_since(at).as_secs_f32()),
        _ => eased(1.0, target, 0.0),
    };
    *last = Some((now, value));
    value
}

/// `from` moved toward `target` over `seconds`: most of the way in a fifth
/// of a second, and there once it is close.
fn eased(from: f32, target: f32, seconds: f32) -> f32 {
    let value = target + (from - target) * (-14.0 * seconds.max(0.0)).exp();
    if (value - target).abs() < 0.002 { target } else { value }
}

/// At the entry of the title's camera selector: the view mode at `mode`
/// is made first person while the option is on, and the title's own again
/// once it is off.
///
/// # Safety
/// `mode` is the title's view mode, readable and writable, on the thread
/// that selects the camera.
pub unsafe fn selecting(mode: *mut u32) {
    // SAFETY: the caller's view mode.
    let now = unsafe { mode.read_unaligned() };
    if on() {
        if now != FIRST_PERSON {
            if !HELD.swap(true, Ordering::Relaxed) {
                SAVED.store(now, Ordering::Relaxed);
            }
            // SAFETY: as above.
            unsafe { mode.write_unaligned(FIRST_PERSON) };
        }
    } else if HELD.swap(false, Ordering::Relaxed) {
        // SAFETY: as above.
        unsafe { mode.write_unaligned(SAVED.load(Ordering::Relaxed)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trigger_zooms_from_the_chosen_to_the_most() {
        assert_eq!([pushed(3.0, 0.0), pushed(3.0, 0.5), pushed(3.0, 1.0)], [3.0, 5.5, 8.0]);
        assert_eq!(pushed(6.0, 1.0), 8.0);
    }

    #[test]
    fn the_left_stick_is_the_horn_in_a_vehicle() {
        set_pad(1);
        assert_eq!((pad_switch(false), pad_switch(true)), (Switch::LeftStick, Switch::View));
        set_pad(2);
        assert_eq!(pad_switch(false), Switch::View);
        set_pad(0);
        assert_eq!(pad_switch(true), Switch::Off);
        set_pad(1);
    }

    #[test]
    fn the_zoom_eases_in_and_out_and_settles() {
        assert_eq!(eased(1.0, 3.0, 0.0), 1.0);
        let step = eased(1.0, 3.0, 1.0 / 60.0);
        assert!(step > 1.2 && step < 2.0, "{step}");
        // The same time in one step or many comes to the same place.
        let many = (0..12).fold(1.0, |v, _| eased(v, 3.0, 1.0 / 60.0));
        assert!((many - eased(1.0, 3.0, 0.2)).abs() < 0.01);
        assert_eq!(eased(1.0, 3.0, 1.0), 3.0);
        assert_eq!(eased(3.0, 1.0, 1.0), 1.0);
    }

    #[test]
    fn holds_first_person_and_gives_the_titles_mode_back() {
        let mut mode = 1u32;
        // SAFETY: a u32 of the test's own.
        let mut select = || unsafe {
            selecting(&mut mode);
            mode
        };
        assert_eq!(select(), 1);
        set(true);
        assert_eq!(select(), FIRST_PERSON);
        // Held: a second look does not take 2 for the title's mode.
        assert_eq!(select(), FIRST_PERSON);
        set(false);
        assert_eq!(select(), 1);
        assert_eq!(select(), 1);
    }
}
