//! A mutex taken by spinning a few microseconds before sleeping, for locks
//! held only briefly by many threads at once.
//!
//! The standard mutex spins a moment, then sleeps on the lock word; the one
//! that lets it go wakes it through the system. Where a section of the lock
//! lasts about a microsecond (the fed heap's announcements: a few hundred
//! bytes copied under it, from every title thread) the sleep and the wake
//! cost more than the section: one run's profile had 90% of announcements'
//! time in the lock's sleeps and wakes. Here a thread that finds the lock
//! held tries it again between growing pauses, for about ten microseconds,
//! and only then sleeps as before. A thread that never sleeps on the lock
//! also spares its holder the wake.

use std::sync::{Mutex, MutexGuard, TryLockError};

/// Pause rounds before sleeping: 1, 2, 4 ... 64 pauses, then 64 each round.
const ROUNDS: u32 = 12;

/// `mutex` held, poisoning ignored, spun for before sleeping.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    for round in 0..ROUNDS {
        match mutex.try_lock() {
            Ok(guard) => return guard,
            Err(TryLockError::Poisoned(e)) => return e.into_inner(),
            Err(TryLockError::WouldBlock) => {}
        }
        for _ in 0..1u32 << round.min(6) {
            std::hint::spin_loop();
        }
    }
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
