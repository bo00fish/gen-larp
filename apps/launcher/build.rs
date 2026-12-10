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
        icon();
    }
}

/// GEN-LARP.exe's icon (Explorer, shortcuts): `assets/icon.ico` compiled into
/// a resource by the Windows SDK's `rc.exe` and linked in. Without the SDK the
/// exe keeps Windows' default icon (said as a warning).
fn icon() {
    use std::path::PathBuf;
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let rc = std::fs::read_dir(&kits)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .max();
    let Some(rc) = rc else {
        println!("cargo:warning=rc.exe not found: GEN-LARP.exe keeps the default icon");
        return;
    };
    let script = out.join("icon.rc");
    let ico = dir.join("assets").join("icon.ico").display().to_string().replace('\\', "\\\\");
    std::fs::write(&script, format!("1 ICON \"{ico}\"\n")).unwrap();
    let res = out.join("icon.res");
    let ok = std::process::Command::new(rc).arg("/nologo").arg("/fo").arg(&res).arg(&script).status().is_ok_and(|s| s.success());
    if ok {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    } else {
        println!("cargo:warning=rc.exe failed: GEN-LARP.exe keeps the default icon");
    }
}
