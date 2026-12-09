//! Genesis Engine GPU telemetry & DRED failure snapshot.
//!
//! Captures live VRAM usage, shader/pipeline cache stats, shader-replacement
//! counts, frame counters, and the full DRED AutoBreadcrumbs + PageFault output
//! when a GPU device-removed error occurs — available in both release and
//! diagnostics builds whenever `GENESIS_DRED=1` (or `LARP_D3D12_DRED=1`) is set.

use std::sync::{Mutex, OnceLock};

/// Structured GPU telemetry snapshot written into Genesis Engine's Markdown run
/// and crash reports (`study/<exe>-run.md`).
#[derive(Clone, Debug, Default)]
pub struct GpuSummary {
    pub dred_enabled: bool,
    pub debug_layer: bool,
    pub vram_used_mb: Option<u64>,
    pub vram_budget_mb: Option<u64>,
    pub vram_system_mb: Option<u64>,
    pub frames: u64,
    pub shaders_cached: u64,
    pub shaders_translated: u64,
    pub replacements_applied: u64,
    pub replacements_refused: u64,
    pub replacements_untranslated: u64,
    pub pipelines_loaded: u64,
    pub pipelines_compiled: u64,
    pub pipelines_written: u64,
    pub pipelines_written_mb: f64,
    pub pipelines_refused: u64,
    pub last_failure: Option<String>,
}

static LAST_FAILURE: Mutex<Option<String>> = Mutex::new(None);
static ON_CRASH_REPORT: OnceLock<fn(&str)> = OnceLock::new();

/// Registers a callback invoked right before the process terminates on a fatal
/// GPU failure, so the front-end can flush its Markdown DRED report to disk.
pub fn set_crash_report_hook(hook: fn(&str)) {
    let _ = ON_CRASH_REPORT.set(hook);
}

/// Records the full host GPU failure message (including DRED AutoBreadcrumbs
/// and PageFault allocations when enabled) and triggers the registered crash
/// report hook if any.
pub fn record_failure(text: &str) {
    *LAST_FAILURE.lock().unwrap_or_else(|e| e.into_inner()) = Some(text.to_owned());
    if let Some(hook) = ON_CRASH_REPORT.get() {
        hook(text);
    }
}

/// Returns whether a Genesis or LARP environment switch is enabled (`1`, `true`,
/// or any non-empty value other than `0`/`false`/`off`).
pub(crate) fn env_flag(genesis_key: &str, larp_key: &str) -> bool {
    let is_on = |k: &str| {
        std::env::var(k).ok().is_some_and(|v| {
            let t = v.trim();
            !t.is_empty() && !t.eq_ignore_ascii_case("0") && !t.eq_ignore_ascii_case("false") && !t.eq_ignore_ascii_case("off")
        })
    };
    is_on(genesis_key) || is_on(larp_key)
}

/// Collects a snapshot of current GPU telemetry and any recorded DRED failure.
pub fn summary() -> GpuSummary {
    let (shaders_cached, shaders_translated) = crate::shader_cache::counts();
    let [replacements_applied, replacements_refused, replacements_untranslated] = crate::shader_replace::counts();
    let (pipelines_loaded, pipelines_compiled, pipelines_written, written_bytes, pipelines_refused) =
        crate::pipeline::blob_stats();
    let vram = crate::cardmem::figures();
    let last_failure = LAST_FAILURE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    GpuSummary {
        dred_enabled: crate::host::dred_on(),
        debug_layer: env_flag("GENESIS_D3D12_DEBUG", "LARP_D3D12_DEBUG"),
        vram_used_mb: vram.map(|f| f.used >> 20),
        vram_budget_mb: vram.map(|f| f.budget >> 20),
        vram_system_mb: vram.map(|f| f.system >> 20),
        frames: crate::frame::current(),
        shaders_cached,
        shaders_translated,
        replacements_applied,
        replacements_refused,
        replacements_untranslated,
        pipelines_loaded,
        pipelines_compiled,
        pipelines_written,
        pipelines_written_mb: written_bytes as f64 / 1e6,
        pipelines_refused,
        last_failure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_reads_cleanly_without_device() {
        let s = summary();
        assert_eq!(s.frames, 0);
        assert!(s.last_failure.is_none());
    }
}
