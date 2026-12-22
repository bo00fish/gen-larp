//! The menu's sounds, the GEN-LARP launcher's: soft chimes made here from
//! sine waves (nothing recorded), played by Windows' `PlaySound` from
//! memory, apart from the title's own audio.

use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub(super) enum Sound {
    /// The cursor moved.
    Move,
    /// A value or a tab changed.
    Tick,
    /// Something chosen or set.
    Select,
    /// Backed out, or the menu closed.
    Back,
    /// The menu opened.
    Open,
}

const RATE: u32 = 48_000;
/// How loud, of full scale.
const VOLUME: f32 = 0.55;

fn partial(buf: &mut [f32], freq: f32, start: f32, amp: f32, tau: f32) {
    let first = (start * RATE as f32) as usize;
    for (i, s) in buf.iter_mut().enumerate().skip(first) {
        let t = (i - first) as f32 / RATE as f32;
        let attack = (t / 0.003).min(1.0);
        *s += amp * attack * (-t / tau).exp() * (std::f32::consts::TAU * freq * t).sin();
    }
}

fn make(sound: Sound) -> Vec<f32> {
    let len = |s: f32| vec![0.0f32; (s * RATE as f32) as usize];
    let mut b;
    match sound {
        Sound::Move => {
            b = len(0.09);
            partial(&mut b, 2093.0, 0.0, 0.10, 0.016);
            partial(&mut b, 4186.0, 0.0, 0.025, 0.008);
        }
        Sound::Tick => {
            b = len(0.07);
            partial(&mut b, 1568.0, 0.0, 0.09, 0.012);
            partial(&mut b, 3136.0, 0.0, 0.02, 0.006);
        }
        Sound::Select => {
            b = len(0.5);
            partial(&mut b, 1318.5, 0.0, 0.11, 0.09);
            partial(&mut b, 2637.0, 0.0, 0.02, 0.05);
            partial(&mut b, 1975.5, 0.06, 0.12, 0.14);
            partial(&mut b, 3951.0, 0.06, 0.02, 0.06);
        }
        Sound::Back => {
            b = len(0.4);
            partial(&mut b, 1975.5, 0.0, 0.08, 0.07);
            partial(&mut b, 1318.5, 0.05, 0.09, 0.11);
        }
        Sound::Open => {
            b = len(0.7);
            for (f, at) in [(783.99, 0.0), (1046.5, 0.05), (1318.5, 0.10), (1975.5, 0.15)] {
                partial(&mut b, f, at, 0.07, 0.18);
            }
        }
    }
    b
}

/// A WAV file (16-bit mono) of `samples`.
fn wav(samples: &[f32]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        let v = (s * VOLUME * 32767.0).clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn sounds() -> &'static [Vec<u8>; 5] {
    static SOUNDS: OnceLock<[Vec<u8>; 5]> = OnceLock::new();
    SOUNDS.get_or_init(|| [Sound::Move, Sound::Tick, Sound::Select, Sound::Back, Sound::Open].map(|s| wav(&make(s))))
}

/// Plays `sound` (in place of one playing). `LARP_MENU_SOUNDS=0` keeps the
/// menu quiet.
pub(super) fn play(sound: Sound) {
    static QUIET: OnceLock<bool> = OnceLock::new();
    if *QUIET.get_or_init(|| cfg!(test) || std::env::var("LARP_MENU_SOUNDS").is_ok_and(|v| v.trim() == "0")) {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        let bytes = &sounds()[sound as usize];
        // SAFETY: a whole WAV image in memory that lives as long as the
        // process, as an asynchronous play of it needs.
        unsafe { PlaySoundW(bytes.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    }
}
