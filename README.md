<p align="center"><img src="apps/launcher/assets/logo-256.png" width="128" alt="GEN-LARP logo"></p>

<h1 align="center">GEN-LARP</h1>

GEN-LARP runs the Xbox Series version of the game natively on Windows: an
engine (`gen-larp-engine.exe`) and its own launcher (`GEN-LARP.exe`) in one
install.

The name says where it comes from: **GEN** is **Genesis**, this project's
own earlier engine, and **LARP** is the LarpCity engine family it now runs
on. GEN-LARP joins LarpCity's faithful translation (lighting, shadows,
global illumination) with VODKA's speed work and water, and keeps what
Genesis built: the launcher, the in-game menu, the benchmark, the
performance pill and the installer.

**This repository and its installer contain no game files, game code, game
assets, saves or keys.** You need your own copy of the Xbox Series game; the
launcher asks for its folder. The project is independent of the game's
developer and publisher.

## Install

1. Download `GEN-LARP-Setup-<version>.exe` from
   [Releases](../../releases) and run it. No administrator rights are
   needed; it installs to `%LOCALAPPDATA%\Programs\GEN-LARP` by default.
2. Start **GEN-LARP** from the desktop or the Start menu and point it to
   your game folder.
3. Press **Play**. The first start prepares the shaders once (the small
   `SHADERS` pill shows how far); later starts are quick.

The first start may ask once for administrator rights: it sets the NVIDIA
driver's shader heap setting for the engine, without which the game is known
to crash on NVIDIA drivers.

Uninstall from Windows Settings → Apps. It asks before deleting your saves,
settings and shader cache.

## Requirements

- Windows 10 (2004) or 11, x64, with an x86-64-v3 CPU (AVX2).
- An NVIDIA GeForce RTX card is recommended (built and tested on an
  RTX 4070); a Direct3D 12 GPU with Shader Model 6.6 and Resource Binding
  Tier 3. Hardware ray tracing needs DXR.
- 16 GB of RAM or more; about 10 GB free on the drive the game's shader
  cache goes to (the install folder).
- Turn off MSI Afterburner / RivaTuner while playing: their overlay hooks
  stop the game on its loading screen.

## In the game

| Key | Does |
|---|---|
| **F10** | The menu: settings grouped as in the launcher, a live preview while you change a value, the benchmark, and quit |
| **F9** | The performance pill: FPS, frame time, 1% low, GPU, CPU, RAM, VRAM |
| **Alt+F10** | Quit to the launcher |
| **Alt+Enter** | Window / borderless full screen |

A controller works everywhere: **A** to choose, **B** to go back, **LB/RB**
to change tabs.

## Settings worth knowing

- **Shader Set** (launcher, Picture): *Merged* (default) takes LarpCity's
  shaders for lighting, shadows and global illumination and VODKA's for the
  rest; *VODKA only* and *LARP only* are there to compare.
- **Ray Reconstruction**, **frame generation** and the **FG Unlocker**
  (3x/4x on RTX 40) are set in the launcher before the game starts.
- Options the engine marks as *untested* (most shadow, reflection, water
  and texture qualities) are left at the game's own values by the profiles:
  pushed past the console's values they break reflections and shadows.

Saves, settings, caches and benchmark results are kept in `USERDATA` inside
the install folder.

## Building from source

Needs the Rust toolchain pinned in `rust-toolchain.toml` (MSVC, x64).

```powershell
cargo build --release -p larp -p gen-larp-launcher   # gen-larp-engine.exe, GEN-LARP.exe
cargo test -p larp-gpu -p larp-hle -p gen-larp-launcher
```

The installer needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) and a
folder with the runtimes (DLSS, FSR, Streamline, the D3D12 Agility SDK):

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1 -Version 0.1.0 -App <folder with the runtimes>
```

| Folder | What |
|---|---|
| `apps/larp` | The engine's program (`gen-larp-engine.exe`) |
| `apps/launcher` | The launcher (`GEN-LARP.exe`), Rust and egui |
| `crates/larp-gpu` | Direct3D 12 host: translation, DLSS / FSR, ray tracing, the in-game overlay |
| `crates/larp-hle` | The console's system calls, settings and the F10 menu |
| `crates/larp-shader` | The shader translator |
| `shaders/replace` | Hand-written replacement shaders |
| `installer` | The setup (Inno Setup script and build script) |

## Credits and licence

GEN-LARP is distributed under **GPL-3.0-or-later** (`LICENSE`). It grew out
of **Genesis**, this project's earlier engine, and is built
on **VODKA** (skuza), **LarpCity / LARP** and **VIctory**, all
GPL-3.0-or-later, and includes **VI-Ultrawide** (outcome) and **MFG Unlocker** by **dashdogy** (MIT, frame generation 3x/4x). See `NOTICE.md`
for what comes from where and the third-party components.
