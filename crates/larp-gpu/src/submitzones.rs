//! The submit path's zones in the profiler (builds that are its client,
//! `larp_tracy::ON`; nothing otherwise): the title's queue calls and
//! present, the frame event wait, the layer's places around a submission
//! ([`enter`]), the stages of a submission one after another inside it
//! ([`submission`], [`to`]), and the waits and host calls inside those
//! ([`within`], [`host`]).
//!
//! A place entered is a zone until its guard goes; a stage is a zone from
//! its [`to`] until the next one or the end of the place it is in. A place
//! entered inside a stage is a zone inside the stage's, its own stages end
//! with it, and the stage goes on after it: zones end in the order they
//! began.
//! A reader of the trace finds the frames by "the title's present".
//!
//! With the card's times (`LARP_CARD_TIMES`, any build) each place's own
//! time is also summed, the time of the places entered inside it left out,
//! and printed behind the frame line ([`report`]): where the title's
//! `ExecuteCommandLists` spends the time the card stands without work.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use larp_tracy::Zone;

/// A place or stage that has a zone.
#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Place {
    // `Host::submit`, stage by stage.
    /// Waiting for the submission lock.
    Lock,
    /// `plan_card_order`.
    Plan,
    /// `late_blocked` and the settle or wait it asks for.
    Blocked,
    /// The sweep, with the settle made for it.
    Sweep,
    /// `make_waiting`, `shadow::preparing`.
    Begin,
    /// The one write-watch asking, its rechecks and the settles they ask for.
    AskOnce,
    /// `run_deferred` of each list (with its planned fills' wait).
    Steps,
    /// `prelude` of each list.
    Preludes,
    /// `Batch::flush`.
    Flush,
    /// `ask_once_end`, `take_snapshots`, the settle for card results.
    Snapshots,
    PiecesSend,
    TextureSend,
    SmallSend,
    CardBefore,
    /// The host's `ExecuteCommandLists` of the lists, its `Signal`, the
    /// card clock's signal.
    Execute,
    /// After the send: the ranges the flight declares, until the return.
    After,
    /// A submission that is waited for: from its execute to the return.
    Sync,
    // Outside `Host::submit`.
    /// The title's `ExecuteCommandLists`, outside what is below.
    Queue,
    /// `execute_late` around its submission: joining the line of flights.
    Join,
    /// `execute_late` after the join: the settle or wait it asks for
    /// (fewer than 256 lists in the air; bottom-of-pipe writes).
    Most,
    /// `land`: landed flights' lists reset and kept.
    Land,
    /// `queue::release_held`, outside the submissions it makes.
    Release,
    /// The title's present, outside the above.
    Present,
    /// The title's queue `Signal`.
    Signal,
    /// The title's queue `Wait`.
    Wait,
    /// The frame event wait (`frame::wait`, sleeping to the tick).
    FrameWait,
}

/// A wait or host call inside a place ([`within`]).
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Waiting for flights to land, or for the card.
    Landings,
    /// Waiting for the submission lock outside a submission.
    Lock,
    /// A host call of the layer's own: list resets and closes,
    /// `ExecuteCommandLists`, `UpdateTileMappings`, signals.
    Host,
}

thread_local! {
    /// The zone of the stage this thread is in.
    static STAGE: RefCell<Option<Zone>> = const { RefCell::new(None) };
    /// With the card's times (`LARP_CARD_TIMES`): the place or stage this
    /// thread is in and since when ([`timed`]).
    static TIMED: Cell<Option<(u8, Instant)>> = const { Cell::new(None) };
}

/// The places, as many as [`Place`] has.
const PLACES: usize = Place::FrameWait as usize + 1;

/// The names of the places in the log, in [`Place`]'s order.
const NAMES: [&str; PLACES] = [
    "lock", "plan", "late_blocked", "sweep", "make_waiting", "write-watch asking", "steps (copies, refreshes, fills)",
    "preludes", "flushes", "snapshots", "pieces_send", "texture_send", "small_send", "card_before", "execute and signal",
    "after the send", "waited-for submission", "the title's ExecuteCommandLists (outside the above)", "join the line",
    "wait under 256 lists", "land: lists reset", "release_held", "the title's present (outside the above)",
    "the title's Signal", "the title's Wait", "frame event wait",
];

/// Per place since the last report, its own time (not that of the places
/// entered inside it) in nanoseconds, summed over threads; and the times
/// it was entered.
static SUMS: [[AtomicU64; 2]; PLACES] = [const { [AtomicU64::new(0), AtomicU64::new(0)] }; PLACES];

/// Whether the places' times are summed: with the card's times.
fn timed() -> bool {
    crate::cardzones::times()
}

/// This thread leaves the place it is in now: its time goes to its sum.
/// What it was, to be gone on with later.
fn leave(now: Instant) -> Option<u8> {
    let (place, since) = TIMED.with(Cell::take)?;
    SUMS[usize::from(place)][0].fetch_add(now.duration_since(since).as_nanos() as u64, Relaxed);
    Some(place)
}

/// This thread is in `place` from `now`.
fn arrive(place: Option<u8>, now: Instant, counted: bool) {
    if let (Some(p), true) = (place, counted) {
        SUMS[usize::from(p)][1].fetch_add(1, Relaxed);
    }
    TIMED.with(|t| t.set(place.map(|p| (p, now))));
}

/// With the card's times, behind the frame line: per frame, each place's
/// own time and how often it was entered, the heaviest first.
pub(crate) fn report(frames: f64) {
    if !timed() || frames <= 0.0 {
        return;
    }
    let mut rows: Vec<(f64, f64, &str)> = SUMS
        .iter()
        .zip(NAMES)
        .map(|(s, name)| (s[0].swap(0, Relaxed) as f64 / 1e6 / frames, s[1].swap(0, Relaxed) as f64 / frames, name))
        .filter(|r| r.0 >= 0.005)
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let all: f64 = rows.iter().map(|r| r.0).sum();
    let rows: Vec<String> = rows.iter().map(|(ms, n, name)| format!("{name} {ms:.2} ({n:.1})")).collect();
    tracing::info!(
        "the submit path's places by their own time (LARP_CARD_TIMES), ms a frame over {frames:.0} frames, threads \
         added up ({all:.2} ms in all; times entered a frame): {}",
        rows.join("; ")
    );
}

fn of(place: Place) -> Zone {
    use larp_tracy::location as at;
    if !larp_tracy::connected() {
        return Zone::off();
    }
    Zone::at(match place {
        Place::Lock => at!("submit: the submission lock"),
        Place::Plan => at!("submit: plan_card_order"),
        Place::Blocked => at!("submit: late_blocked"),
        Place::Sweep => at!("submit: sweep"),
        Place::Begin => at!("submit: make_waiting"),
        Place::AskOnce => at!("submit: the write-watch asking"),
        Place::Steps => at!("submit: steps (copies, refreshes, fills)"),
        Place::Preludes => at!("submit: preludes"),
        Place::Flush => at!("submit: flushes"),
        Place::Snapshots => at!("submit: snapshots"),
        Place::PiecesSend => at!("submit: pieces_send"),
        Place::TextureSend => at!("submit: texture_send"),
        Place::SmallSend => at!("submit: small_send"),
        Place::CardBefore => at!("submit: card_before"),
        Place::Execute => at!("submit: execute and signal"),
        Place::After => at!("submit: after the send"),
        Place::Sync => at!("submit: waited-for submission"),
        Place::Queue => at!("the title's ExecuteCommandLists"),
        Place::Join => at!("execute_late: join the line"),
        Place::Most => at!("execute_late: the wait under 256 lists"),
        Place::Land => at!("land: lists reset"),
        Place::Release => at!("release_held"),
        Place::Present => at!("the title's present"),
        Place::Signal => at!("the title's queue Signal"),
        Place::Wait => at!("the title's queue Wait"),
        Place::FrameWait => at!("frame event wait"),
    })
}

/// A place's zone and the stage it interrupts, until the guard goes.
#[must_use]
pub(crate) struct Opened {
    zone: Option<Zone>,
    outer: Option<Zone>,
    /// With the card's times: the place this thread was in before.
    timed_outer: Option<Option<u8>>,
}

/// Leaves the place this thread is in for `place` (the card's times).
fn timed_enter(place: Place) -> Option<Option<u8>> {
    if !timed() {
        return None;
    }
    let now = Instant::now();
    let outer = leave(now);
    arrive(Some(place as u8), now, true);
    Some(outer)
}

/// In `place` until the guard goes.
pub(crate) fn enter(place: Place) -> Opened {
    let timed_outer = timed_enter(place);
    if !larp_tracy::ON {
        return Opened { zone: None, outer: None, timed_outer };
    }
    let zone = of(place);
    let outer = STAGE.with(|s| s.take());
    Opened { zone: Some(zone), outer, timed_outer }
}

/// `Host::submit` until the guard goes: its first stage is the lock.
pub(crate) fn submission() -> Opened {
    let timed_outer = timed_enter(Place::Lock);
    if !larp_tracy::ON {
        return Opened { zone: None, outer: None, timed_outer };
    }
    let zone = larp_tracy::zone!("submission");
    let outer = STAGE.with(|s| s.replace(Some(of(Place::Lock))));
    Opened { zone: Some(zone), outer, timed_outer }
}

impl Drop for Opened {
    fn drop(&mut self) {
        if let Some(outer) = self.timed_outer.take() {
            // Its last stage ends; the place it interrupted goes on.
            let now = Instant::now();
            leave(now);
            arrive(outer, now, false);
        }
        if !larp_tracy::ON {
            return;
        }
        // Its last stage, then itself, then the stage it interrupted
        // goes on: zones end in the order they began.
        drop(STAGE.with(|s| s.take()));
        drop(self.zone.take());
        let outer = self.outer.take();
        STAGE.with(|s| *s.borrow_mut() = outer);
    }
}

/// The next stage of a submission (or the next part of a place).
pub(crate) fn to(place: Place) {
    if timed() && TIMED.with(Cell::get).is_some() {
        let now = Instant::now();
        leave(now);
        arrive(Some(place as u8), now, true);
    }
    if !larp_tracy::ON {
        return;
    }
    drop(STAGE.with(|s| s.take()));
    let next = of(place);
    STAGE.with(|s| *s.borrow_mut() = Some(next));
}

/// A wait or host call, a zone until it goes.
pub(crate) fn within(kind: Kind) -> Zone {
    use larp_tracy::location as at;
    if !larp_tracy::connected() {
        return Zone::off();
    }
    Zone::at(match kind {
        Kind::Landings => at!("wait: landings or the card"),
        Kind::Lock => at!("wait: the submission lock"),
        Kind::Host => at!("host call"),
    })
}

/// `f`, a host call of the layer's own ([`Kind::Host`]).
pub(crate) fn host<R>(f: impl FnOnce() -> R) -> R {
    let _host = within(Kind::Host);
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_inside_another_takes_its_time_out_of_it() {
        let (outer, inner) = (Place::Sync as usize, Place::After as usize);
        let before = [SUMS[outer][0].load(Relaxed), SUMS[inner][0].load(Relaxed)];
        let t0 = Instant::now();
        arrive(Some(outer as u8), t0, true);
        let t1 = t0 + std::time::Duration::from_millis(3);
        let was = leave(t1);
        assert_eq!(was, Some(outer as u8));
        arrive(Some(inner as u8), t1, true);
        let t2 = t1 + std::time::Duration::from_millis(5);
        leave(t2);
        arrive(was, t2, false);
        leave(t2 + std::time::Duration::from_millis(1));
        assert_eq!(SUMS[outer][0].load(Relaxed) - before[0], 4_000_000);
        assert_eq!(SUMS[inner][0].load(Relaxed) - before[1], 5_000_000);
        assert_eq!(TIMED.with(Cell::get), None);
    }

    #[test]
    fn every_place_has_a_name() {
        assert_eq!(NAMES.len(), PLACES);
        assert_eq!(NAMES[Place::Steps as usize], "steps (copies, refreshes, fills)");
        assert_eq!(NAMES[Place::FrameWait as usize], "frame event wait");
    }
}
