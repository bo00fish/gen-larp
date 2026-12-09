//! `genesis-engine study <exe> [report.md]`: Genesis Engine's read-only PE
//! study report — summarizes executable layout, subsystems, HLE/host coverage,
//! and bundled title DLLs in Markdown.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use larp_hle::{HleResolver, HostPolicy};
use larp_loader::{ImportResolver, Resolution};
use larp_pe::ImageInfo;

fn area(dll: &str) -> &'static str {
    let d = dll.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| d.contains(w));
    if has(&["d3d12", "dxgi", "d3dcompiler", "xg_", "xgx", "xboxbvh", "dxcore"]) {
        "graphics (D3D12.X, DXGI, ray tracing)"
    } else if has(&["xmem", "xmemory"]) {
        "memory (console allocators, physical pages)"
    } else if has(&["acphal", "xaudio", "xapo", "x3daudio", "xapu", "mmdevapi", "audio", "bink"]) {
        "audio and video"
    } else if has(&["gameinput", "xinput", "hid"]) {
        "input"
    } else if has(&["xsapi", "xcurl", "httpclient", "xbox.services", "xnet", "ws2_", "winhttp", "xstore", "xgameruntime.thunks"]) {
        "online and store"
    } else if has(&["msvcp", "vcruntime", "ucrtbase", "concrt", "vccorlib", "vcomp", "api-ms-win-crt"]) {
        "C and C++ runtime"
    } else if has(&["fidelityfx", "amd_"]) {
        "upscaling (FidelityFX)"
    } else if has(&["kernelx", "kernel32", "kernelbase", "ntdll", "api-ms-win-core", "xgameruntime", "advapi", "ole32", "combase", "user32", "shell"]) {
        "operating system core"
    } else {
        "other"
    }
}

pub fn run(exe: &Path, output: Option<PathBuf>) -> Result<()> {
    let data = std::fs::read(exe).with_context(|| format!("reading {}", exe.display()))?;
    let info = ImageInfo::parse(&data).with_context(|| format!("parsing {}", exe.display()))?;
    let hash = blake3::hash(&data).to_hex();
    let resolver = HleResolver::new(HostPolicy::default());

    let mut by_area: BTreeMap<&'static str, Vec<(String, usize, usize, usize)>> = BTreeMap::new();
    let mut total_imports = 0usize;
    let mut total_covered = 0usize;
    let mut total_missing = 0usize;

    for m in &info.imports {
        let mut covered = 0usize;
        let mut missing = 0usize;
        for e in &m.entries {
            total_imports += 1;
            if matches!(resolver.resolve(&m.dll, &e.symbol), Resolution::Found { .. }) {
                covered += 1;
                total_covered += 1;
            } else {
                missing += 1;
                total_missing += 1;
            }
        }
        by_area
            .entry(area(&m.dll))
            .or_default()
            .push((m.dll.clone(), m.entries.len(), covered, missing));
    }

    let mut bundled_dlls = Vec::new();
    if let Some(dir) = exe.parent()
        && let Ok(entries) = std::fs::read_dir(dir)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dll"))
                && let Some(name) = p.file_name().and_then(|n| n.to_str())
            {
                bundled_dlls.push(name.to_owned());
            }
        }
    }
    bundled_dlls.sort_by_key(|s| s.to_ascii_lowercase());

    let mut md = String::with_capacity(4096);
    let _ = writeln!(md, "# Genesis Engine Study Report");
    let _ = writeln!(md);
    let _ = writeln!(md, "- **File:** `{}`", exe.display());
    let _ = writeln!(md, "- **BLAKE3:** `{hash}`");
    if let Some(build) = larp_game::identify(&hash) {
        let _ = writeln!(md, "- **Recognized Build:** `{}`", build.label);
    }
    let _ = writeln!(
        md,
        "- **Image:** base `{:#x}`, size `{:#x}`, entry RVA `{:#x}`",
        info.image_base, info.size_of_image, info.entry_rva
    );
    let _ = writeln!(
        md,
        "- **Imports:** {} function(s) across {} DLL(s) — {} covered by HLE/host, {} unresolved (or title-bundled)",
        total_imports,
        info.imports.len(),
        total_covered,
        total_missing
    );
    let _ = writeln!(md);

    let _ = writeln!(md, "## Imports by Engine Area");
    let _ = writeln!(md);
    for (group, dlls) in &by_area {
        let _ = writeln!(md, "### {group}");
        for (dll, count, covered, missing) in dlls {
            let _ = writeln!(
                md,
                "- `{dll}`: {count} import(s) ({covered} covered, {missing} unresolved/title)"
            );
        }
        let _ = writeln!(md);
    }

    if !bundled_dlls.is_empty() {
        let _ = writeln!(md, "## Bundled Title DLLs");
        let _ = writeln!(md);
        for d in &bundled_dlls {
            let _ = writeln!(md, "- `{d}`");
        }
        let _ = writeln!(md);
    }

    let report_path = output.unwrap_or_else(|| {
        let stem = exe
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("title");
        PathBuf::from("study").join(format!("{stem}-study.md"))
    });
    if let Some(parent) = report_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&report_path, &md).with_context(|| format!("writing {}", report_path.display()))?;
    println!(
        "study: {} ({} imports across {} DLLs; {} covered, {} unresolved/title) -> {}",
        exe.display(),
        total_imports,
        info.imports.len(),
        total_covered,
        total_missing,
        report_path.display()
    );
    Ok(())
}
