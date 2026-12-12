//! The launcher's sounds: soft interface sounds made here from sine waves
//! and filtered noise (nothing recorded), and the menu's music.

use std::num::NonZero;
use std::time::Duration;

use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, MixerDeviceSink, Player, Source};

const RATE: u32 = 48_000;

/// The music's loudness, 30 on a scale of 100 as the ear hears it (the
/// ear follows the square of the amplitude, roughly).
const MUSIC_VOLUME: f32 = 0.30 * 0.30;


#[derive(Clone, Copy)]
pub enum Sound {
    /// Focus moved to the next tile or row.
    Move,
    /// A value changed with left or right.
    Tick,
    /// Something chosen.
    Select,
    /// Back out of a page.
    Back,
    /// The game starts: a slow, rising swell.
    Launch,
    /// Not possible.
    Deny,
    /// The launcher's start: a low swell, then glass chimes as the light
    /// crosses the logo.
    Boot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Track {
    Menu,
    Shaders,
    /// The game's own track, from when its cover is first in focus.
    Cover,
}

pub struct Audio {
    sink: MixerDeviceSink,
    music: Option<(Track, Player)>,
    assets: std::path::PathBuf,
    sounds: Vec<Vec<f32>>,
    pub muted: bool,
}

/// A decaying partial: `freq` Hz from `start` seconds, `amp` loud, fading
/// with time constant `tau`, on a 3 ms attack.
fn partial(buf: &mut [f32], freq: f32, start: f32, amp: f32, tau: f32) {
    let first = (start * RATE as f32) as usize;
    for (i, s) in buf.iter_mut().enumerate().skip(first) {
        let t = (i - first) as f32 / RATE as f32;
        let attack = (t / 0.003).min(1.0);
        *s += amp * attack * (-t / tau).exp() * (std::f32::consts::TAU * freq * t).sin();
    }
}

/// Soft noise, low-passed with a cutoff that rises from `from` to `to`
/// Hz, shaped by a swell up to `peak` seconds and a fade after.
fn breath(buf: &mut [f32], amp: f32, from: f32, to: f32, peak: f32) {
    let mut seed: u32 = 0x1234_5678;
    let mut low = 0.0f32;
    let n = buf.len() as f32;
    for (i, s) in buf.iter_mut().enumerate() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let white = (seed >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0;
        let t = i as f32 / RATE as f32;
        let cutoff = from + (to - from) * (i as f32 / n);
        let k = 1.0 - (-std::f32::consts::TAU * cutoff / RATE as f32).exp();
        low += k * (white - low);
        let env = if t < peak { (t / peak).powi(2) } else { (-(t - peak) / 0.35).exp() };
        *s += amp * env * low;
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
            b = len(0.6);
            partial(&mut b, 1318.5, 0.0, 0.11, 0.10);
            partial(&mut b, 2637.0, 0.0, 0.02, 0.05);
            partial(&mut b, 1975.5, 0.06, 0.12, 0.16);
            partial(&mut b, 3951.0, 0.06, 0.02, 0.07);
        }
        Sound::Back => {
            b = len(0.45);
            partial(&mut b, 1975.5, 0.0, 0.08, 0.07);
            partial(&mut b, 1318.5, 0.05, 0.09, 0.12);
        }
        Sound::Launch => {
            b = len(2.6);
            breath(&mut b, 0.12, 300.0, 5000.0, 0.9);
            for (f, at) in [(523.25, 0.55), (783.99, 0.70), (1046.5, 0.85), (1318.5, 1.0), (1975.5, 1.15)] {
                partial(&mut b, f, at, 0.055, 0.7);
            }
        }
        Sound::Boot => {
            b = len(3.6);
            breath(&mut b, 0.09, 200.0, 3200.0, 1.0);
            partial(&mut b, 110.0, 0.2, 0.05, 1.4);
            partial(&mut b, 164.81, 0.35, 0.035, 1.3);
            for (f, at, amp) in [(1318.5, 1.05, 0.05), (1975.5, 1.25, 0.04), (2637.0, 1.45, 0.03), (659.25, 1.4, 0.045)] {
                partial(&mut b, f, at, amp, 0.9);
            }
        }
        Sound::Deny => {
            b = len(0.25);
            partial(&mut b, 330.0, 0.0, 0.12, 0.04);
            partial(&mut b, 311.0, 0.09, 0.12, 0.05);
        }
    }
    b
}

const ALL: [Sound; 7] = [Sound::Move, Sound::Tick, Sound::Select, Sound::Back, Sound::Launch, Sound::Deny, Sound::Boot];

impl Audio {
    pub fn new(assets: &std::path::Path, muted: bool) -> Option<Audio> {
        let mut sink = rodio::DeviceSinkBuilder::open_default_sink().ok()?;
        sink.log_on_drop(false);
        Some(Audio { sink, music: None, assets: assets.to_path_buf(), sounds: ALL.iter().map(|&s| make(s)).collect(), muted })
    }

    pub fn play(&self, sound: Sound) {
        let data = self.sounds[sound as usize].clone();
        let source = SamplesBuffer::new(NonZero::new(1).unwrap(), NonZero::new(RATE).unwrap(), data);
        self.sink.mixer().add(source);
    }

    /// Whether `track`'s file is there (the player puts some of them in).
    pub fn has(&self, track: Track) -> bool {
        self.assets
            .join(match track {
                Track::Menu => "menu-music.mp3",
                Track::Shaders => "shader-music.mp3",
                Track::Cover => "cover-music.mp3",
            })
            .is_file()
    }

    /// Plays `track` (looped, faded in), or nothing with `None` or muted.
    pub fn music(&mut self, track: Option<Track>) {
        let track = track.filter(|_| !self.muted);
        if self.music.as_ref().map(|m| m.0) == track {
            return;
        }
        if let Some((_, old)) = self.music.take() {
            old.stop();
        }
        let Some(track) = track else { return };
        let file = self.assets.join(match track {
            Track::Menu => "menu-music.mp3",
            Track::Shaders => "shader-music.mp3",
            Track::Cover => "cover-music.mp3",
        });
        let Ok(f) = std::fs::File::open(&file) else { return };
        let Ok(decoder) = Decoder::new_looped(std::io::BufReader::new(f)) else { return };
        let player = Player::connect_new(self.sink.mixer());
        player.set_volume(MUSIC_VOLUME);
        player.append(decoder.fade_in(Duration::from_millis(1500)));
        self.music = Some((track, player));
    }
}
