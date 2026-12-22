//! Trees, palms, bushes and ground clutter keep their full models further out (the
//! `tree_distance` setting, twice the map's own distances unless chosen).
//!
//! The title draws them by entity batches, and each batch takes its distances from its own
//! map definition (`larp_game::hooks::Vegetation`), so the distance settings do not move
//! them: driving up to a tree, its stand-in goes away and the model comes in late. The
//! batch's init is detoured and the definition's two distances are multiplied before it
//! reads them. Adapted from 0xcreate0's skuza-oss/vodka#1826 (GPL-3.0-or-later).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static SCALE: AtomicU32 = AtomicU32::new(0);
static LOD_AT: AtomicUsize = AtomicUsize::new(0);
static INSTANCES_AT: AtomicUsize = AtomicUsize::new(0);
static BATCHES: AtomicU64 = AtomicU64::new(0);
/// Definitions scaled, with the distance each was left at: a second batch of one is not
/// scaled again; another definition loaded later at the same address is.
static DONE: Mutex<Option<HashMap<usize, u32>>> = Mutex::new(None);

/// The batch keeps its distance as a u16.
const MOST: f32 = 65_000.0;

fn scaled(metres: f32, scale: f32) -> f32 {
    if metres.is_finite() && metres > 0.0 { (metres * scale).min(MOST).max(metres) } else { metres }
}

/// Multiplies the definition's `[lod, instances]` distances once; the values before and
/// after, or `None` where nothing is to be done.
///
/// # Safety
/// `lod` and `instances` are the live, writable floats of one definition.
unsafe fn scale_definition(
    done: &mut HashMap<usize, u32>,
    lod: *mut f32,
    instances: *mut f32,
    scale: f32,
) -> Option<[f32; 4]> {
    // SAFETY: the caller's floats.
    unsafe {
        let was = [lod.read_unaligned(), instances.read_unaligned()];
        if !(was[0].is_finite() && was[0] > 0.0) || done.get(&(lod as usize)) == Some(&was[0].to_bits()) {
            return None;
        }
        let now = was.map(|v| scaled(v, scale));
        lod.write_unaligned(now[0]);
        instances.write_unaligned(now[1]);
        done.insert(lod as usize, now[0].to_bits());
        Some([was[0], now[0], was[1], now[1]])
    }
}

/// In place of the batch's init `(batch, definition, archetype, flags, 0)`.
extern "system" fn batch_init(batch: usize, definition: usize, archetype: usize, flags: u32, last: usize) -> u64 {
    if definition != 0 {
        let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the definition the title passes; the init reads both floats of it next.
        let changed = unsafe {
            scale_definition(
                done.get_or_insert_default(),
                (definition + LOD_AT.load(Ordering::Relaxed)) as *mut f32,
                (definition + INSTANCES_AT.load(Ordering::Relaxed)) as *mut f32,
                f32::from_bits(SCALE.load(Ordering::Relaxed)),
            )
        };
        drop(done);
        if let Some([lod, to, instances, far]) = changed {
            let n = BATCHES.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_power_of_two() {
                tracing::info!(batches = n, "trees: batches drawn further out; the latest: model {lod} -> {to} m, instances {instances} -> {far} m");
            }
        }
    }
    // SAFETY: the function's moved start, stored before any title code ran.
    let original: extern "system" fn(usize, usize, usize, u32, usize) -> u64 =
        unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    original(batch, definition, archetype, flags, last)
}

/// Places the hook in the image at `base` if the setting asks for more than the map's own
/// distances and the build is one we know. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    let scale = larp_hle::settings::tree_distance();
    if !(scale.is_finite() && scale > 1.0) {
        return;
    }
    let Some(v) = larp_game::hooks::hooks(blake3_hex).and_then(|h| h.vegetation.as_ref()) else {
        tracing::warn!("hook: none for this build (trees): tree_distance does nothing");
        return;
    };
    SCALE.store(scale.to_bits(), Ordering::Relaxed);
    LOD_AT.store(v.lod_at, Ordering::Relaxed);
    INSTANCES_AT.store(v.instances_at, Ordering::Relaxed);
    let f = &v.batch_init;
    // SAFETY: the table is for this exact image (its hash), mapped at `base`, and no title
    // code runs yet; the hook has the function's signature.
    match unsafe { larp_loader::detour(base + f.rva, f.entry, f.rip_relative, batch_init as *const () as usize, &ORIGINAL) } {
        Ok(()) => tracing::info!(scale, "hook: vegetation batch init at title+{:#x} (tree_distance)", f.rva),
        Err(e) => tracing::warn!("hook: vegetation batch init at title+{:#x} not placed: {e}; tree_distance does nothing", f.rva),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_definition_is_scaled_once_and_again_when_loaded_anew() {
        let mut done = HashMap::new();
        let mut d = [155.5f32, 75.0];
        let p = d.as_mut_ptr();
        // SAFETY: two floats of our own.
        let go = |done: &mut HashMap<usize, u32>| unsafe { scale_definition(done, p, p.add(1), 2.0) };
        assert_eq!(go(&mut done), Some([155.5, 311.0, 75.0, 150.0]));
        assert_eq!(go(&mut done), None, "a second batch of the same definition");
        // SAFETY: as above.
        unsafe { p.write(100.0) };
        // SAFETY: as above.
        unsafe { p.add(1).write(0.0) };
        assert_eq!(go(&mut done), Some([100.0, 200.0, 0.0, 0.0]), "another definition at the same address");
    }

    #[test]
    fn distances_stay_in_the_batch_s_field_and_never_shrink() {
        assert_eq!(scaled(40_000.0, 4.0), MOST);
        assert_eq!(scaled(70_000.0, 2.0), 70_000.0);
        assert_eq!(scaled(-1.0, 2.0), -1.0);
        assert!(scaled(f32::NAN, 2.0).is_nan());
    }

    #[test]
    fn the_known_build_has_the_places() {
        let h = larp_game::hooks::hooks("b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93").unwrap();
        assert!(h.vegetation.is_some() && h.world_lod_scale.is_some());
    }
}
