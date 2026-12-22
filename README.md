<p align="center"><img src="apps/launcher/assets/logo-256.png" width="128" alt="GEN-LARP logo"></p>

<h1 align="center">GEN-LARP</h1>

GEN-LARP runs the Xbox Series version of the game natively on Windows: an
engine (`gen-larp-engine.exe`) and its own launcher (`GEN-LARP.exe`) in one
install.

The name says where it comes from: **GEN** is **Genesis**, this project's
own earlier engine, and **LARP** is the LarpCity engine family it now runs
on. Since 0.2.0 the engine and its picture are those of VODKA 0.9.0, itself
grown from LarpCity's, with GEN-LARP's own parts on top: the launcher, the
look of the in-game menu and the performance pill, weather and time control,
the cinematic filters and the installer.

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
3. Press **Play**. The first start makes the shaders and pipelines once.
   It is long: about half an hour on a Core i5-13400F, more on smaller
   processors. Later starts take about a minute.

## Update

**Already have GEN-LARP? Download only `GEN-LARP-Update-<version>.exe`** and
run it with GEN-LARP closed. It finds your install and replaces what changed.
Your saves, settings and game folder stay. The big Setup is for new players.
A release says so when the shaders have to be made again.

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
- 16 GB of RAM or more; about 10 GB free on the install folder's drive, and
  about 20 GB free on C:, where the NVIDIA driver keeps its own shader cache.
- Turn off MSI Afterburner / RivaTuner while playing: their overlay hooks
  stop the game on its loading screen.

## In the game

| Key | Does |
|---|---|
| **F10** | The menu: picture, HDR, controls, and the Menu tab (weather, time, game speed, quit). Mouse, keys or pad |
| **F9** | The performance pill: FPS, frame time, 1% low, GPU, CPU, RAM, VRAM; again for the full panel |
| **Xbox button** | The menu, as F10 |
| **Alt+F10** | Quit to the launcher |
| **Alt+Enter** | Full screen, or back to the window (in the launcher and in the game) |

A controller works everywhere: **A** to choose, **B** to go back, **LB/RB**
to change tabs.

## Settings worth knowing

- **Settings Shown** (launcher, Engine): *Simple* (default) or *Everything*.
- **Pipelines** (launcher, Engine): *All before playing* (default, no shader
  stutter) or *As needed* (starts sooner, new places stutter once).
- **Ray Reconstruction**, **frame generation** and the **FG Unlocker**
  (3x/4x on RTX 40) are set in the launcher before the game starts.
- Options the engine marks as *untested* (most shadow, reflection, water
  and texture qualities) are left at the game's own values by the profiles:
  pushed past the console's values they break reflections and shadows.

Saves, settings and caches are kept in `USERDATA` inside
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
