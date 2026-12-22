//! Characters, cars and weapons keep their full textures: faces, skin, hair, clothes, paint.
//!
//! When its streaming memory gets short, the title lowers how fine each texture may be, one
//! owner at a time, people's and cars' with the rest. After it has fitted them to its budget, this
//! gives back those (`ttdb/peds`, `vehicles`, `weapons`) alone; the world's are left as they are. Only
//! owners it lowered are looked at, so a frame with memory to spare costs one pass over a byte
//! each. Nothing is given back while the title is starved or the card is short of memory.
//!
//! The tables and the way from an owner to its archive are from **motixo**'s
//! skuza-oss/vodka#1854 (GPL-3.0-or-later), which also paces the world's textures; that part is
//! not taken; the cars and weapons are ours. The `character_detail` setting (F10, launcher) turns
//! it on and off while the game runs, with the quality it raises (`larp_hle::settings`).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use larp_game::hooks::MipBudgetFit;

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static TABLES: OnceLock<Tables> = OnceLock::new();
static GIVEN_BACK: AtomicU64 = AtomicU64::new(0);

struct Tables {
    base: usize,
    fit: MipBudgetFit,
    starved: usize,
}

/// The finest an owner may be is bits 1 to 3 of its byte +0Eh; 3 is everything.
const FULL: u8 = 3;

/// The archives of characters, cars and weapons, by the title's hash of their paths.
const ARCHIVES: [u32; 16] = [
    0x88dc_8132, // platform:/ttdb/peds/decorations_0_3.ttpf
    0xee05_3590, // platform:/ttdb/peds/decorations_1_3.ttpf
    0x37c7_09bf, // platform:/ttdb/peds/decorations_2_3.ttpf
    0xe225_2650, // platform:/ttdb/peds/decorations_3_3.ttpf
    0x4054_13f2, // platform:/ttdb/peds/ttdb_peds_0_3.ttpf
    0x5d03_373b, // platform:/ttdb/peds/ttdb_peds_1_3.ttpf
    0xf64c_b6df, // platform:/ttdb/peds/ttdb_peds_2_3.ttpf
    0xdd8f_bf3f, // platform:/ttdb/peds/ttdb_peds_3_3.ttpf
    0x8204_0f10, // platform:/ttdb/peds/peds_loose.ttpf
    0x23e7_f3fe, // platform:/ttdb/peds/ttdb_peds.ttpf
    0xff0a_e9e3, // pack:/core_restofworld/data/ttdb/peds/ttdb_peds.ttpf
    0x3c78_8f59, // platform:/ttdb/vehicles/ttdb_vehicles.ttpf
    0xaba7_f8d8, // platform:/ttdb/vehicles/ttdb_vehicles_loose_0_1.ttpf
    0xe9bc_6466, // platform:/ttdb/vehicles/ttdb_vehicles_loose_1_1.ttpf
    0xc85a_7d9f, // platform:/ttdb/weapons/ttdb_weapons.ttpf
    0x1ed6_d2c6, // platform:/ttdb/weapons/weapon_liveries.ttpf
];

fn cap(byte: u8) -> u8 {
    (byte >> 1) & 7
}

fn with_cap(byte: u8, cap: u8) -> u8 {
    (byte & 0xF1) | (cap << 1)
}

/// Whether an owner's texture is one of [`ARCHIVES`]: owner, node, entry, texture, archive.
///
/// # Safety
/// `owner` is a live record of the title's table, on the thread that fits them.
unsafe fn is_kept(t: &Tables, nodes: usize, entries: usize, owner: *const u8) -> bool {
    // SAFETY: the title's own walk, over its live tables; each index is checked for "none".
    unsafe {
        let mut id = owner.add(8).cast::<u32>().read_unaligned() & 0x3_FFFF;
        for _ in 0..2 {
            if id == 0 {
                return false;
            }
            let node = (nodes + (id as usize - 1) * 48) as *const u8;
            let slot = usize::from(node.add(0x26).cast::<u16>().read_unaligned());
            if slot != 0 {
                let key = ((entries + (slot - 1) * 16 + 4) as *const u32).read_unaligned();
                let page = ((t.base + t.fit.texinfo_tables) as *const usize).add(((key >> 15) & 0xFF) as usize).read();
                if page != 0 {
                    let file = usize::from(((page + (key & 0x7FFF) as usize * 8 + 4) as *const u8).read());
                    let file = ((t.base + t.fit.archive_files) as *const usize).add(file).read();
                    if file != 0 {
                        return ARCHIVES.contains(&((file + 36) as *const u32).read_unaligned());
                    }
                }
            }
            id = u32::from(node.add(0x20).cast::<u16>().read_unaligned())
                | (u32::from(node.add(0x24).read()) & 3) << 16;
        }
        false
    }
}

/// In place of `tex_stream_budget_fit(ctx)`: the title's, then the characters given back.
extern "system" fn budget_fit(ctx: usize) -> u64 {
    // SAFETY: the detour's trampoline, stored before the hook is live.
    let original: extern "system" fn(usize) -> u64 = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    let result = original(ctx);
    let Some(t) = TABLES.get().filter(|_| larp_hle::settings::character_detail()) else { return result };
    // SAFETY: the title's globals and tables, on the thread that has just fitted them.
    unsafe {
        if ((t.base + t.starved) as *const u8).read() != 0 || larp_hle::cardmem::pressure_level() >= 1 {
            return result;
        }
        let count = ((t.base + t.fit.owner_count) as *const u32).read() as usize;
        let order = ((t.base + t.fit.owner_order) as *const *const u32).read();
        let owners = ((t.base + t.fit.owners) as *const *mut u8).read();
        let nodes = ((t.base + t.fit.owner_nodes) as *const usize).read();
        let entries = ((t.base + t.fit.owner_entries) as *const usize).read();
        if order.is_null() || owners.is_null() || nodes == 0 || entries == 0 {
            return result;
        }
        let mut given = 0;
        for i in 0..count {
            let id = (order.add(i).read() & 0xFFFF) as usize;
            if id == 0 {
                continue;
            }
            let owner = owners.add((id - 1) * 16);
            let byte = owner.add(0xE).read();
            if cap(byte) < FULL && is_kept(t, nodes, entries, owner) {
                owner.add(0xE).write(with_cap(byte, FULL));
                given += 1;
            }
        }
        if given > 0 {
            let before = GIVEN_BACK.fetch_add(given, Ordering::Relaxed);
            if before == 0 || (before + given).ilog2() != before.ilog2() {
                tracing::info!(total = before + given, "characters: textures the title had lowered given back");
            }
        }
    }
    result
}

/// Hooks the title's fitting of textures to its budget. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    let Some((m, fit)) = larp_game::hooks::hooks(blake3_hex).and_then(|h| h.mip_counts).and_then(|m| Some((m, m.budget_fit?)))
    else {
        tracing::warn!("characters: no table for this build, their textures are the title's");
        return;
    };
    let _ = TABLES.set(Tables { base, fit, starved: m.starved });
    let hook = budget_fit as *const () as usize;
    // SAFETY: the table is for this exact image (its hash), mapped at `base`, and no title
    // code runs yet; the entry's bytes are checked before they are changed.
    match unsafe { larp_loader::detour(base + fit.fit.rva, fit.fit.entry, fit.fit.rip_relative, hook, &ORIGINAL) } {
        Ok(()) => tracing::info!("characters and cars: their full textures are kept while character_detail is on (title+{:#x})", fit.fit.rva),
        Err(e) => tracing::warn!("characters: title+{:#x} not hooked: {e}; their textures are the title's", fit.fit.rva),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_archives_are_the_titles_hashes_of_their_paths() {
        for (at, path) in [
            (4, "platform:/ttdb/peds/ttdb_peds_0_3.ttpf"),
            (11, "platform:/ttdb/vehicles/ttdb_vehicles.ttpf"),
            (12, "platform:/ttdb/vehicles/ttdb_vehicles_loose_0_1.ttpf"),
            (13, "platform:/ttdb/vehicles/ttdb_vehicles_loose_1_1.ttpf"),
            (14, "platform:/ttdb/weapons/ttdb_weapons.ttpf"),
            (15, "platform:/ttdb/weapons/weapon_liveries.ttpf"),
        ] {
            assert_eq!(larp_hle::trainer::joaat(path), ARCHIVES[at], "{path}");
        }
    }

    #[test]
    fn a_cap_changes_its_own_bits_alone() {
        assert_eq!(with_cap(0b1010_0001, FULL), 0b1010_0111);
        assert_eq!(cap(0b1010_0111), 3);
        assert_eq!(with_cap(0b1111_1111, 1), 0b1111_0011);
        assert_eq!(cap(with_cap(0, 2)), 2);
    }

    /// One owner, its node, entry, texture page and archive, laid out as the title's.
    fn world(archive: u32) -> (Tables, Vec<u64>, [Vec<u8>; 5]) {
        let mut image = vec![0u64; 1024];
        let mut owner = vec![0u8; 16];
        owner[8..12].copy_from_slice(&1u32.to_le_bytes());
        let mut node = vec![0u8; 48];
        node[0x26..0x28].copy_from_slice(&1u16.to_le_bytes());
        let mut entry = vec![0u8; 16];
        entry[4..8].copy_from_slice(&((5u32 << 15) | 2).to_le_bytes());
        let mut page = vec![0u8; 64];
        page[2 * 8 + 4] = 7;
        let mut file = vec![0u8; 64];
        file[36..40].copy_from_slice(&archive.to_le_bytes());
        image[5] = page.as_ptr() as u64;
        image[256 + 7] = file.as_ptr() as u64;
        let none = larp_game::hooks::Function { rva: 0, entry: &[], rip_relative: &[] };
        let fit = MipBudgetFit {
            fit: none,
            owner_count: 0,
            owner_order: 0,
            owners: 0,
            owner_entries: 0,
            owner_nodes: 0,
            texinfo_tables: 0,
            archive_files: 256 * 8,
        };
        (Tables { base: image.as_ptr() as usize, fit, starved: 0 }, image, [owner, node, entry, page, file])
    }

    #[test]
    fn an_owner_is_kept_by_its_archive() {
        for (archive, yes) in [(ARCHIVES[4], true), (0x1234_5678, false)] {
            let (t, _image, [owner, node, entry, ..]) = world(archive);
            // SAFETY: the buffers above, alive to the end of the loop.
            let got = unsafe { is_kept(&t, node.as_ptr() as usize, entry.as_ptr() as usize, owner.as_ptr()) };
            assert_eq!(got, yes);
        }
        let (t, _image, [_, node, entry, ..]) = world(ARCHIVES[0]);
        let nobody = [0u8; 16];
        // SAFETY: as above; the owner names no node.
        assert!(!unsafe { is_kept(&t, node.as_ptr() as usize, entry.as_ptr() as usize, nobody.as_ptr()) });
    }
}
