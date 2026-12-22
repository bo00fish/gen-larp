//! Windows HDR only while the game runs (Engine > Windows HDR): turned on
//! for the screen the game plays on before the engine starts, when HDR is
//! asked for in the game's settings (`hdr = on`), and turned off again when
//! the game ends, if the launcher was the one to turn it on. Windows shows
//! the ordinary desktop pale under HDR, so a player may keep it off.
//!
//! Through the display configuration calls Windows' own Settings use:
//! `DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE` (Windows 11 24H2 and later),
//! else `..._SET_ADVANCED_COLOR_STATE`.

use std::time::{Duration, Instant};

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDisplayConfigBufferSizes(flags: u32, paths: *mut u32, modes: *mut u32) -> i32;
    fn QueryDisplayConfig(
        flags: u32,
        paths_n: *mut u32,
        paths: *mut u8,
        modes_n: *mut u32,
        modes: *mut u8,
        topology: *mut u32,
    ) -> i32;
    fn DisplayConfigGetDeviceInfo(packet: *mut u8) -> i32;
    fn DisplayConfigSetDeviceInfo(packet: *mut u8) -> i32;
}

const QDC_ONLY_ACTIVE_PATHS: u32 = 2;
const PATH_SIZE: usize = 72;
const MODE_SIZE: usize = 64;

const GET_SOURCE_NAME: u32 = 1;
const GET_ADVANCED_COLOR_INFO: u32 = 9;
const SET_ADVANCED_COLOR_STATE: u32 = 10;
const GET_ADVANCED_COLOR_INFO_2: u32 = 15;
const SET_HDR_STATE: u32 = 16;

/// A display: its adapter (LUID) and target id, and its GDI name
/// (`\\.\DISPLAY1`), as `MONITORINFOEXW::szDevice` has it.
#[derive(Clone)]
struct Target {
    adapter: [u8; 8],
    id: u32,
    gdi_name: String,
}

/// A device info packet: the header (type, size, adapter, id), then `extra` bytes.
fn packet(kind: u32, adapter: [u8; 8], id: u32, extra: usize) -> Vec<u8> {
    let size = 20 + extra;
    let mut p = vec![0u8; size];
    p[0..4].copy_from_slice(&kind.to_le_bytes());
    p[4..8].copy_from_slice(&(size as u32).to_le_bytes());
    p[8..16].copy_from_slice(&adapter);
    p[16..20].copy_from_slice(&id.to_le_bytes());
    p
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn targets() -> Vec<Target> {
    let (mut n_paths, mut n_modes) = (0u32, 0u32);
    // SAFETY: two counts to fill.
    if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n_paths, &mut n_modes) } != 0 {
        return Vec::new();
    }
    let mut paths = vec![0u8; n_paths as usize * PATH_SIZE];
    let mut modes = vec![0u8; n_modes as usize * MODE_SIZE];
    // SAFETY: buffers sized by the counts just given.
    let got = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut n_paths,
            paths.as_mut_ptr(),
            &mut n_modes,
            modes.as_mut_ptr(),
            std::ptr::null_mut(),
        )
    };
    if got != 0 {
        return Vec::new();
    }
    paths
        .chunks_exact(PATH_SIZE)
        .take(n_paths as usize)
        .map(|p| {
            let mut source = packet(GET_SOURCE_NAME, p[0..8].try_into().unwrap(), word(p, 8), 64);
            // SAFETY: a whole packet of its own size.
            let named = unsafe { DisplayConfigGetDeviceInfo(source.as_mut_ptr()) } == 0;
            let gdi_name = if named {
                let units: Vec<u16> =
                    source[20..84].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                String::from_utf16_lossy(&units).trim_end_matches('\0').to_owned()
            } else {
                String::new()
            };
            Target { adapter: p[20..28].try_into().unwrap(), id: word(p, 28), gdi_name }
        })
        .collect()
}

/// (supported, on) for HDR on `t`, and whether the newer calls answer.
fn state(t: &Target) -> Option<(bool, bool, bool)> {
    let mut p = packet(GET_ADVANCED_COLOR_INFO_2, t.adapter, t.id, 16);
    // SAFETY: a whole packet of its own size.
    if unsafe { DisplayConfigGetDeviceInfo(p.as_mut_ptr()) } == 0 {
        let v = word(&p, 20);
        return Some((v & (1 << 4) != 0, v & (1 << 5) != 0, true));
    }
    let mut p = packet(GET_ADVANCED_COLOR_INFO, t.adapter, t.id, 12);
    // SAFETY: as above.
    if unsafe { DisplayConfigGetDeviceInfo(p.as_mut_ptr()) } == 0 {
        let v = word(&p, 20);
        return Some((v & 1 != 0 && v & (1 << 3) == 0, v & 2 != 0, false));
    }
    None
}

fn set(t: &Target, on: bool, newer: bool) -> bool {
    let kind = if newer { SET_HDR_STATE } else { SET_ADVANCED_COLOR_STATE };
    let mut p = packet(kind, t.adapter, t.id, 4);
    p[20..24].copy_from_slice(&u32::from(on).to_le_bytes());
    // SAFETY: a whole packet of its own size.
    unsafe { DisplayConfigSetDeviceInfo(p.as_mut_ptr()) == 0 }
}

/// Windows HDR turned on for the game; turned off again when dropped.
pub struct ForGame {
    turned_on: Vec<(Target, bool)>,
    /// What was done, for the play log.
    pub note: Option<String>,
}

impl Drop for ForGame {
    fn drop(&mut self) {
        for (t, newer) in &self.turned_on {
            set(t, false, *newer);
        }
    }
}

/// Turns Windows HDR on for the game's screen (`screen`, its GDI name, or
/// every screen when unknown) when `choice` is "auto" and the game asks for
/// HDR; it is turned off again when the result is dropped.
pub fn for_game(choice: &str, game_wants_hdr: bool, screen: Option<&str>) -> ForGame {
    let mut turned_on = Vec::new();
    if choice != "auto" || !game_wants_hdr {
        return ForGame { turned_on, note: None };
    }
    for t in targets() {
        if screen.is_some_and(|s| !t.gdi_name.eq_ignore_ascii_case(s)) {
            continue;
        }
        let Some((supported, on, newer)) = state(&t) else { continue };
        if !supported || on {
            continue;
        }
        if set(&t, true, newer) {
            turned_on.push((t, newer));
        }
    }
    // Windows takes a moment to switch the screen; the engine asks the
    // screen about HDR long after, but its first window comes sooner.
    let asked = Instant::now();
    while !turned_on.is_empty()
        && asked.elapsed() < Duration::from_secs(3)
        && !turned_on.iter().all(|(t, _)| state(t).is_some_and(|s| s.1))
    {
        std::thread::sleep(Duration::from_millis(100));
    }
    let note = (!turned_on.is_empty()).then(|| {
        let names: Vec<&str> = turned_on.iter().map(|(t, _)| t.gdi_name.as_str()).collect();
        format!("launcher: Windows HDR turned on for the game on {} (off again when it ends)", names.join(", "))
    });
    ForGame { turned_on, note }
}

#[cfg(test)]
mod tests {
    #[test]
    fn packets_have_their_header() {
        let p = super::packet(16, [1, 2, 3, 4, 5, 6, 7, 8], 9, 4);
        assert_eq!(p.len(), 24);
        assert_eq!(super::word(&p, 0), 16);
        assert_eq!(super::word(&p, 4), 24);
        assert_eq!(&p[8..16], &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(super::word(&p, 16), 9);
    }

    #[test]
    fn off_or_not_asked_changes_nothing() {
        assert!(super::for_game("leave", true, None).turned_on.is_empty());
        assert!(super::for_game("auto", false, None).turned_on.is_empty());
    }
}

#[cfg(test)]
mod live {
    /// Reads, never changes: `cargo test -p gen-larp-launcher hdr::live -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads this PC's screens"]
    fn screens_and_their_hdr() {
        for t in super::targets() {
            println!("{} id={} state={:?}", t.gdi_name, t.id, super::state(&t));
        }
    }
}
