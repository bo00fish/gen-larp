//! `genesis-engine warm`: Genesis Engine's offline pre-game shader & pipeline
//! pre-compiler, merged onto the LARP GPU shader/pipeline cache.

use anyhow::Result;

pub fn run(jobs: Option<usize>, force: bool) -> Result<()> {
    let cfg = larp_core::Config::load()?;
    let shaders_dir = cfg.cache_subdir("shaders")?;
    larp_hle::modules::d3d12x::use_shader_cache(shaders_dir);
    larp_hle::modules::d3d12x::shader_replace::open().map_err(anyhow::Error::msg)?;

    let report = larp_hle::modules::d3d12x::warm_pipelines(jobs, force).map_err(anyhow::Error::msg)?;

    if report.skipped_by_stamp {
        println!(
            "warm: cache is already warmed (saved stamp matched; {:.2} s) — skipping reload (pass --force to re-verify)",
            report.elapsed_secs
        );
        return Ok(());
    }

    if report.shaders_total == 0 && report.pipelines_total == 0 {
        println!(
            "warm: 0 shader(s) and 0 pipeline(s) in the book yet \
             (run the game once to record its shaders and pipelines for offline pre-compilation)"
        );
        return Ok(());
    }

    println!(
        "warm: {} shader(s) in the book, {} already in the cache, {} translated, {} refused",
        report.shaders_total,
        report.shaders_cached,
        report.shaders_translated,
        report.shaders_refused
    );
    println!(
        "warm: {} pipeline(s) in the book ({} quad-mask variant(s)), {} already in the cache, {} compiled, {} refused; {:.1} s on {} thread(s)",
        report.pipelines_total,
        report.quad_variants,
        report.pipelines_cached,
        report.pipelines_compiled,
        report.pipelines_refused,
        report.elapsed_secs,
        report.threads
    );
    Ok(())
}
