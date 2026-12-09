//! The game: its folder, the check of its files, the art it ships with,
//! and the history of play (time played, last played, last save, last
//! benchmark).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::paths::{Paths, find_up};

pub const EXE: &str = "game_scarlett_master.exe";

/// The folder to use at start: the one chosen last, else one found near
/// the launcher.
pub fn find_folder(paths: &Paths) -> Option<PathBuf> {
    let remembered = std::fs::read_to_string(&paths.remembered_folder)
        .ok()
        .map(|s| PathBuf::from(s.trim().trim_start_matches('\u{feff}')));
    [remembered, Some(find_up(&paths.root, "GTA6.Xbox.v1.0.2.1-CYBERLEEK"))]
        .into_iter()
        .flatten()
        .find(|f| f.join(EXE).is_file())
}

pub fn remember(paths: &Paths, folder: &Path) {
    if let Some(dir) = paths.remembered_folder.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&paths.remembered_folder, folder.to_string_lossy().as_bytes());
}

#[derive(Clone)]
pub struct Verify {
    pub ready: bool,
    pub matching: usize,
    pub mismatched: usize,
    pub missing: usize,
    pub report: String,
}

/// Checks the game's files against the list of their sizes.
pub fn verify(paths: &Paths, folder: &Path) -> Verify {
    let mut v = Verify { ready: false, matching: 0, mismatched: 0, missing: 0, report: String::new() };
    if !folder.join(EXE).is_file() {
        v.report = format!("{EXE} is not in this folder.");
        return v;
    }
    if !paths.engine.is_file() {
        v.report = format!("The GEN-LARP engine is missing: {}", paths.engine.display());
        return v;
    }
    if let Ok(list) = std::fs::read_to_string(paths.assets.join("game-files.tsv")) {
        for line in list.lines() {
            let Some((size, name)) = line.split_once('\t') else { continue };
            let Ok(size) = size.trim().parse::<u64>() else { continue };
            match std::fs::metadata(folder.join(name.trim().replace('/', "\\"))) {
                Err(_) => v.missing += 1,
                Ok(m) if m.len() != size => v.mismatched += 1,
                Ok(_) => v.matching += 1,
            }
        }
    }
    v.ready = v.missing == 0 && v.mismatched == 0;
    v.report = format!("{} files match, {} differ in size, {} missing", v.matching, v.mismatched, v.missing);
    v
}

/// The game's own art, decoded: its splash, a blurred copy for glass, and
/// its square tile.
pub struct Art {
    pub splash: egui::ColorImage,
    pub blurred: egui::ColorImage,
    pub tile: Option<egui::ColorImage>,
}

fn color_image(img: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

pub fn load_art(folder: &Path) -> Option<Art> {
    let splash = image::open(folder.join("xbs_splash.png")).ok()?.to_rgba8();
    let small = image::imageops::resize(&splash, 480, 270, image::imageops::FilterType::Triangle);
    let blurred = image::imageops::blur(&small, 7.0);
    let tile = image::open(folder.join("xbs_logo_480.png")).ok().map(|i| color_image(&i.to_rgba8()));
    Some(Art { splash: color_image(&splash), blurred: color_image(&blurred), tile })
}

// === History ===

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Playtime {
    pub seconds: u64,
    pub sessions: u32,
    /// When play last ended, in seconds since 1970.
    pub last_played: u64,
}

pub fn load_playtime(paths: &Paths) -> Playtime {
    std::fs::read_to_string(&paths.playtime).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn add_playtime(paths: &Paths, seconds: u64) {
    let mut p = load_playtime(paths);
    p.seconds += seconds;
    p.sessions += 1;
    p.last_played = now();
    if let Some(dir) = paths.playtime.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&paths.playtime, serde_json::to_string(&p).unwrap_or_default());
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn mtime(m: &std::fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// When the newest save was written.
pub fn last_save(paths: &Paths) -> Option<u64> {
    fn walk(dir: &Path, best: &mut u64, depth: u32) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() && depth < 8 {
                walk(&e.path(), best, depth + 1);
            } else if m.is_file() {
                *best = (*best).max(mtime(&m));
            }
        }
    }
    let mut best = 0;
    walk(&paths.saves, &mut best, 0);
    (best > 0).then_some(best)
}

/// The last in-game benchmark's result (`benchmarks\latest.txt`, written by
/// the engine): average and 1% low frames per second.
pub struct BenchResult {
    pub avg_fps: f32,
    pub low_fps: f32,
    pub when: u64,
}

pub fn last_benchmark(paths: &Paths) -> Option<BenchResult> {
    let file = paths.benchmarks.join("latest.txt");
    let text = std::fs::read_to_string(&file).ok()?;
    let get = |key: &str| {
        text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_owned()))
    };
    Some(BenchResult {
        avg_fps: get("avg_fps")?.parse().ok()?,
        low_fps: get("low1_fps").and_then(|v| v.parse().ok()).unwrap_or(0.0),
        when: std::fs::metadata(&file).map(|m| mtime(&m)).unwrap_or(0),
    })
}

// === Dates and durations ===

/// Local (year, month, day, hour, minute) of `unix` seconds.
pub fn local(unix: u64) -> (u16, u16, u16, u16, u16) {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = (unix + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    // SAFETY: plain conversions between structures on the stack.
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut here: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&ft, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut here) == 0 {
            return (1970, 1, 1, 0, 0);
        }
        (here.wYear, here.wMonth, here.wDay, here.wHour, here.wMinute)
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "Today, 06:18", "Yesterday, 22:40" or "9 Dec 2026".
pub fn when(unix: u64) -> String {
    let (y, m, d, h, min) = local(unix);
    let today = local(now());
    let yesterday = local(now().saturating_sub(86_400));
    if (y, m, d) == (today.0, today.1, today.2) {
        format!("{}, {h:02}:{min:02}", crate::text::t("Today"))
    } else if (y, m, d) == (yesterday.0, yesterday.1, yesterday.2) {
        format!("{}, {h:02}:{min:02}", crate::text::t("Yesterday"))
    } else {
        format!("{d} {} {y}", MONTHS[usize::from(m.clamp(1, 12) - 1)])
    }
}

/// "42 h 10 m", "12 m".
pub fn duration(seconds: u64) -> String {
    let h = seconds / 3600;
    let m = seconds % 3600 / 60;
    if h > 0 { format!("{h} h {m} m") } else { format!("{m} m") }
}

#[cfg(test)]
mod tests {
    #[test]
    fn durations_read_well() {
        assert_eq!(super::duration(0), "0 m");
        assert_eq!(super::duration(42 * 3600 + 600), "42 h 10 m");
    }
}
