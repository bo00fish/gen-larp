//! Where GEN-LARP keeps its files: the engine beside the launcher, and the
//! data, cache and history under `..\USERDATA` (beside the app folder).

use std::path::{Path, PathBuf};

pub struct Paths {
    /// The folder of `GEN-LARP.exe` (and of the engine).
    pub root: PathBuf,
    pub engine: PathBuf,
    /// The launcher's own files: music, the game's file list.
    pub assets: PathBuf,
    /// `..\USERDATA` beside the app (else the old `%LOCALAPPDATA%\GEN-LARP`).
    pub home: PathBuf,
    pub cache: PathBuf,
    pub data: PathBuf,
    pub settings_ini: PathBuf,
    pub settings_backup: PathBuf,
    pub options_ini: PathBuf,
    pub launcher_state: PathBuf,
    pub logs: PathBuf,
    pub study: PathBuf,
    pub arabic_installer: PathBuf,
    pub remembered_folder: PathBuf,
    pub prefs: PathBuf,
    pub playtime: PathBuf,
    pub saves: PathBuf,
    pub benchmarks: PathBuf,
}

/// `name` beside `start` or beside any folder above it; else `start\name`.
pub fn find_up(start: &Path, name: &str) -> PathBuf {
    let mut dir = Some(start);
    while let Some(d) = dir {
        let p = d.join(name);
        if p.exists() {
            return p;
        }
        dir = d.parent();
    }
    start.join(name)
}

impl Paths {
    pub fn new() -> Paths {
        let root = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let launcher = root.join("launcher");
        let assets = if launcher.is_dir() { launcher } else { root.clone() };
        // Data, saves and caches live beside the app (`..\USERDATA`), on the
        // game's drive rather than a full C:; the old `%LOCALAPPDATA%\GEN-LARP`
        // only while that new folder is not there (nothing is lost).
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| root.clone());
        let old_home = local.join("GEN-LARP");
        let new_home = root.parent().map_or_else(|| root.join("USERDATA"), |p| p.join("USERDATA"));
        // An installed copy (the setup makes `USERDATA` in its own folder)
        // keeps everything there.
        let installed = root.join("USERDATA");
        let home = match std::env::var_os("GEN_LARP_HOME") {
            Some(h) if !h.is_empty() => PathBuf::from(h),
            _ if installed.is_dir() => installed,
            _ if new_home.is_dir() || !old_home.is_dir() => new_home,
            _ => old_home,
        };
        let data = home.join("data");
        let title = data.join("7952987A");
        Paths {
            engine: root.join("gen-larp-engine.exe"),
            // 0.2.0: the new engine's caches have a folder of their own. The
            // old one (`cache`) is left as it is for an engine put back.
            cache: home.join("cache-v2"),
            settings_ini: title.join("settings.ini"),
            settings_backup: title.join("settings.ini.high-backup"),
            saves: title.join("saves"),
            options_ini: root.join("options.ini"),
            launcher_state: assets.join("launcher-state.json"),
            logs: root.join("logs"),
            study: root.join("study"),
            arabic_installer: find_up(&root, "Grand Theft Auto VI - تعريب").join("معراب - تثبيت تعريب GTA VI.exe"),
            remembered_folder: home.join("game-folder.txt"),
            prefs: home.join("launcher-prefs.json"),
            playtime: home.join("playtime.json"),
            benchmarks: home.join("benchmarks"),
            data,
            assets,
            home,
            root,
        }
    }
}
