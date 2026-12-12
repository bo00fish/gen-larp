//! Navigation from an Xbox controller (XInput) and the keyboard, turned
//! into the few moves the launcher knows, with held directions repeating.

use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::XboxController::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    PrevTab,
    NextTab,
    Options,
}

const REPEAT_AFTER: Duration = Duration::from_millis(380);
const REPEAT_EVERY: Duration = Duration::from_millis(110);

pub struct Pad {
    held: u16,
    repeat: Option<(u16, Instant)>,
    pub connected: bool,
    checked: Option<Instant>,
}

const STICK: i16 = 16_000;

impl Pad {
    pub fn new() -> Pad {
        Pad { held: 0, repeat: None, connected: false, checked: None }
    }

    /// The buttons held now on the first connected controller, with the
    /// left stick read as the directional pad.
    fn buttons(&mut self) -> u16 {
        // Polling a missing controller is slow: look for one twice a second.
        if !self.connected && self.checked.is_some_and(|t| t.elapsed() < Duration::from_millis(500)) {
            return 0;
        }
        self.checked = Some(Instant::now());
        for user in 0..4 {
            // SAFETY: a state structure on the stack.
            let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
            if unsafe { XInputGetState(user, &mut state) } == 0 {
                self.connected = true;
                let g = state.Gamepad;
                let mut b = g.wButtons;
                if g.sThumbLY > STICK {
                    b |= XINPUT_GAMEPAD_DPAD_UP;
                }
                if g.sThumbLY < -STICK {
                    b |= XINPUT_GAMEPAD_DPAD_DOWN;
                }
                if g.sThumbLX < -STICK {
                    b |= XINPUT_GAMEPAD_DPAD_LEFT;
                }
                if g.sThumbLX > STICK {
                    b |= XINPUT_GAMEPAD_DPAD_RIGHT;
                }
                return b;
            }
        }
        self.connected = false;
        0
    }

    /// The moves since the last poll.
    pub fn poll(&mut self) -> Vec<Nav> {
        let now = Instant::now();
        let held = self.buttons();
        let pressed = held & !self.held;
        self.held = held;
        let mut out = Vec::new();
        let map: [(u16, Nav); 9] = [
            (XINPUT_GAMEPAD_DPAD_UP, Nav::Up),
            (XINPUT_GAMEPAD_DPAD_DOWN, Nav::Down),
            (XINPUT_GAMEPAD_DPAD_LEFT, Nav::Left),
            (XINPUT_GAMEPAD_DPAD_RIGHT, Nav::Right),
            (XINPUT_GAMEPAD_A, Nav::Accept),
            (XINPUT_GAMEPAD_B, Nav::Back),
            (XINPUT_GAMEPAD_LEFT_SHOULDER, Nav::PrevTab),
            (XINPUT_GAMEPAD_RIGHT_SHOULDER, Nav::NextTab),
            (XINPUT_GAMEPAD_START, Nav::Options),
        ];
        for (bit, nav) in map {
            if pressed & bit != 0 {
                out.push(nav);
            }
        }
        let dirs = XINPUT_GAMEPAD_DPAD_UP | XINPUT_GAMEPAD_DPAD_DOWN | XINPUT_GAMEPAD_DPAD_LEFT | XINPUT_GAMEPAD_DPAD_RIGHT;
        match self.repeat {
            _ if pressed & dirs != 0 => {
                let d = pressed & dirs;
                self.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
            }
            Some((d, _)) if held & d == 0 => self.repeat = None,
            Some((d, at)) if now >= at => {
                if let Some((_, nav)) = map.iter().find(|(bit, _)| *bit == d) {
                    out.push(*nav);
                }
                self.repeat = Some((d, now + REPEAT_EVERY));
            }
            _ => {}
        }
        out
    }
}

/// The moves of the keyboard in this frame.
pub fn keys(ctx: &egui::Context) -> Vec<Nav> {
    use egui::Key;
    ctx.input(|i| {
        let mut out = Vec::new();
        for e in &i.events {
            if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                let nav = match key {
                    Key::ArrowUp => Nav::Up,
                    Key::ArrowDown => Nav::Down,
                    Key::ArrowLeft => Nav::Left,
                    Key::ArrowRight => Nav::Right,
                    // Alt+Enter is full screen (`app.rs`), never a press.
                    Key::Enter if modifiers.alt => continue,
                    Key::Enter | Key::Space => Nav::Accept,
                    Key::Escape | Key::Backspace => Nav::Back,
                    Key::Q | Key::PageUp => Nav::PrevTab,
                    Key::E | Key::PageDown => Nav::NextTab,
                    Key::Tab if modifiers.shift => Nav::PrevTab,
                    Key::Tab => Nav::NextTab,
                    _ => continue,
                };
                out.push(nav);
            }
        }
        out
    })
}
