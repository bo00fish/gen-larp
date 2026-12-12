//! Starting the game: the game's language, the shader cache's warm-up and
//! the engine's run, on a thread of their own that tells the window how it
//! goes. The launcher's window is hidden when the engine shows its first
//! frame and comes back when the game ends.

use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::config::{Map, opt};
use crate::paths::Paths;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub enum Event {
    Progress { stage: String, percent: Option<f32>, detail: String },
    Shaders,
    /// The game's window, made inside the launcher's (`embed: window=`).
    Embedded(isize),
    /// The engine shows its first frame: the game's window fills the
    /// launcher's (or, with a window of its own, the launcher hides).
    Shown,
    /// The game ended, or never started: `close` if the launcher is to
    /// close now.
    Done { message: String, failed: bool, close: bool },
}

pub struct Launch {
    pub events: Receiver<Event>,
    pub cancel: Arc<AtomicBool>,
    /// Set by the window once its music is stopped for the game: the
    /// launcher fades out only then (a hidden window draws no frames, so
    /// it could not stop it after).
    pub quiet: Arc<AtomicBool>,
}

pub struct Request {
    pub engine: Map,
    pub game_exe: PathBuf,
    /// Only the warm-up, forced, without running the game.
    pub rewarm_only: bool,
    pub window: isize,
    /// What the run is started with, for the game's menu (`GEN_LARP_RUN`).
    pub summary: String,
}

pub fn start(paths: Arc<Paths>, req: Request, ctx: egui::Context) -> Launch {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let quiet = Arc::new(AtomicBool::new(false));
    let quiet_set = quiet.clone();
    std::thread::Builder::new()
        .name("launch".into())
        .spawn(move || {
            let out = Out { tx, ctx: ctx.clone(), quiet: quiet_set };
            let window = req.window;
            let result = run(&paths, &req, &stop, &out);
            let (message, failed, close) = match result {
                Ok(Ended { message, close }) => (message, false, close),
                Err(e) if stop.load(Ordering::Relaxed) => (format!("Launch stopped. {e}").trim().to_owned(), false, false),
                Err(e) => (format!("Launch failed: {e}"), true, false),
            };
            if !close {
                show_window(window, true);
            }
            out.send(Event::Done { message, failed, close });
        })
        .expect("a thread for the launch");
    Launch { events: rx, cancel, quiet }
}

struct Out {
    tx: Sender<Event>,
    ctx: egui::Context,
    quiet: Arc<AtomicBool>,
}

impl Out {
    fn send(&self, e: Event) {
        let _ = self.tx.send(e);
        self.ctx.request_repaint();
    }
    fn progress(&self, stage: &str, percent: Option<f32>, detail: impl Into<String>) {
        self.send(Event::Progress { stage: stage.to_owned(), percent, detail: detail.into() });
    }
}

struct Ended {
    message: String,
    close: bool,
}

fn run(paths: &Paths, req: &Request, stop: &AtomicBool, out: &Out) -> Result<Ended, String> {
    let eng = &req.engine;
    if req.rewarm_only {
        warm(paths, eng, true, stop, out)?;
        return Ok(Ended { message: "Shader cache rebuilt.".into(), close: false });
    }
    apply_language(paths, eng, stop, out)?;
    nvidia_profile(paths, out);
    if opt(eng, "shaderWarmup", "auto") != "skip" {
        out.progress("Checking the shader cache", Some(0.10), "");
        warm(paths, eng, opt(eng, "shaderWarmup", "auto") == "force", stop, out)?;
    }
    if stop.load(Ordering::Relaxed) {
        return Err(String::new());
    }
    out.progress("Starting GTA VI", Some(0.96), "Starting the GEN-LARP engine");
    play(paths, req, stop, out)
}

/// The NVIDIA driver's shader heap setting for the engine (`larp-gpu`
/// `nvprofile.rs`): without it the game is reported to crash on NVIDIA's
/// driver. `gen-larp-engine nvprofile` sets it (exit 0), or says it needs
/// administrator rights (exit 2): then it runs once more elevated, one UAC
/// prompt. Done once; a marker in the data folder keeps later starts quiet.
fn nvidia_profile(paths: &Paths, out: &Out) {
    let marker = paths.home.join("nvprofile-set.txt");
    if marker.is_file() {
        return;
    }
    out.progress("Setting up the NVIDIA driver profile", Some(0.06), "Once: the shader heap setting");
    let code = Command::new(&paths.engine)
        .arg("nvprofile")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .ok()
        .and_then(|s| s.code());
    let set = match code {
        Some(0) => true,
        Some(2) => elevated(&paths.engine, "nvprofile") == Some(0),
        _ => false,
    };
    if set {
        let _ = std::fs::write(&marker, "the NVIDIA shader heap setting is set\n");
    }
}

/// Runs `exe arg` as administrator (UAC), hidden, and waits: its exit code.
fn elevated(exe: &Path, arg: &str) -> Option<u32> {
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide(arg);
    // SAFETY: a zeroed SHELLEXECUTEINFOW is valid; its strings outlive the call.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.nShow = 0;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return None;
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        let ok = GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        ok.then_some(code)
    }
}

// === The engine's environment ===

fn command(paths: &Paths, eng: &Map, args: &[String]) -> Command {
    let mut c = Command::new(&paths.engine);
    c.args(args).current_dir(&paths.root).creation_flags(CREATE_NO_WINDOW);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for dir in [&paths.cache, &paths.data, &paths.logs, &paths.study] {
        let _ = std::fs::create_dir_all(dir);
    }
    c.env("LARP_CACHE_DIR", &paths.cache).env("LARP_DATA_DIR", &paths.data);
    c.env("LARP_VODKA_SHADERS", opt(eng, "shaderSet", "mixed"));
    c.env_remove("LARP_FRAME_RATE").env_remove("LARP_RESOLUTION").env_remove("FORGE_RENDER_PARENT");
    // The resolution is given at the launch alone (the game makes its
    // window and buffers once): the launcher's choice, else the game's own.
    // "default" is the native size of the screen the launcher (and so the game) is on, not
    // the title's console size (3840x2160).
    let larp = crate::config::load_larp(paths);
    let chosen = larp.get("resolution").filter(|v| !v.is_empty() && v.as_str() != "default").cloned();
    let native = || {
        window_of(std::process::id()).and_then(monitor_of).map(|[l, t, r, b]| format!("{}x{}", r - l, b - t))
    };
    // Ultrawide (VI-Ultrawide, built into the engine) patches the game for
    // the monitor's own size: the game is given that size too.
    let ultrawide = opt(eng, "ultrawide", "off") == "on";
    let size = if ultrawide { native().or(chosen) } else { chosen.or_else(native) };
    if let Some(size) = size {
        c.env("LARP_RESOLUTION", size);
    }
    if ultrawide {
        c.env("LARP_ULTRAWIDE", "1");
    } else {
        c.env_remove("LARP_ULTRAWIDE");
    }
    let set_or_remove = |c: &mut Command, key: &str, value: Option<&str>| {
        match value {
            Some(v) => c.env(key, v),
            None => c.env_remove(key),
        };
    };
    let cores = opt(eng, "cores", "free");
    set_or_remove(&mut c, "LARP_CORES", (cores != "default").then_some(cores.as_str()));
    let workers = opt(eng, "recording_threads", "8");
    set_or_remove(&mut c, "LARP_SUBRENDER_WORKERS", (workers != "default").then_some(workers.as_str()));
    set_or_remove(&mut c, "LARP_PERF_OVERLAY", (opt(eng, "benchmarkOverlay", "off") == "on").then_some("1"));
    set_or_remove(&mut c, "LARP_HDR", (opt(eng, "hdrOutput", "off") == "on").then_some("1"));
    // Removed diagnostics: never passed on, even if set on the PC.
    c.env_remove("LARP_CARD_TIMES").env_remove("GENESIS_DRED").env_remove("LARP_D3D12_DRED");
    c.env("LARP_PROMPTS", opt(eng, "buttonPrompts", "auto"));
    c.env("LARP_DS_TRIGGERS", if opt(eng, "dsTriggers", "on") == "on" { "1" } else { "0" });
    let wants_dlss5 = std::fs::read_to_string(&paths.settings_ini)
        .is_ok_and(|t| t.to_ascii_lowercase().contains("upscaler = dlss5"));
    let dlss5 = paths.root.join("dlss5");
    let dlss = if wants_dlss5 && dlss5.join("nvngx_dlss.dll").is_file() { dlss5 } else { paths.root.join("dlss") };
    if dlss.is_dir() {
        c.env("LARP_DLSS_PATH", &dlss);
    }
    // DLSS 5 is NVIDIA's neural rendering model, run by the engine on the
    // finished picture: loaded whenever the player has put the model
    // (nvngx_dlssnr.dll, never shipped with GEN-LARP) in dlss5\ beside
    // GEN-LARP's forwarder, whatever the upscaler and console profile, so
    // that F10 > Picture > DLSS 5 strength works in every case (off there
    // leaves it idle).
    let neural = paths.root.join("dlss5").join("nvngx_dlssnr.dll").is_file()
        && paths.root.join("dlss5").join("nvngx.dll_gen-larp-dlssnr.dll").is_file();
    set_or_remove(&mut c, "LARP_DLSSNR", neural.then_some("1"));
    let fsr = paths.root.join("fsr");
    if fsr.is_dir() {
        c.env("LARP_FSR_PATH", &fsr);
    }
    let mfg = paths.root.join("mfg").join("MFGUnlocker.dll");
    // Loaded whenever the FG Unlocker option is on, frame generation on or off at the
    // start: frame generation can be turned on later in F10, and 3x/4x need it loaded.
    if mfg.is_file() && opt(eng, "fgUnlocker", "on") == "on" {
        c.env("LARP_MFG_UNLOCKER", &mfg);
        quiet_unlocker(&paths.root.join("RTX40MFG-UI.ini"));
    }
    let shaders = paths.root.join("shader-replace");
    if shaders.is_dir() {
        c.env("LARP_SHADER_REPLACE", &shaders);
    }
    c.env("GENESIS_REPORT", paths.study.join("game_scarlett_master-run.md"));
    c
}

/// The MFG Unlocker's own overlay stays hidden: its first-start menu, its
/// pinned frame-rate and latency readouts (GEN-LARP's F9 pill shows both
/// frame rates) and its notes when a key changes a setting. Its menu key
/// still opens it. Other lines of its file are kept.
fn quiet_unlocker(ini: &Path) {
    const SET: [(&str, &str, &str); 4] = [
        ("Overlay", "FirstLaunchMenuShown", "1"),
        ("Overlay", "PinnedFps", "0"),
        ("Overlay", "PinnedLatency", "0"),
        ("Keybinds", "ShowNote", "0"),
    ];
    let text = std::fs::read_to_string(ini).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for (section, key, value) in SET {
        let head = format!("[{section}]");
        let start = match lines.iter().position(|l| l.trim().eq_ignore_ascii_case(&head)) {
            Some(i) => i,
            None => {
                lines.push(head);
                lines.len() - 1
            }
        };
        let end = lines[start + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| start + 1 + i);
        let line = format!("{key}={value}");
        match lines[start + 1..end].iter().position(|l| l.split('=').next().is_some_and(|k| k.trim().eq_ignore_ascii_case(key))) {
            Some(i) => lines[start + 1 + i] = line,
            None => lines.insert(end, line),
        }
    }
    let _ = std::fs::write(ini, lines.join("
") + "
");
}

/// Lines of the child's output and error, to `on_line`, until both close.
fn read_lines(child: &mut Child) -> Receiver<String> {
    let (tx, rx) = channel();
    if let Some(o) = child.stdout.take() {
        let tx = tx.clone();
        std::thread::spawn(move || BufReader::new(o).lines().map_while(Result::ok).for_each(|l| drop(tx.send(l))));
    }
    if let Some(e) = child.stderr.take() {
        std::thread::spawn(move || BufReader::new(e).lines().map_while(Result::ok).for_each(|l| drop(tx.send(l))));
    }
    rx
}

/// "a/b (p%)" after `tag` in `line`: (a, b, p).
fn counted(line: &str, tag: &str) -> Option<(u64, u64, f32)> {
    let rest = &line[line.find(tag)? + tag.len()..];
    let rest = rest.trim_start();
    let (a, rest) = rest.split_once('/')?;
    let (b, rest) = rest.trim_start().split_once(char::is_whitespace).unwrap_or((rest, ""));
    let p = rest.trim_start().strip_prefix('(')?.split_once('%')?.0;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?, p.trim().parse().ok()?))
}

fn warm(paths: &Paths, eng: &Map, force: bool, stop: &AtomicBool, out: &Out) -> Result<(), String> {
    let args: Vec<String> = if force { vec!["warm".into(), "--force".into()] } else { vec!["warm".into()] };
    let mut child = command(paths, eng, &args).spawn().map_err(|e| format!("the engine did not start ({e})"))?;
    let lines = read_lines(&mut child);
    let mut music = false;
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(String::new());
        }
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                if line.to_ascii_lowercase().contains("saved stamp matched") {
                    out.progress("Shader cache ready", Some(0.92), "");
                } else if let Some((a, b, p)) = counted(&line, "warm: shaders") {
                    if !std::mem::replace(&mut music, true) {
                        out.send(Event::Shaders);
                    }
                    out.progress("Translating shaders", Some(0.12 + p / 100.0 * 0.36), format!("{a} / {b}"));
                } else if let Some((a, b, p)) = counted(&line, "warm:") {
                    if !std::mem::replace(&mut music, true) {
                        out.send(Event::Shaders);
                    }
                    out.progress("Building pipelines", Some(0.48 + p / 100.0 * 0.44), format!("{a} / {b}"));
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if child.try_wait().ok().flatten().is_some() {
                    // Drain what is left, then stop.
                    while lines.recv_timeout(Duration::from_millis(50)).is_ok() {}
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("the shader warm-up ended with code {}", status.code().unwrap_or(-1)));
    }
    Ok(())
}

// === Arabic ===

const ARABIC_FILES: [&str; 7] =
    ["winmm.dll", "dxgi.dll", "gtavi_ar_dict.bin", "gtavi_ar_font.cfx", ".meerab-gtavi.json", ".meerab-menyoo.json", ".genesis-ar-stamp.txt"];

/// Meerab's Arabic installer (معراب - تثبيت تعريب GTA VI.exe): the one the player chose in
/// the launcher (`arabicInstaller`), else the one found beside GEN-LARP or above it. It is
/// Meerab's work, not GEN-LARP's (its licence forbids passing it on), so each player
/// downloads it from Meerab and shows the launcher where it is, once.
pub fn arabic_installer(paths: &Paths, eng: &Map) -> Option<PathBuf> {
    let chosen = PathBuf::from(opt(eng, "arabicInstaller", ""));
    [chosen, paths.arabic_installer.clone()].into_iter().find(|p| p.is_file())
}

fn apply_language(paths: &Paths, eng: &Map, stop: &AtomicBool, out: &Out) -> Result<(), String> {
    let bin = &paths.root;
    if opt(eng, "gameLanguage", "en") != "ar" {
        if ["winmm.dll", "gtavi_ar_dict.bin", "dxgi.dll"].iter().any(|f| bin.join(f).exists()) {
            out.progress("Restoring English", Some(0.06), "Removing the Arabic text");
            for f in ARABIC_FILES {
                let _ = std::fs::remove_file(bin.join(f));
            }
            let _ = std::fs::remove_dir_all(bin.join("menyooStuff"));
        }
        return Ok(());
    }
    let font = opt(eng, "arabicFont", "default");
    let scale = opt(eng, "arabicScale", "1.00");
    let stamp_file = bin.join(".genesis-ar-stamp.txt");
    let stamp = format!("v3-clean|{font}|{scale}");
    let ready = ["winmm.dll", "gtavi_ar_dict.bin", "gtavi_ar_font.cfx"].iter().all(|f| bin.join(f).exists())
        && !bin.join("dxgi.dll").exists()
        && std::fs::read_to_string(&stamp_file).is_ok_and(|s| s.trim() == stamp);
    if ready {
        return Ok(());
    }
    // Without Meerab's installer the game plays in English (the launcher asks for it when
    // Arabic is chosen); no error.
    let Some(installer) = arabic_installer(paths, eng) else {
        out.progress("Arabic installer not chosen", Some(0.06), "Playing in English: choose Meerab's installer in Settings");
        return Ok(());
    };
    out.progress("Applying Arabic", Some(0.08), format!("Font {font}, scale {scale}x"));
    let stage = paths.cache.join("arabic-stage");
    let stage_bin = stage.join("bin");
    std::fs::create_dir_all(&stage_bin).map_err(|e| e.to_string())?;
    let marker = stage_bin.join("larp.exe");
    if !marker.exists() {
        std::fs::copy(&paths.engine, &marker).map_err(|e| e.to_string())?;
    }
    let mut child = Command::new(&installer)
        .args(["/quiet", "/install"])
        .arg(&stage)
        .args(["/font", &font, "/scale", &scale, "/menulang", "ar", "/openkey", "F7"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    while child.try_wait().ok().flatten().is_none() {
        if stop.load(Ordering::Relaxed) || started.elapsed() > Duration::from_secs(45) {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    for f in ["winmm.dll", "gtavi_ar_dict.bin", "gtavi_ar_font.cfx", ".meerab-gtavi.json"] {
        let s = stage_bin.join(f);
        if s.exists() {
            std::fs::copy(&s, bin.join(f)).map_err(|e| e.to_string())?;
        }
    }
    for f in ["dxgi.dll", ".meerab-menyoo.json"] {
        let _ = std::fs::remove_file(bin.join(f));
    }
    let _ = std::fs::remove_dir_all(bin.join("menyooStuff"));
    let _ = std::fs::write(&stamp_file, stamp);
    Ok(())
}

// === The game ===

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// A visible top window of process `pid`.
/// Whether `window` (0: not known yet) is the window in front.
pub fn in_front(window: isize) -> bool {
    // SAFETY: a plain query.
    window == 0 || unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as isize == window
}

pub fn window_of(pid: u32) -> Option<isize> {
    struct Find {
        pid: u32,
        found: HWND,
    }
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` is the `Find` passed below, alive through the call.
        let find = unsafe { &mut *(data as *mut Find) };
        let mut owner = 0u32;
        // SAFETY: a window given by the enumeration.
        unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
        if owner == find.pid && unsafe { IsWindowVisible(hwnd) } != 0 {
            find.found = hwnd;
            return 0;
        }
        1
    }
    let mut find = Find { pid, found: std::ptr::null_mut() };
    // SAFETY: the callback reads `find` only during the call.
    unsafe { EnumWindows(Some(each), &mut find as *mut Find as LPARAM) };
    (!find.found.is_null()).then_some(find.found as isize)
}

/// The size of `window`'s inside.
fn client_size(window: isize) -> Option<(i32, i32)> {
    if window == 0 {
        return None;
    }
    // SAFETY: our own window; a plain query.
    let mut r: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetClientRect(window as HWND, &mut r) } != 0;
    (ok && r.right > 0 && r.bottom > 0).then_some((r.right - r.left, r.bottom - r.top))
}

/// While the game is inside the launcher and the launcher is in front, the
/// keyboard goes to the game's window. On the launcher window's thread.
pub fn focus_game(window: isize, game: isize) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
    if window == 0 || game == 0 {
        return;
    }
    // SAFETY: plain calls on our window and the game's inside it.
    unsafe {
        if GetForegroundWindow() as isize == window && IsWindow(game as HWND) != 0 && GetFocus() as isize != game {
            SetFocus(game as HWND);
        }
    }
}

/// The screen the launcher is on (its whole area: left, top, right,
/// bottom), so the game opens on that screen too.
fn monitor_of(window: isize) -> Option<[i32; 4]> {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    if window == 0 {
        return None;
    }
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: our own window; `info` sized above.
    let ok = unsafe { GetMonitorInfoW(MonitorFromWindow(window as HWND, MONITOR_DEFAULTTONEAREST), &mut info) } != 0;
    let r = info.rcMonitor;
    ok.then_some([r.left, r.top, r.right, r.bottom])
}

/// Shows the launcher again, or fades it out over the game's first frame
/// (kept on top while it fades, so the game is revealed beneath it) and
/// hides it.
pub fn show_window(window: isize, show: bool) {
    if window == 0 {
        return;
    }
    let hwnd = window as HWND;
    // SAFETY: our own window's handle.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if show {
            if ex & WS_EX_LAYERED as isize != 0 {
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            }
            SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        } else {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            const STEPS: u32 = 40;
            for i in (0..STEPS).rev() {
                let t = i as f32 / STEPS as f32;
                SetLayeredWindowAttributes(hwnd, 0, (255.0 * t * t * (3.0 - 2.0 * t)) as u8, LWA_ALPHA);
                std::thread::sleep(Duration::from_millis(15));
            }
            ShowWindow(hwnd, SW_HIDE);
            SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
        }
    }
}

fn play(paths: &Paths, req: &Request, stop: &AtomicBool, out: &Out) -> Result<Ended, String> {
    let eng = &req.engine;
    let mut console = opt(eng, "console", "auto");
    if !["auto", "series-s", "series-x"].contains(&console.as_str()) {
        console = "auto".into();
    }
    let mut args: Vec<String> =
        vec!["run".into(), req.game_exe.to_string_lossy().into_owned(), "--execute".into(), "--console".into(), console.clone()];
    let budget = opt(eng, "stream_budget", "default");
    if budget != "default" {
        args.extend(["--stream-budget".into(), budget]);
    }
    args.push("--".into());
    if opt(eng, "skipIntro", "on") != "off" {
        args.push("-skipToIIS".into());
    }

    let event_name = format!("Local\\GenLarpPresent-{}-{}", std::process::id(), crate::game::now());
    let name = wide(&event_name);
    // SAFETY: a new named, manual-reset event; closed below.
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
    let mut cmd = command(paths, eng, &args);
    let summary: Vec<&str> = req.summary.split('|').filter(|l| !l.starts_with("Console profile")).collect();
    cmd.env("GEN_LARP_RUN", format!("Console profile={console}|{}", summary.join("|")));
    cmd.env("FORGE_PRESENT_EVENT", &event_name);
    if let Some([l, t, r, b]) = monitor_of(req.window) {
        cmd.env("GEN_LARP_SCREEN", format!("{l},{t},{r},{b}"));
    }
    // The game's window opens exactly where the launcher's is, its size and
    // its frame (the whole window, borders included, as the game's has the
    // same), with the launcher's title, icon and taskbar button: the
    // launcher's window seems to turn into the game when it is ready.
    // The game is drawn inside the launcher's own window: the engine makes
    // its window a child of ours, hidden (no size) until the launcher has
    // faded to black, then it fills the launcher. No other window opens.
    // Mod menus drawn by ViceHook (Kerosene) show only over a window of the
    // game's own process, never inside ours: with one installed, "auto"
    // gives the game its own window (Settings > Engine > Game Window).
    if req.window != 0 && plays_inside(&opt(eng, "gameWindow", "auto"), &paths.root) {
        cmd.env("GEN_LARP_PARENT", req.window.to_string());
    }

    let log_path = paths.logs.join("play.log");
    if std::fs::metadata(&log_path).is_ok_and(|m| m.len() > 0) {
        let _ = std::fs::copy(&log_path, paths.logs.join("play.prev.log"));
    }
    let mut log = std::fs::File::create(&log_path).ok();

    let mut child = cmd.spawn().map_err(|e| format!("the engine did not start ({e})"))?;
    // The engine puts the game's window in front when it hands over: the
    // launcher, in front now, lets it (frame generation needs the focus).
    // SAFETY: a plain call with the child's process id.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(child.id()) };
    let lines = read_lines(&mut child);
    let started = Instant::now();
    let mut shown_at: Option<Instant> = None;
    let mut alt_f10 = false;
    let mut embedded = false;
    let mut child_window: isize = 0;
    let mut child_size = (0, 0);
    let mut alt_enter = false;
    let mut full = false;
    let code = loop {
        while let Ok(line) = lines.try_recv() {
            if let Some(f) = log.as_mut() {
                let _ = writeln!(f, "{line}");
            }
            // The game's own preparation (its pipelines, made from the cache
            // before its loading screen), shown here while the launcher covers it.
            if shown_at.is_none()
                && let Some((a, b, p)) = counted(&line, "load: pipelines")
            {
                out.progress("Preparing the game", Some(0.96 + p / 100.0 * 0.04), format!("{a} / {b}"));
            }
            if let Some(h) = line.split("embed: window=").nth(1).and_then(|v| v.trim().parse::<isize>().ok()) {
                embedded = true;
                child_window = h;
                out.send(Event::Embedded(h));
            }
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status.code().unwrap_or(-1);
        }
        // SAFETY: plain key state queries.
        let now = unsafe { GetAsyncKeyState(0x12) < 0 && GetAsyncKeyState(0x79) < 0 };
        if (now && !alt_f10) || stop.load(Ordering::Relaxed) {
            stop.store(true, Ordering::Relaxed);
            let _ = child.kill();
        }
        alt_f10 = now;
        if shown_at.is_none() {
            // SAFETY: our event, polled without waiting.
            let presented = !event.is_null() && unsafe { WaitForSingleObject(event, 0) } == WAIT_OBJECT_0;
            // The engine signals once its pipelines are made and the game shows
            // its loading screen; this is only a safety net should it never say so.
            let windowed = started.elapsed() > Duration::from_secs(240) && window_of(child.id()).is_some();
            if presented || windowed {
                shown_at = Some(Instant::now());
                // The game opens in place: the launcher's music stops, then
                // the launcher fades out under the game's window.
                out.send(Event::Shown);
                if !embedded {
                    let asked = Instant::now();
                    while !out.quiet.load(Ordering::Acquire) && asked.elapsed() < Duration::from_millis(1500) {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    show_window(req.window, false);
                    if let Some(w) = window_of(child.id()) {
                        // SAFETY: the game's window, found above.
                        unsafe { SetForegroundWindow(w as HWND) };
                    }
                }
            }
        }
        // The game shows inside once the launcher has faded to black
        // (`app.rs`, `GAME_FADE`), as a console goes from its home to a game.
        if shown_at.is_some_and(|t| t.elapsed() >= crate::app::GAME_FADE) && child_window != 0 {
            // The game inside the launcher keeps the size of the launcher's
            // inside as it is resized or made full screen.
            if let Some(size) = client_size(req.window)
                && size != child_size
            {
                child_size = size;
                // SAFETY: the game's window inside ours; asynchronous.
                unsafe {
                    SetWindowPos(
                        child_window as HWND,
                        HWND_TOP,
                        0,
                        0,
                        size.0,
                        size.1,
                        SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
            // Alt+Enter: the launcher's window (with the game in it) goes
            // full screen, or back.
            // SAFETY: plain key state queries.
            let now = unsafe { GetAsyncKeyState(0x12) < 0 && GetAsyncKeyState(0x0D) < 0 } && in_front(req.window);
            if now && !alt_enter {
                // From the window's state now: full screen already when Play
                // was pressed goes back to the window at the first press.
                full = !out.ctx.input(|i| i.viewport().fullscreen.unwrap_or(full));
                out.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(full));
                out.ctx.request_repaint();
            }
            alt_enter = now;
        }
        std::thread::sleep(Duration::from_millis(if shown_at.is_some() { 50 } else { 100 }));
    };
    while let Ok(line) = lines.recv_timeout(Duration::from_millis(100)) {
        if let Some(f) = log.as_mut() {
            let _ = writeln!(f, "{line}");
        }
    }
    if !event.is_null() {
        // SAFETY: the event made above.
        unsafe { CloseHandle(event) };
    }
    if let Some(at) = shown_at {
        crate::game::add_playtime(paths, at.elapsed().as_secs());
    }
    let stopped = stop.load(Ordering::Relaxed);
    let close = !stopped
        && opt(eng, "afterGameExit", "close") == "close"
        && (shown_at.is_some() || code == 0 || code == 1);
    let message = if stopped {
        "Back from the game.".to_owned()
    } else if code == 0 {
        "Game closed.".to_owned()
    } else {
        format!("The engine ended with code {code}. See logs\\play.log.")
    };
    if code != 0 && code != 1 && !stopped && shown_at.is_none() {
        return Err(message);
    }
    Ok(Ended { message, close })
}

pub fn open(path: &Path) {
    let _ = Command::new("explorer.exe").arg(path).spawn();
}

#[cfg(test)]
mod tests {
    #[test]
    fn warm_lines_are_read() {
        assert_eq!(super::counted("warm: shaders 120/4000 (3%)", "warm: shaders"), Some((120, 4000, 3.0)));
        assert_eq!(super::counted("warm: 55/100 (55%)", "warm:"), Some((55, 100, 55.0)));
        assert_eq!(super::counted("warm: shaders 120/4000 (3%)", "warm:"), None);
        assert_eq!(super::counted("load: pipelines 5000/112388 (4%)", "load: pipelines"), Some((5000, 112388, 4.0)));
    }
}

/// Whether the game plays inside the launcher's window: "launcher" always,
/// "own" never, "auto" unless a ViceHook mod menu is installed (`mods`).
fn plays_inside(choice: &str, root: &std::path::Path) -> bool {
    match choice {
        "launcher" => true,
        "own" => false,
        _ => !root.join("mods").join("ViceHook.dll").exists(),
    }
}

#[cfg(test)]
mod game_window_tests {
    use super::plays_inside;

    #[test]
    fn auto_gives_mod_menus_their_own_window() {
        let dir = std::env::temp_dir().join(format!("gen-larp-gw-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        assert!(plays_inside("auto", &dir));
        assert!(plays_inside("launcher", &dir));
        assert!(!plays_inside("own", &dir));
        std::fs::write(dir.join("mods").join("ViceHook.dll"), b"").unwrap();
        assert!(!plays_inside("auto", &dir));
        assert!(plays_inside("launcher", &dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
