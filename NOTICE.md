# GEN-LARP

GEN-LARP is an engine that runs Xbox Series titles natively on Windows,
developed in phases on top of open GPL projects. The program as a whole is
distributed under GPL-3.0-or-later (see `LICENSE`).

## Where its code comes from

- **VODKA** v0.4.13 (skuza), GPL-3.0-or-later: the base of the engine crates
  (`crates/`, `apps/`, `shaders/`) as imported in the first commit.
- **LarpCity / LARP**, GPL-3.0-or-later: the project VODKA is a fork of.
- **VIctory / VIctory-NVIDIA**, GPL-3.0-or-later: the project LARP is a fork of.
- **Genesis Engine** (this project's earlier engine): the launcher's
  first-frame signal and the features added in later phases (its classic
  launcher was replaced by the Rust launcher and is no longer in the tree).

## GEN-LARP's own changes

Every change since the first commit is GEN-LARP's own work; see `git log`.
Phase 1: the GEN-LARP name and `gen-larp-engine.exe`, its own data folder
(now `USERDATA` in the install folder), the launcher from Genesis (`GEN-LARP.exe`), and
the first-frame signal to the launcher (`FORGE_PRESENT_EVENT`).

Phase 2: GEN-LARP's own launcher, written in Rust (`apps/launcher`, built as
`GEN-LARP.exe`): a home screen with the game's own art read from the game's
folder at run time (never copied or shipped), play time and history, settings
and diagnostics pages, controller navigation, Arabic, and interface sounds
synthesized in code. It uses egui/eframe (MIT or Apache-2.0), rodio (MIT or
Apache-2.0), image (MIT or Apache-2.0), rfd (MIT), serde (MIT or Apache-2.0)
and ar-reshaper (MIT).

Phase 2, the game's menu: the F10 menu is drawn full-screen in the
launcher's look (`crates/larp-gpu/src/overlay/screen.rs`, tiny-skia and
fontdue, BSD-3-Clause and MIT/Apache-2.0), grouped as the launcher groups
its options, with a Game tab (what this run plays with, resume, quit), an
in-game benchmark (`overlay/bench.rs`) whose result the launcher shows, a
hint at the start on how to open the menu and quit, and menu sounds made in
code (`crates/larp-hle/src/settings/sound.rs`).

Phase 3: the merged shader set (LarpCity's translation for lighting, global
illumination and the G-buffer, VODKA's replacements for the rest; launcher
option Shader Set), ray-tracing compaction copies kept in a slab of their own
instead of dropped, DLSS 5 treated as DLSS, the NVIDIA shader heap profile set
by the launcher, profiles that leave the untested options at the game's
values, the minimalist performance and shader pills, and the installer
(`installer/`, Inno Setup).

Phase 4 (0.1.8), speed: VODKA 0.4.14's City CPU Pack, ported from VODKA
(skuza, GPL-3.0-or-later; itself from LarpCity pull requests #3859, #3746,
#4648, #3635 and the Bandaid Tier 1 pack): the 8-shard fed graphics heap,
the pager's refusal backoff and 256 MB arena keep, Intel `clzero` zeroing
loops patched into native code at load, multi-threaded row-band texture
detile, libdeflate decompression (`crates/larp-deflate`, libdeflate 1.27 by
Eric Biggers, MIT, `third-party/libdeflate-1.27/COPYING`), libopus
(`crates/larp-opus`, Opus 1.5.2, BSD-3-Clause,
`third-party/opus-1.5.2/COPYING`) and a constant-time XMA code table. All
CPU cores by default (thread placement `free`). Also from LarpCity: the
title's fence wait on WaitOnAddress (#4477), lock-free buffer object bounds
(e81f3a05, #1537) and joined memory placeholders (6e5e6785, #2392).

Phase 4 (0.1.8), DLSS 5: NVIDIA's neural rendering model, run by the engine
on the finished picture before the HUD (`crates/larp-gpu/src/dlss.rs`,
module `nr`). How the model is started and called (the NGX snippet entry
points, the parameters, and a forwarder library whose name contains
`nvngx.dll`, here `crates/larp-dlssnr-fwd`) follows **OptiScaler-DLSSNR**
by **Dagherbou** (GPL-3.0). The idea of compositing the model's change by
light and colour comes from **RenoDX** by **clshortfuse**, and running the
model on the finished, graded picture from **Veyra**. GEN-LARP's code is
its own; NVIDIA's model file (`nvngx_dlssnr.dll`) is not shipped: each
player adds it (`dlss5\README.txt`).

Phase 4 (0.1.9): the launcher covers the start until the title's pipelines
are made (the game's windows cloaked until then), the picture scaled to the
monitor by an area filter when it is bigger, and a launcher toggle for the
built-in VI-Ultrawide by **outcome** (MIT, from VODKA 0.4.13). GEN-LARP's
own code.

Phase 5 (0.1.18), the F10 Menu tab (`crates/larp-hle/src/trainer.rs`,
`settings/menu/world.rs`): how the game's script functions are found (the id
each handler writes) and run once per game frame follows **ViceHook** by
**Ethan Aldrich** (MIT); how weather is forced and given back, and the list
of weather types, follow **Kerosene** by **ACDevkit** and the Kerosene
contributors (MIT). Native ids are from the GTA VI NativeDB of **ScriptHook
VI** (CC BY 4.0). GEN-LARP's code is its own; neither ships with it.

Phase 6 (0.2.0): the engine crates are those of **VODKA 0.9.0** (skuza and
contributors, GPL-3.0-or-later), whose changelog names the authors of each
change, with GEN-LARP's launcher hand-over, F10 Menu tab, cinematic filters,
Xbox button, console Auto profile and 10 to 16 GB streaming rule on top.
The cleaning of the inputs DLSS reads (`crates/larp-gpu/src/dlss/sanitize.rs`)
is adapted from **Tequila** 0.5.2 (recompdev, GPL-3.0-or-later).
Tree distance (`apps/larp/src/trees.rs`) is adapted from **0xcreate0**'s
skuza-oss/vodka#1826, and the held object distance from **deebsy**'s
larpcity/larp#1937 by way of **Proudnoob4**'s skuza-oss/vodka#292
(all GPL-3.0-or-later). The PS5 Pro preset is VODKA's, which adapted it from
Tequila 0.3.0. Taken from pull requests still open on skuza-oss/vodka:
**all3n1k**'s #5290, **rdj415**'s #5297, **DailyDisco**'s #5277 and
**Ibn-batutta**'s #5365, #5377, #5337, #5395, #5119 and #5308 (all
GPL-3.0-or-later). Beer RR (raw reflections) is
**bullee04-glitch**'s skuza-oss/vodka#5231, a port from **larp-more-better**
0.8.1, moved here to this engine's own list threads. Character & Car Detail
(`apps/larp/src/characters.rs`) reads the title's texture tables as **motixo**'s
#1854 does. The hair
in the sun's tiled shadows is **VGLALALA**'s #4595, from larp-more-better. The 16-bit
depth bias (`crates/larp-gpu/src/pipeline/host.rs`) is **Beer**'s, as
larp-more-better 0.8.1 has it (GPL-3.0-or-later).

## Shipped with GEN-LARP

- **MFG Unlocker** 1.7.2 by **dashdogy** (`mfg\MFGUnlocker.dll`, MIT License):
  DLSS multi frame generation 3x/4x, loaded when frame generation is on. Shipped
  unchanged; its licence and notices are in `licenses\MFG-Unlocker.txt`.
- **Arabic** uses the Meerab team's (معراب) Arabic patch, which only Meerab may
  distribute: each player downloads it from Meerab and points GEN-LARP to it.

## Beer RR (raw reflections)

The raw reflection chain is the work of Beer by Foxhound / readmet3xt-lab and of
larp-more-better v0.8.1 (from rickestricker/larp), ported to VODKA v0.8.1 by
bullee04-glitch (skuza-oss/vodka#5231), all GPL-3.0-or-later. This copy brings it
to the VODKA 0.9.0 engine.
