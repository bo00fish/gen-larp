//! GEN-LARP: the launcher. A home screen for the game (its art, its play
//! time, its last save), its settings, and the start of the engine.

#![windows_subsystem = "windows"]

mod app;
mod audio;
mod config;
mod draw;
mod fonts;
mod game;
mod hdr;
mod intro;
mod launch;
mod pad;
mod paths;
mod text;
mod update;

fn main() {
    // DLLs only from System32 (and those the launcher names by path): the
    // launcher's folder holds DLLs meant for the game (build.rs).
    // SAFETY: a plain process setting, before any delay-loaded DLL.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_USER_DIRS, SetDefaultDllDirectories};
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS);
    }
    std::panic::set_hook(Box::new(|info| {
        let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
        let _ = std::fs::write(dir.join("launcher-crash.txt"), format!("{info}\n{}", std::backtrace::Backtrace::force_capture()));
    }));
    // The game's engine shows in this same taskbar button (it sets the same
    // AppUserModelID when it opens in the launcher's place).
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
    }
    let id: Vec<u16> = "GEN-LARP.Launcher".encode_utf16().chain([0]).collect();
    // SAFETY: a nul-terminated wide string, before any window is made.
    unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GEN-LARP")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1100.0, 700.0])
            .with_icon(icon()),
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("GEN-LARP", options, Box::new(|cc| Ok(Box::new(app::App::new(cc))))) {
        let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
        let _ = std::fs::write(dir.join("launcher-crash.txt"), format!("GEN-LARP could not open its window: {e}"));
    }
}

/// The window's and taskbar's icon: the GEN-LARP logo.
fn icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/logo-256.png")).map(|i| i.to_rgba8()).unwrap_or_default();
    egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}
