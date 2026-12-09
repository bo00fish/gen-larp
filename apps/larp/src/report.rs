//! Genesis Engine Markdown run & DRED crash reports (`study/<exe>-run.md`).
//!
//! Written on both normal exit and fatal host GPU failure (before process
//! termination), so `GENESIS_DRED=1` always produces a structured diagnostic
//! report containing DRED AutoBreadcrumbs, PageFault allocations, VRAM usage,
//! and shader/pipeline cache counters even in plain release builds.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

struct RunContext {
    exe: PathBuf,
    build_label: String,
    hash: String,
    console: String,
    report_path: PathBuf,
    started: Instant,
    notes: Vec<String>,
}

static CONTEXT: Mutex<Option<RunContext>> = Mutex::new(None);

/// Resolves the report destination (`GENESIS_REPORT` if set, else
/// `<cwd>/study/<exe_stem>-run.md`).
pub fn resolve_report_path(exe: &Path) -> PathBuf {
    if let Some(p) = std::env::var_os("GENESIS_REPORT").filter(|v| !v.is_empty()) {
        return PathBuf::from(p);
    }
    let stem = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("title");
    PathBuf::from("study").join(format!("{stem}-run.md"))
}

/// Initializes run tracking and registers the fatal GPU crash-report hook.
pub fn begin(exe: &Path, build_label: &str, hash: &str, console: &str) -> PathBuf {
    let report_path = resolve_report_path(exe);
    *CONTEXT.lock().unwrap_or_else(|e| e.into_inner()) = Some(RunContext {
        exe: exe.to_path_buf(),
        build_label: build_label.to_owned(),
        hash: hash.to_owned(),
        console: console.to_owned(),
        report_path: report_path.clone(),
        started: Instant::now(),
        notes: Vec::new(),
    });
    larp_hle::modules::d3d12x::set_crash_report_hook(on_gpu_failure);
    report_path
}

/// Appends a note line to the run report.
pub fn note(line: impl Into<String>) {
    if let Some(ctx) = CONTEXT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        ctx.notes.push(line.into());
    }
}

/// Hook invoked by `larp-gpu` right before terminating on a fatal GPU failure.
fn on_gpu_failure(reason: &str) {
    write_report(&format!("GPU device removed / failure: {reason}"), Some(reason));
}

/// Writes the Markdown report on normal or error exit and returns its path.
pub fn finish(outcome: &str) -> Option<PathBuf> {
    write_report(outcome, None)
}

fn write_report(outcome: &str, failure: Option<&str>) -> Option<PathBuf> {
    let guard = CONTEXT.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = guard.as_ref()?;
    let gpu = larp_hle::modules::d3d12x::gpu_summary();
    let elapsed = ctx.started.elapsed().as_secs_f64();

    let mut md = String::with_capacity(2048);
    let _ = writeln!(md, "# Genesis Engine Run Report");
    let _ = writeln!(md);
    let _ = writeln!(md, "- **Executable:** `{}`", ctx.exe.display());
    let _ = writeln!(md, "- **Build:** `{}` (`{}`)", ctx.build_label, ctx.hash);
    let _ = writeln!(md, "- **Console Profile:** {}", ctx.console);
    let _ = writeln!(md, "- **Duration:** {:.1} s", elapsed);
    let _ = writeln!(md, "- **Outcome:** {outcome}");
    let _ = writeln!(md);

    let _ = writeln!(md, "## GPU & Cache Telemetry");
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **DRED:** {} (`GENESIS_DRED=1` or `LARP_D3D12_DRED=1`)",
        if gpu.dred_enabled { "enabled" } else { "disabled" }
    );
    let _ = writeln!(
        md,
        "- **D3D12 Debug Layer:** {}",
        if gpu.debug_layer { "enabled" } else { "disabled" }
    );
    let _ = writeln!(md, "- **Frames Begun:** {}", gpu.frames);
    if let (Some(used), Some(budget), Some(system)) =
        (gpu.vram_used_mb, gpu.vram_budget_mb, gpu.vram_system_mb)
    {
        let _ = writeln!(
            md,
            "- **VRAM:** {used} MiB used / {budget} MiB budget ({system} MiB system)"
        );
    }
    let _ = writeln!(
        md,
        "- **Shader Cache:** {} cache hit(s), {} translated this run",
        gpu.shaders_cached, gpu.shaders_translated
    );
    let _ = writeln!(
        md,
        "- **Shader Replacements:** {} applied ({} refused, {} untranslated)",
        gpu.replacements_applied, gpu.replacements_refused, gpu.replacements_untranslated
    );
    let _ = writeln!(
        md,
        "- **Pipeline Blobs:** {} loaded from cache, {} compiled this run, {} written ({:.1} MB), {} refused",
        gpu.pipelines_loaded,
        gpu.pipelines_compiled,
        gpu.pipelines_written,
        gpu.pipelines_written_mb,
        gpu.pipelines_refused
    );
    let _ = writeln!(md);

    let failure_text = failure.or(gpu.last_failure.as_deref());
    if let Some(fail) = failure_text {
        let _ = writeln!(md, "## DRED & GPU Failure Details");
        let _ = writeln!(md);
        for part in fail.split("; ") {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                let _ = writeln!(md, "- {trimmed}");
            }
        }
        let _ = writeln!(md);
    }

    if !ctx.notes.is_empty() {
        let _ = writeln!(md, "## Notes");
        let _ = writeln!(md);
        for n in &ctx.notes {
            let _ = writeln!(md, "- {n}");
        }
        let _ = writeln!(md);
    }

    if let Some(parent) = ctx.report_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&ctx.report_path, md);
    Some(ctx.report_path.clone())
}
