//! Genesis Engine offline pre-game shader & pipeline warmer (optimized).
//!
//! Reads the recorded shader containers (`created-shaders.bin`), pipeline
//! descriptions (`created-pipelines.bin`), and quad-mask variants
//! (`quad-pipelines.txt`) from the pipeline cache folder and compiles every
//! missing translation and host D3D12 PSO blob in parallel *before* the game
//! starts.
//!
//! Performance optimizations:
//! - Uses all logical CPU cores for pure-CPU shader translation.
//! - Schedules shaders and pipelines **largest-first** by container size so
//!   giant shaders/PSOs start immediately and never leave workers idle on a
//!   long single-thread tail.
//! - Shares in-memory `Arc<Shader>` translations between Phase 1 and Phase 2
//!   so PSO compilation never re-reads or re-deserializes shader files from disk.
//! - Uses the O(1) in-memory blob directory index (`blobs::unless_on_disk_all`)
//!   to skip already-cached graphics, mesh, and compute PSOs in microseconds.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use super::Shader;
use super::host::{GraphicsState, HostPipeline};

/// Summary returned by [`warm`].
#[derive(Clone, Debug, Default)]
pub struct WarmReport {
    pub skipped_by_stamp: bool,
    pub shaders_total: usize,
    pub shaders_cached: usize,
    pub shaders_translated: usize,
    pub shaders_refused: usize,
    pub pipelines_total: usize,
    pub pipelines_cached: usize,
    pub pipelines_compiled: usize,
    pub pipelines_refused: usize,
    pub quad_variants: usize,
    pub elapsed_secs: f64,
    pub threads: usize,
}

const STAMP_FILE: &str = "warm-stamp.txt";
const WARMED_KEYS_FILE: &str = "warmed-keys.bin";
const WARMED_KEYS_TAG: &[u8; 8] = b"GENWKEY1";

fn file_sig(path: &std::path::Path) -> (u64, u64) {
    let Ok(m) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let mtime = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    (m.len(), mtime)
}

fn shader_replace_sig() -> (u64, u64) {
    let Ok(folder) = std::env::var("LARP_SHADER_REPLACE") else {
        return (0, 0);
    };
    let Ok(entries) = std::fs::read_dir(folder) else {
        return (0, 0);
    };
    let (mut count, mut bytes) = (0u64, 0u64);
    for e in entries.flatten() {
        if let Ok(m) = e.metadata()
            && m.is_file()
        {
            count += 1;
            bytes = bytes.saturating_add(m.len());
        }
    }
    (count, bytes)
}

/// Deterministic fingerprint of all inputs that determine the cached shader and
/// pipeline blobs. Returns `None` if no pipeline book exists yet or no blobs
/// folder exists yet.
fn current_stamp() -> Option<String> {
    let dir = super::blobs::dir()?;
    let (sh_len, sh_mtime) = file_sig(&dir.join("created-shaders.bin"));
    let (pl_len, pl_mtime) = file_sig(&dir.join("created-pipelines.bin"));
    if sh_len <= 8 || pl_len <= 8 {
        return None;
    }
    if !dir.join("blobs").is_dir() {
        return None;
    }
    let (q_len, q_mtime) = file_sig(&dir.join("quad-pipelines.txt"));
    let (sr_count, sr_bytes) = shader_replace_sig();
    let (exe_len, exe_mtime) = std::env::current_exe().ok().map_or((0, 0), |p| file_sig(&p));
    Some(format!(
        "v1\nshaders={sh_len}:{sh_mtime}\npipelines={pl_len}:{pl_mtime}\nquads={q_len}:{q_mtime}\nreplace={sr_count}:{sr_bytes}\nexe={exe_len}:{exe_mtime}\n"
    ))
}

/// Fast (< 1 ms) check whether `warm-stamp.txt` matches the current pipeline
/// book, shader replacements, and engine binary.
pub(crate) fn stamp_is_valid() -> bool {
    let Some(dir) = super::blobs::dir() else {
        return false;
    };
    let Some(expected) = current_stamp() else {
        return false;
    };
    std::fs::read_to_string(dir.join(STAMP_FILE))
        .is_ok_and(|saved| saved.trim() == expected.trim())
}

fn save_stamp(warmed_keys: &[String]) {
    let Some(dir) = super::blobs::dir() else {
        return;
    };
    let Some(stamp) = current_stamp() else {
        return;
    };
    // Write flat binary list of 32-byte non-compute pipeline keys so startup
    // can load `WARMED_KEYS` synchronously in ~3 ms before title `created()` calls.
    let mut buf = Vec::with_capacity(WARMED_KEYS_TAG.len() + warmed_keys.len() * 32);
    buf.extend_from_slice(WARMED_KEYS_TAG);
    for k in warmed_keys {
        if k.len() == 32 {
            buf.extend_from_slice(k.as_bytes());
        }
    }
    let keys_path = dir.join(WARMED_KEYS_FILE);
    let keys_tmp = dir.join("warmed-keys.tmp");
    if std::fs::write(&keys_tmp, &buf).is_ok() {
        let _ = std::fs::rename(&keys_tmp, &keys_path);
    }
    let path = dir.join(STAMP_FILE);
    let tmp = dir.join("warm-stamp.tmp");
    if std::fs::write(&tmp, stamp).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

struct WorkItem {
    shaders: Vec<Arc<Shader>>,
    graphics: Option<Box<GraphicsState>>,
    quad_masked: bool,
    weight: usize,
}

// SAFETY: Shader holds immutable bytes and OnceLock<Option<Translated>>;
// GraphicsState is read-only once constructed from `Listed::graphics()`.
unsafe impl Send for WorkItem {}
unsafe impl Sync for WorkItem {}

/// Pre-translates every shader in `created-shaders.bin` and pre-compiles every
/// missing host pipeline in `created-pipelines.bin` + `quad-pipelines.txt` on
/// the real host D3D12 device. When `force` is false and the saved warm stamp
/// matches all inputs, returns immediately without initializing D3D12.
pub fn warm(jobs: Option<usize>, force: bool) -> Result<WarmReport, String> {
    let started = Instant::now();
    if !force && stamp_is_valid() {
        return Ok(WarmReport {
            skipped_by_stamp: true,
            elapsed_secs: started.elapsed().as_secs_f64(),
            ..Default::default()
        });
    }
    let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
    let shader_threads = jobs.unwrap_or(logical).max(1);
    let pso_threads = jobs.unwrap_or_else(|| (logical * 3 / 4).clamp(2, 16)).max(1);

    // Ensure the host D3D12 device is created first so wave-lane limits
    // (`set_host_max_wave`) and vkd3d options (`prepare_host`) match live runs.
    if crate::host::host().is_none() {
        return Err("host D3D12 device could not be created (check D3D12\\D3D12Core.dll beside the executable)".to_owned());
    }

    let containers = super::created::containers();
    let listed = super::created::list();
    let with_variant = super::created::quads();

    let mut report = WarmReport {
        shaders_total: containers.len(),
        threads: pso_threads,
        ..Default::default()
    };

    if containers.is_empty() && listed.is_empty() {
        report.elapsed_secs = started.elapsed().as_secs_f64();
        return Ok(report);
    }

    // Build shared `Arc<Shader>` table ONCE (used by both Phase 1 translation
    // and Phase 2 pipeline compilation so translations stay hot in RAM).
    let mut shader_map: HashMap<(&'static str, String), Arc<Shader>> = HashMap::with_capacity(containers.len());
    let mut seen_hashes: HashSet<String> = HashSet::with_capacity(containers.len());
    let mut unique_shaders: Vec<(usize, Arc<Shader>)> = Vec::with_capacity(containers.len());

    let mut items: Vec<WorkItem> = Vec::with_capacity(listed.len());
    let mut seen_keys: HashSet<(String, bool)> = HashSet::with_capacity(listed.len());
    let mut non_compute_keys: Vec<String> = Vec::with_capacity(listed.len());
    let mut quad_variants = 0usize;

    for l in &listed {
        let key = l.key();
        let is_compute = matches!(l.shaders.as_slice(), [("compute", _)]);
        let mut weight = 0usize;
        let shaders: Option<Vec<Arc<Shader>>> = l
            .shaders
            .iter()
            .map(|(stage, hash)| {
                let bytes = containers.get(hash)?;
                weight += bytes.len();
                let k = (*stage, hash.clone());
                if let Some(existing) = shader_map.get(&k) {
                    return Some(existing.clone());
                }
                let s = super::shader(stage, bytes);
                if seen_hashes.insert(hash.clone()) {
                    unique_shaders.push((bytes.len(), s.clone()));
                }
                shader_map.insert(k, s.clone());
                Some(s)
            })
            .collect();
        let Some(shaders) = shaders else { continue };
        let graphics = l.graphics();
        // Only pre-warm quad-mask variants actually requested in `quad-pipelines.txt`
        // (typically ~300) rather than expanding every G-buffer target_set (~14,000+ unused variants).
        let wants_quad = graphics.is_some() && with_variant.contains(&key);

        if seen_keys.insert((key.clone(), false)) {
            if !is_compute {
                non_compute_keys.push(key.clone());
            }
            items.push(WorkItem {
                shaders: shaders.clone(),
                graphics: graphics.as_ref().and_then(|_| l.graphics()),
                quad_masked: false,
                weight,
            });
        }
        if wants_quad && seen_keys.insert((key, true)) {
            items.push(WorkItem {
                shaders,
                graphics,
                quad_masked: true,
                weight,
            });
            quad_variants += 1;
        }
    }

    // Include any standalone containers from `created-shaders.bin` not referenced by `listed`.
    for (hash, bytes) in &containers {
        if seen_hashes.insert(hash.clone()) {
            unique_shaders.push((bytes.len(), super::shader("compute", bytes)));
        }
    }

    // ---- Phase 1: pre-translate shaders largest-first on ALL logical cores --
    // Scheduling the largest containers first eliminates the single-thread tail
    // where 1 huge shader keeps all other cores idle at 99%.
    unique_shaders.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    report.shaders_total = unique_shaders.len();

    if !unique_shaders.is_empty() {
        let before = crate::shader_cache::counts();
        let cursor = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let refused = AtomicUsize::new(0);
        let total = unique_shaders.len();

        std::thread::scope(|scope| {
            let done_ref = &done;
            let refused_ref = &refused;
            scope.spawn(move || {
                let mut last_print = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    let d = done_ref.load(Relaxed);
                    if d >= total {
                        break;
                    }
                    if last_print.elapsed() >= Duration::from_secs(5) {
                        let pct = (d * 100) / total.max(1);
                        eprintln!(
                            "warm: shaders {d}/{total} ({pct}%) — {} refused ({:.0} s)",
                            refused_ref.load(Relaxed),
                            started.elapsed().as_secs_f64()
                        );
                        last_print = Instant::now();
                    }
                }
            });
            for _ in 0..shader_threads.min(total) {
                scope.spawn(|| {
                    loop {
                        let i = cursor.fetch_add(1, Relaxed);
                        if i >= total {
                            break;
                        }
                        if unique_shaders[i].1.translated().is_none() {
                            refused.fetch_add(1, Relaxed);
                        }
                        done.fetch_add(1, Relaxed);
                    }
                });
            }
        });

        let after = crate::shader_cache::counts();
        report.shaders_cached = after.0.saturating_sub(before.0) as usize;
        report.shaders_translated = after.1.saturating_sub(before.1) as usize;
        report.shaders_refused = refused.load(Relaxed);
    }

    // ---- Phase 2: pre-compile missing host PSOs largest-first ---------------
    items.sort_unstable_by(|a, b| b.weight.cmp(&a.weight));
    report.pipelines_total = items.len();
    report.quad_variants = quad_variants;

    if !items.is_empty() {
        let cursor = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let cached = AtomicUsize::new(0);
        let compiled = AtomicUsize::new(0);
        let refused = AtomicUsize::new(0);
        let total = items.len();

        std::thread::scope(|scope| {
            let done_ref = &done;
            let cached_ref = &cached;
            let compiled_ref = &compiled;
            let refused_ref = &refused;
            scope.spawn(move || {
                let mut last_print = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    let d = done_ref.load(Relaxed);
                    if d >= total {
                        break;
                    }
                    if last_print.elapsed() >= Duration::from_secs(5) {
                        let pct = (d * 100) / total.max(1);
                        eprintln!(
                            "warm: {d}/{total} ({pct}%) — {} cached, {} compiled, {} refused ({:.0} s)",
                            cached_ref.load(Relaxed),
                            compiled_ref.load(Relaxed),
                            refused_ref.load(Relaxed),
                            started.elapsed().as_secs_f64()
                        );
                        last_print = Instant::now();
                    }
                }
            });

            for _ in 0..pso_threads.min(total) {
                scope.spawn(|| {
                    loop {
                        let i = cursor.fetch_add(1, Relaxed);
                        if i >= total {
                            break;
                        }
                        let item = &items[i];
                        let (made, passed) = super::blobs::unless_on_disk_all(|| {
                            HostPipeline::new(&item.shaders, item.graphics.as_deref(), item.quad_masked)
                        });
                        if passed {
                            cached.fetch_add(1, Relaxed);
                        } else if made.is_some() {
                            compiled.fetch_add(1, Relaxed);
                            drop(made);
                        } else {
                            refused.fetch_add(1, Relaxed);
                        }
                        done.fetch_add(1, Relaxed);
                    }
                });
            }
        });

        super::blobs::flush_all();
        report.pipelines_cached = cached.load(Relaxed);
        report.pipelines_compiled = compiled.load(Relaxed);
        report.pipelines_refused = refused.load(Relaxed);
        save_stamp(&non_compute_keys);
    }

    report.elapsed_secs = started.elapsed().as_secs_f64();
    Ok(report)
}
