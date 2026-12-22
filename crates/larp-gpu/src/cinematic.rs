//! Built-in cinematic grade (filmic, vivid, photoreal).
//!
//! Drawn at the present over the title's finished picture, after its own
//! tone mapping and grading (`crate::color_filter`, `planes`: `correct_scene`):
//! a colour grade belongs on the display-referred picture. On DLSS's linear
//! HDR output, before the title's tone mapping, the title's own grading undid
//! most of it.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// 0 = off, 1 = filmic, 2 = vivid, 3 = photoreal.
static MODE: AtomicU32 = AtomicU32::new(0);

pub fn ask(mode: u32) {
    MODE.store(mode.min(3), Relaxed);
}

pub fn mode() -> u32 {
    MODE.load(Relaxed)
}

/// The grade drawn at the present: the mode, 0 when off or when the output
/// is HDR (the grade is made for the display-referred SDR picture).
pub(crate) fn at_present() -> u32 {
    if crate::hdr::hdr_active() { 0 } else { mode() }
}
