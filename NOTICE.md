# GEN-LARP

GEN-LARP is an engine that runs Xbox Series titles natively on Windows,
developed in phases on top of open GPL projects. The program as a whole is
distributed under GPL-3.0-or-later (see `LICENSE`).

## Where its code comes from

- **VODKA** v0.4.13 (skuza), GPL-3.0-or-later: the base of the engine crates
  (`crates/`, `apps/`, `shaders/`) as imported in the first commit.
- **LarpCity / LARP**, GPL-3.0-or-later: the project VODKA is a fork of.
- **VIctory / VIctory-NVIDIA**, GPL-3.0-or-later: the project LARP is a fork of.
- **Genesis Engine** (this project's earlier engine): the launcher
  (`launcher/`), the launcher's first-frame signal, and the features added in
  later phases.

## GEN-LARP's own changes

Every change since the first commit is GEN-LARP's own work; see `git log`.
Phase 1: the GEN-LARP name and `gen-larp-engine.exe`, its own data folder
(`%LOCALAPPDATA%\GEN-LARP`), the launcher from Genesis (`GEN-LARP.exe`), and
the first-frame signal to the launcher (`FORGE_PRESENT_EVENT`).
