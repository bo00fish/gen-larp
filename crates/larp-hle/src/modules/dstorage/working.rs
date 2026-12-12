//! The decoded zlib blocks read lately, kept in RAM (GEN-LARP).
//!
//! Aiming and zooming make the title ask for the same compressed blocks of
//! its archives again and again: the higher detail of what is in view comes
//! in, the lower goes, and back. The file's bytes are in Windows' cache by
//! then, but every request was inflated again on a decompression worker,
//! and a frame waited on it. A block read lately is now written from here.
//!
//! Only plain zlib requests of an archive on disk: BCPack blocks have their
//! store on disk (`store`), and a request from memory has no lasting name.
//! A block is known by its archive (its path, size and time of writing), its
//! offset and its two sizes, so a changed archive is never served old bytes.
//!
//! Each of the [`SHARDS`] keeps an order of its blocks; when one is full the
//! oldest goes, unless it was used again since it was put in or last passed
//! over (a second chance): what the camera keeps coming back to stays, a
//! drive through the city's new blocks pushes out what was used once.
//!
//! Size: [`budget_mb`] by the PC's RAM, `LARP_ZLIB_KEEP_MB` to set it (0 is
//! off, at most 2048).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

const SHARDS: usize = 8;
/// A block bigger than this is not kept: one of them would push out many.
const LARGEST: usize = 8 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Block {
    archive: (u64, u64, u64),
    offset: u64,
    packed: u32,
    size: u32,
}

impl Block {
    pub(super) fn new(archive: (u64, u64, u64), offset: u64, packed: u32, size: u32) -> Self {
        Self { archive, offset, packed, size }
    }

    fn shard(&self) -> usize {
        let h = self.archive.0 ^ self.offset.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(self.packed);
        (h >> 29) as usize % SHARDS
    }
}

#[derive(Default)]
struct Shard {
    bytes: usize,
    order: VecDeque<Block>,
    blocks: HashMap<Block, (Arc<[u8]>, bool)>,
}

impl Shard {
    fn get(&mut self, block: &Block) -> Option<Arc<[u8]>> {
        let (data, used) = self.blocks.get_mut(block)?;
        *used = true;
        Some(data.clone())
    }

    fn put(&mut self, block: Block, data: Arc<[u8]>, most: usize) {
        if data.len() > most || self.blocks.contains_key(&block) {
            return;
        }
        // Each block is in `order` once; one used again goes to the back
        // once, with its mark taken, so this ends.
        while self.bytes + data.len() > most {
            let Some(old) = self.order.pop_front() else { break };
            let again = match self.blocks.get_mut(&old) {
                Some((_, used)) => std::mem::take(used),
                None => continue,
            };
            if again {
                self.order.push_back(old);
            } else if let Some((gone, _)) = self.blocks.remove(&old) {
                self.bytes -= gone.len();
            }
        }
        self.bytes += data.len();
        self.order.push_back(block);
        self.blocks.insert(block, (data, false));
    }
}

/// MB kept for the PC's RAM in GiB (as `GlobalMemoryStatusEx` rounds it
/// down: a 16 GB PC says 15).
fn budget_mb(ram_gib: Option<u64>) -> usize {
    match ram_gib {
        Some(60..) => 768,
        Some(30..) => 384,
        Some(15..) => 128,
        _ => 0,
    }
}

/// The bytes each shard keeps (0: off).
fn shard_bytes() -> usize {
    static BYTES: OnceLock<usize> = OnceLock::new();
    *BYTES.get_or_init(|| {
        let mb = std::env::var("LARP_ZLIB_KEEP_MB")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or_else(|| budget_mb(super::total_ram_gib()))
            .min(2048);
        tracing::info!(mb, "dstorage: decoded zlib blocks kept in RAM (LARP_ZLIB_KEEP_MB)");
        mb * (1 << 20) / SHARDS
    })
}

fn shards() -> &'static [Mutex<Shard>; SHARDS] {
    static SHARDS_: OnceLock<[Mutex<Shard>; SHARDS]> = OnceLock::new();
    SHARDS_.get_or_init(|| std::array::from_fn(|_| Mutex::new(Shard::default())))
}

/// Hits, misses and bytes served from here.
static COUNTS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

pub(super) fn on() -> bool {
    shard_bytes() != 0
}

/// The block's decoded bytes, if it was decoded lately.
pub(super) fn get(block: &Block) -> Option<Arc<[u8]>> {
    let found = shards()[block.shard()].lock().unwrap_or_else(|e| e.into_inner()).get(block);
    match &found {
        Some(data) => {
            COUNTS[0].fetch_add(1, Relaxed);
            COUNTS[2].fetch_add(data.len() as u64, Relaxed);
        }
        None => {
            COUNTS[1].fetch_add(1, Relaxed);
        }
    }
    say();
    found
}

/// Keeps the block's decoded bytes.
pub(super) fn put(block: Block, data: &[u8]) {
    if data.len() > LARGEST {
        return;
    }
    let most = shard_bytes();
    shards()[block.shard()].lock().unwrap_or_else(|e| e.into_inner()).put(block, data.into(), most);
}

/// A line every 20,000 asks: how many were served from here.
fn say() {
    let hits = COUNTS[0].load(Relaxed);
    let asks = hits + COUNTS[1].load(Relaxed);
    if asks % 20_000 == 0 && asks != 0 {
        let kept: usize = shards().iter().map(|s| s.lock().unwrap_or_else(|e| e.into_inner()).bytes).sum();
        tracing::info!(
            asks,
            served = hits,
            served_mb = COUNTS[2].load(Relaxed) >> 20,
            kept_mb = kept >> 20,
            "dstorage: zlib blocks served from RAM, not inflated again"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(offset: u64) -> Block {
        Block::new((1, 2, 3), offset, 10, 100)
    }

    #[test]
    fn a_block_used_again_outlasts_one_used_once() {
        let mut s = Shard::default();
        let data = |b: u8| -> Arc<[u8]> { vec![b; 100].into() };
        s.put(block(0), data(0), 300);
        s.put(block(1), data(1), 300);
        s.put(block(2), data(2), 300);
        assert!(s.get(&block(0)).is_some());
        // Full: block 0 was used again, so block 1 goes.
        s.put(block(3), data(3), 300);
        assert!(s.get(&block(0)).is_some());
        assert!(s.get(&block(1)).is_none());
        assert_eq!(s.get(&block(3)).unwrap()[0], 3);
        assert!(s.bytes <= 300);
    }

    #[test]
    fn a_block_too_big_for_the_shard_is_not_kept() {
        let mut s = Shard::default();
        s.put(block(0), vec![0u8; 400].into(), 300);
        assert!(s.get(&block(0)).is_none());
        assert_eq!(s.bytes, 0);
    }

    #[test]
    fn another_archive_or_size_is_another_block() {
        let mut s = Shard::default();
        s.put(block(0), vec![7u8; 10].into(), 300);
        assert!(s.get(&Block::new((1, 2, 4), 0, 10, 100)).is_none());
        assert!(s.get(&Block::new((1, 2, 3), 0, 11, 100)).is_none());
        assert!(s.get(&block(0)).is_some());
    }

    #[test]
    fn the_budget_follows_the_ram() {
        assert_eq!(budget_mb(None), 0);
        assert_eq!(budget_mb(Some(7)), 0);
        assert_eq!(budget_mb(Some(15)), 128);
        assert_eq!(budget_mb(Some(31)), 384);
        assert_eq!(budget_mb(Some(63)), 768);
    }
}
