//! The launcher's system DLLs are loaded when first called (delay-loaded),
//! after `main` has limited the search to System32: the launcher's folder
//! is the game's, and DLLs put there for the game (the Arabic patch's
//! `winmm.dll` proxy) must not load into the launcher, where they crash it.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for dll in ["dwmapi.dll", "uxtheme.dll", "opengl32.dll", "xinput1_4.dll"] {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}");
        }
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
}
