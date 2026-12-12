//! Submitting ahead: the title's queue submissions are prepared and sent to
//! the card on a thread of ours, in the order the title made them, and the
//! title's `ExecuteCommandLists` returns as soon as its lists' host sides
//! are taken from them.
//!
//! Why: a WPR profile of the city and the card-time lines had the title's
//! submitting thread spend about 17 ms of a heavy frame inside
//! `ExecuteCommandLists` (the submission's preparation: copies, uploads,
//! barriers, the host's own submit). The title's next frame waited behind
//! it. On the console that call only queues the lists; here it now does
//! the same, and the work goes on beside the title.
//!
//! What stays on the title's thread: what reads the title's lists
//! (`crate::list::detach`, `crate::list::detach_parts`) and frame
//! generation's note of an upscaler dispatch among them. Once detached the
//! title may reset its lists, as with a submission a waiting queue holds.
//!
//! What goes on our thread, in the title's order across every queue: the
//! submissions, and a queue's `Signal` or `Wait` made while submissions are
//! still queued (so it stays behind them).
//!
//! Where the title waits for everything queued so far ([`drain`]): its
//! present, the last release of a queue, a blocking fence wait with no
//! event, and a submission with no queue. A fence still reaches its value
//! only once the flight that writes it lands, so the title's fence waits
//! keep their order.
//!
//! `LARP_SUBMIT_AHEAD=0` turns it off. It needs late submission
//! (`crate::host::late`), off with `LARP_GPU_TIMING`.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

/// Calls queued at most before the title waits for room: about two heavy
/// frames' submissions, so the title never runs far ahead of the card's
/// feeding.
const MOST: usize = 96;

/// Whether submissions go ahead (default on; `LARP_SUBMIT_AHEAD=0` off).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let off = std::env::var("LARP_SUBMIT_AHEAD")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
        if off {
            tracing::info!("submit ahead: off (LARP_SUBMIT_AHEAD=0); submissions are sent on the title's thread");
            return false;
        }
        if !crate::host::late() {
            tracing::info!("submit ahead: off, submissions are waited for (LARP_GPU_TIMING)");
            return false;
        }
        tracing::info!(
            "submit ahead: the title's submissions are prepared and sent on gen-larp-submit, in its order \
             (LARP_SUBMIT_AHEAD=0 turns it off)"
        );
        true
    })
}

/// One call for our thread.
pub(crate) enum Work {
    /// A submission, its lists taken from the title's.
    Lists(crate::queue::Ahead),
    /// A queue's `Signal` or `Wait` behind queued submissions.
    Call(Box<dyn FnOnce() + Send>),
}

struct Line {
    queue: VecDeque<Work>,
    pushed: u64,
    done: u64,
}

static LINE: Mutex<Line> = Mutex::new(Line { queue: VecDeque::new(), pushed: 0, done: 0 });
/// Work was given.
static GIVEN: Condvar = Condvar::new();
/// Work was done (drains and the title waiting for room).
static RAN: Condvar = Condvar::new();
/// [`Line::pushed`] and [`Line::done`] for [`busy`] without the lock.
static PUSHED: AtomicU64 = AtomicU64::new(0);
static DONE: AtomicU64 = AtomicU64::new(0);
/// For the log line: calls given, title waits for room, drains that
/// waited, and their microseconds.
static COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

thread_local! {
    static OURS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn line() -> std::sync::MutexGuard<'static, Line> {
    crate::spunlock::lock(&LINE)
}

/// Whether calls given have not all run yet. False when off.
pub(crate) fn busy() -> bool {
    on() && PUSHED.load(Ordering::SeqCst) != DONE.load(Ordering::SeqCst)
}

fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let spawned = std::thread::Builder::new().name("gen-larp-submit".into()).spawn(run);
        if let Err(e) = spawned {
            tracing::error!(error = %e, "submit ahead: our thread would not start");
        }
    });
}

fn run() {
    OURS.set(true);
    // Above the title's threads' normal: the card waits on what this sends.
    // SAFETY: the current thread's pseudo handle.
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
    loop {
        let work = {
            let mut l = line();
            loop {
                if let Some(w) = l.queue.pop_front() {
                    break w;
                }
                l = GIVEN.wait(l).unwrap_or_else(|e| e.into_inner());
            }
        };
        match work {
            Work::Lists(ahead) => ahead.run(),
            Work::Call(call) => call(),
        }
        let mut l = line();
        l.done += 1;
        DONE.store(l.done, Ordering::SeqCst);
        drop(l);
        RAN.notify_all();
    }
}

/// Gives `work` to our thread, behind everything given before.
pub(crate) fn push(work: Work) {
    start();
    let mut l = line();
    if l.queue.len() >= MOST {
        COUNTS[1].fetch_add(1, Ordering::Relaxed);
        while l.queue.len() >= MOST {
            l = RAN.wait(l).unwrap_or_else(|e| e.into_inner());
        }
    }
    l.queue.push_back(work);
    l.pushed += 1;
    PUSHED.store(l.pushed, Ordering::SeqCst);
    drop(l);
    COUNTS[0].fetch_add(1, Ordering::Relaxed);
    GIVEN.notify_one();
}

/// Waits until every call given so far has run. Nothing when off, when
/// nothing is queued, or on our own thread.
pub(crate) fn drain() {
    if !busy() || OURS.get() {
        return;
    }
    let began = std::time::Instant::now();
    let mut l = line();
    let target = l.pushed;
    while l.done < target {
        l = RAN.wait(l).unwrap_or_else(|e| e.into_inner());
    }
    drop(l);
    COUNTS[2].fetch_add(1, Ordering::Relaxed);
    COUNTS[3].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
}

/// The line for the log, with the frame line: calls given, waits for room,
/// drains and their time, per frame over `frames`.
pub(crate) fn report(frames: u64) {
    if !on() || frames == 0 {
        return;
    }
    let take = |i: usize| COUNTS[i].swap(0, Ordering::Relaxed);
    let (given, full, drains, us) = (take(0), take(1), take(2), take(3));
    let f = frames as f64;
    tracing::info!(
        "submit ahead, per frame over {frames} frames: {:.1} calls sent on gen-larp-submit, {:.2} waits for room, \
         {:.1} drains waiting {:.2} ms",
        given as f64 / f,
        full as f64 / f,
        drains as f64 / f,
        us as f64 / f / 1000.0
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn calls_run_in_order_and_drain_waits_for_them() {
        use std::sync::{Arc, Mutex};
        // The line is the same as in play; `on()` is not asked here.
        let seen = Arc::new(Mutex::new(Vec::new()));
        for i in 0..200 {
            let seen = seen.clone();
            super::push(super::Work::Call(Box::new(move || seen.lock().unwrap().push(i))));
        }
        let mut l = super::line();
        let target = l.pushed;
        while l.done < target {
            l = super::RAN.wait(l).unwrap();
        }
        drop(l);
        assert_eq!(*seen.lock().unwrap(), (0..200).collect::<Vec<_>>());
    }
}
