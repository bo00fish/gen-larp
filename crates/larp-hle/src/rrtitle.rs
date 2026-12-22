//! Beer RR title-state owner: puts the title's reflection state into the
//! raw mode `LARP_RR_RAW_TITLE` asks for, before title threads start.
//!
//! Ported from larp-more-better v0.8.1 `rrtitle.rs` (GPL-3.0-or-later;
//! Beer lineage via Beer by Foxhound, readmet3xt-lab). Only Beer has a
//! placement path. The other plans need the rtultra reset hook.
//! Verification stays read-only unless `LARP_RR_RAW_READY=1` and the
//! host confirms it can consume raw reflections before the first frame.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The title's per-frame reflection mask getter (the `FRAME_MASK` site).
const FRAME_MASK_GETTER: usize = 0x0520_53D0;

static TELEMETRY: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleMode {
    Off,
    Beer,
    Hooks,
    Full,
}

impl TitleMode {
    fn name(self) -> &'static str {
        match self {
            TitleMode::Off => "off",
            TitleMode::Beer => "beer",
            TitleMode::Hooks => "hooks",
            TitleMode::Full => "full",
        }
    }
}

pub(crate) fn parse_title_mode(value: Option<&str>) -> TitleMode {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "0" | "off") => TitleMode::Off,
        Some("beer") => TitleMode::Beer,
        Some("hooks") => TitleMode::Hooks,
        Some("full") => TitleMode::Full,
        Some(other) => {
            tracing::warn!("LARP_RR_RAW_TITLE={other}: expected beer, hooks or full; leaving off");
            TitleMode::Off
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeMode {
    Off,
    Dense,
    Sparse,
}

pub(crate) fn parse_probe_mode(value: Option<&str>) -> ProbeMode {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "0" | "off") => ProbeMode::Off,
        Some("1" | "dense") => ProbeMode::Dense,
        Some("sparse") => ProbeMode::Sparse,
        Some(other) => {
            tracing::warn!("LARP_RR_RAW_PROBE={other}: expected 1 or sparse; leaving off");
            ProbeMode::Off
        }
    }
}

/// The reflection probe asked for at boot by `LARP_RR_RAW_PROBE`.
pub fn probe_mode() -> ProbeMode {
    static MODE: OnceLock<ProbeMode> = OnceLock::new();
    *MODE.get_or_init(|| parse_probe_mode(std::env::var("LARP_RR_RAW_PROBE").ok().as_deref()))
}

/// The raw reflection title mode asked for at boot by `LARP_RR_RAW_TITLE`.
pub fn title_mode() -> TitleMode {
    static MODE: OnceLock<TitleMode> = OnceLock::new();
    *MODE.get_or_init(|| parse_title_mode(std::env::var("LARP_RR_RAW_TITLE").ok().as_deref()))
}

pub(crate) fn boot_mode(
    title: TitleMode,
    requested: bool,
    backend: Result<(), &'static str>,
) -> Result<TitleMode, &'static str> {
    match (requested, backend) {
        (false, _) => Err("rr_raw_unset"),
        (true, Err(reason)) => Err(reason),
        (true, Ok(())) => Ok(asked_mode(title)),
    }
}

/// Vodka adaptation: RR is a packed feature of DLSS Super Resolution
/// (`NVSDK_NGX_Feature_SuperSamplingDenoising`), not its own upscaler id as
/// in LMB (`DLSS_RR`), so the gate is: DLSS asked at boot, the layer's
/// upscaler answering, RR asked, the NGX RR runtime there, and the alias
/// pool not shared.
pub(crate) fn startup_backend(boot_upscaler: Option<u32>) -> Result<(), &'static str> {
    use larp_gpu::dlss;
    backend_for(boot_upscaler, || {
        dlss::answers() && dlss::rr_at_start() && larp_gpu::rr::asked() && dlss::rr_active()
    })?;
    if larp_gpu::cardmem::share_pool() { Err("alias_pool_shared") } else { Ok(()) }
}

pub(crate) fn backend_for(
    boot_upscaler: Option<u32>,
    rr_there: impl FnOnce() -> bool,
) -> Result<(), &'static str> {
    if boot_upscaler != Some(larp_gpu::dlss::DLSS) {
        Err("boot_upscaler_not_rr")
    } else if !rr_there() {
        Err("rr_not_there")
    } else {
        Ok(())
    }
}

fn asked_mode(title: TitleMode) -> TitleMode {
    if title == TitleMode::Off { TitleMode::Beer } else { title }
}

fn gpu_mode(mode: TitleMode) -> larp_gpu::rrraw::TitleMode {
    match mode {
        TitleMode::Beer => larp_gpu::rrraw::TitleMode::Beer,
        TitleMode::Full => larp_gpu::rrraw::TitleMode::Full,
        TitleMode::Off | TitleMode::Hooks => larp_gpu::rrraw::TitleMode::Hooks,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Check,
    Write(&'static [u8]),
    FrameHook,
    TraceStub,
    CutStub,
    SpatialStub,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Site {
    pub(crate) name: &'static str,
    pub(crate) beer_site: u8,
    pub(crate) rva: usize,
    pub(crate) expect: &'static [u8],
    pub(crate) place: Place,
}

const HALF_GRID: &[u8] = &[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
const FULL_GRID: &[u8] = &[0; 12];

pub(crate) const BEER_SITES: [Site; 7] = [
    Site {
        name: "upscale_store",
        beer_site: 1,
        rva: 0x015E_B674,
        expect: &[0x0f, 0x97, 0x05, 0xdd, 0x28, 0x56, 0x05],
        place: Place::Write(&[0xc6, 0x05, 0xdd, 0x28, 0x56, 0x05, 0x00]),
    },
    Site {
        name: "spatial_store",
        beer_site: 2,
        rva: 0x01EE_D726,
        expect: &[0x8b, 0x8d, 0x38, 0x01, 0x00, 0x00],
        place: Place::Write(&[0x31, 0xc9, 0x0f, 0x1f, 0x40, 0x00]),
    },
    Site {
        name: "cut_each_frame",
        beer_site: 3,
        rva: 0x0022_AF09,
        expect: &[0x0f, 0x84, 0x03, 0x01, 0x00, 0x00],
        place: Place::Write(&[0x66, 0x0f, 0x1f, 0x44, 0x00, 0x00]),
    },
    Site { name: "grid_low", beer_site: 4, rva: 0x06B4_D780, expect: HALF_GRID, place: Place::Write(FULL_GRID) },
    Site { name: "grid_medium", beer_site: 5, rva: 0x06B4_D880, expect: HALF_GRID, place: Place::Write(FULL_GRID) },
    Site { name: "grid_high", beer_site: 6, rva: 0x06B4_D980, expect: HALF_GRID, place: Place::Write(FULL_GRID) },
    Site {
        name: "no_screen_space",
        beer_site: 7,
        rva: 0x0359_2879,
        expect: &[0x0f, 0x93, 0xc0],
        place: Place::Write(&[0xb0, 0x00, 0x90]),
    },
];

pub(crate) const ROUTE_SITES: [Site; 7] = [
    Site {
        name: "route_pick",
        beer_site: 0,
        rva: 0x007E_93FB,
        expect: &[0x75, 0x09, 0x83, 0x3d, 0x68, 0xf0, 0x3a, 0x07, 0x00, 0x74, 0x28, 0xe8, 0x35, 0xbd, 0x88, 0xff, 0x8a, 0x0d, 0x5b, 0xf0, 0x3a, 0x07, 0x80, 0xe1, 0x40, 0x80, 0xf9, 0x01, 0xb9, 0x07, 0x00, 0x00, 0x00, 0x83, 0xd9, 0x00, 0x84, 0xc0, 0xb8, 0x06, 0x00, 0x00, 0x00, 0x0f, 0x45, 0xc1, 0x48, 0x83, 0xc4, 0x28, 0xc3, 0xe8, 0xcd, 0x3a, 0xef, 0x04, 0x89, 0x05, 0x33, 0xf0, 0x3a, 0x07, 0xeb, 0xcb],
        place: Place::Check,
    },
    Site {
        name: "route_caps_fill",
        beer_site: 0,
        rva: 0x056D_CF00,
        expect: &[0x56, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d, 0x74, 0x24, 0x24, 0x48, 0x8d, 0x4c, 0x24, 0x28, 0xc7, 0x06, 0x00, 0x00, 0x00, 0x00, 0x48, 0x89, 0x31, 0xe8, 0xf3, 0x91, 0x19, 0xfb, 0x8b, 0x06, 0x48, 0x83, 0xc4, 0x30, 0x5e, 0xc3],
        place: Place::Check,
    },
    Site {
        name: "route_caps_query",
        beer_site: 0,
        rva: 0x0087_6110,
        expect: &[0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0x31, 0xc9, 0xe8, 0x91, 0x32, 0xf7, 0xff, 0x48, 0x85, 0xc0, 0x74, 0x0d, 0x48, 0x8b, 0x16, 0x4c, 0x8b, 0x00, 0x48, 0x89, 0xc1, 0x41, 0xff, 0x50, 0x08, 0xb9, 0x01, 0x00, 0x00, 0x00, 0xe8, 0x75, 0x32, 0xf7, 0xff, 0x48, 0x85, 0xc0, 0x74, 0x0d, 0x48, 0x8b, 0x16, 0x4c, 0x8b, 0x00, 0x48, 0x89, 0xc1, 0x41, 0xff, 0x50, 0x08, 0xb9, 0x02, 0x00, 0x00, 0x00, 0xe8, 0x59, 0x32, 0xf7, 0xff, 0x48, 0x85, 0xc0, 0x74, 0x0d, 0x48, 0x8b, 0x16, 0x4c, 0x8b, 0x00, 0x48, 0x89, 0xc1, 0x41, 0xff, 0x50, 0x08, 0xb9, 0x03, 0x00, 0x00, 0x00, 0xe8, 0x3d, 0x32, 0xf7, 0xff, 0x48, 0x85, 0xc0, 0x74, 0x0d, 0x48, 0x8b, 0x16, 0x4c, 0x8b, 0x00, 0x48, 0x89, 0xc1, 0x41, 0xff, 0x50, 0x08, 0xb9, 0x04, 0x00, 0x00, 0x00, 0xe8, 0x21, 0x32, 0xf7, 0xff, 0x48, 0x85, 0xc0, 0x74, 0x0d, 0x48, 0x8b, 0x16, 0x4c, 0x8b, 0x00, 0x48, 0x89, 0xc1, 0x41, 0xff, 0x50, 0x08, 0xb9, 0x05, 0x00, 0x00, 0x00, 0xe8, 0x05, 0x32, 0xf7, 0xff, 0x48, 0x85, 0xc0, 0x74, 0x0d, 0x48, 0x8b, 0x16, 0x4c, 0x8b, 0x00, 0x48, 0x89, 0xc1, 0x41, 0xff, 0x50, 0x08, 0xb9, 0x06, 0x00, 0x00, 0x00, 0xe8, 0xe9, 0x31, 0xf7, 0xff, 0x48, 0x85, 0xc0, 0x74, 0x0d, 0x48, 0x8b, 0x16, 0x4c, 0x8b, 0x00, 0x48, 0x89, 0xc1, 0x41, 0xff, 0x50, 0x08, 0xb9, 0x07, 0x00, 0x00, 0x00, 0xe8, 0xcd, 0x31, 0xf7, 0xff, 0x48, 0x85, 0xc0, 0x74, 0x15, 0x48, 0x8b, 0x08, 0x48, 0x8b, 0x16, 0x4c, 0x8b, 0x41, 0x08, 0x48, 0x89, 0xc1, 0x48, 0x83, 0xc4, 0x20, 0x5e, 0x49, 0xff, 0xe0, 0x90, 0x48, 0x83, 0xc4, 0x20, 0x5e, 0xc3],
        place: Place::Check,
    },
    Site {
        name: "route_providers",
        beer_site: 0,
        rva: 0x007E_93B0,
        expect: &[0x48, 0x83, 0xec, 0x28, 0x83, 0xf9, 0x06, 0x75, 0x11, 0xe8, 0xd2, 0x00, 0x00, 0x00, 0x48, 0x8d, 0x05, 0x7b, 0xfc, 0x3a, 0x07, 0x48, 0x83, 0xc4, 0x28, 0xc3, 0x83, 0xf9, 0x07, 0x74, 0x04, 0x31, 0xc0, 0xeb, 0xf2, 0xe8, 0xe8, 0x07, 0xef, 0x04, 0x48, 0x8d, 0x05, 0x29, 0xfa, 0x3a, 0x07, 0xeb, 0xe4],
        place: Place::Check,
    },
    Site {
        name: "route_fidelityfx_once",
        beer_site: 0,
        rva: 0x056D_9BC0,
        expect: &[0x48, 0x83, 0xec, 0x28, 0x8b, 0x0d, 0x62, 0xef, 0x72, 0x01, 0x65, 0x48, 0x8b, 0x14, 0x25, 0x58, 0x00, 0x00, 0x00, 0x8b, 0x05, 0x5f, 0xf4, 0x4b, 0x02, 0x48, 0x8b, 0x0c, 0xca, 0x3b, 0x81, 0x04, 0x00, 0x00, 0x00, 0x7e, 0x2a, 0x48, 0x8d, 0x0d, 0x4c, 0xf4, 0x4b, 0x02, 0xe8, 0xdb, 0x1c, 0xf0, 0xff, 0x83, 0x3d, 0x40, 0xf4, 0x4b, 0x02, 0xff, 0x75, 0x15, 0xe8, 0x21, 0x00, 0x00, 0x00, 0x48, 0x8d, 0x0d, 0x32, 0xf4, 0x4b, 0x02, 0x48, 0x83, 0xc4, 0x28, 0xe9, 0x25, 0x1d, 0xf0, 0xff, 0x90, 0x48, 0x83, 0xc4, 0x28, 0xc3],
        place: Place::Check,
    },
    Site {
        name: "route_fidelityfx_made",
        beer_site: 0,
        rva: 0x056D_9C20,
        expect: &[0xc5, 0xf8, 0x28, 0x0d, 0x08, 0x9b, 0xa8, 0x00, 0xc5, 0xf8, 0x28, 0x1d, 0x10, 0x9b, 0xa8, 0x00, 0xc5, 0xf8, 0x28, 0x15, 0x18, 0x9b, 0xa8, 0x00, 0x31, 0xc0, 0xc5, 0xf8, 0x57, 0xc0, 0x48, 0x8d, 0x0d, 0x0b, 0x6f, 0xc2, 0x00, 0xc7, 0x05, 0xc1, 0xf1, 0x4b, 0x02, 0x07, 0x00, 0x00, 0x00, 0x48, 0x89, 0x05, 0xce, 0xf1, 0x4b, 0x02, 0xc5, 0xfc, 0x11, 0x05, 0xde, 0xf1, 0x4b, 0x02, 0xc5, 0xfc, 0x11, 0x05, 0xfa, 0xf1, 0x4b, 0x02, 0xc5, 0xfc, 0x11, 0x05, 0x0a, 0xf2, 0x4b, 0x02, 0x48, 0x89, 0x0d, 0x93, 0xf1, 0x4b, 0x02],
        place: Place::Check,
    },
    Site {
        name: "route_fidelityfx_caps",
        beer_site: 0,
        rva: 0x05EB_E2D0,
        expect: &[0x80, 0x0a, 0x40, 0xc3],
        place: Place::Check,
    },
];

pub(crate) const FRAME_HOOK: Site = Site {
    name: "frame_hook",
    beer_site: 0,
    rva: 0x0022_AEF9,
    expect: &[0xe8, 0x62, 0x37, 0xe0, 0x01],
    place: Place::FrameHook,
};

pub(crate) const TRACE_STUB: Site = Site {
    name: "trace_stub",
    beer_site: 0,
    rva: 0x0359_2869,
    expect: &[
        0xc5, 0xfa, 0x10, 0x05, 0x4b, 0x90, 0x5b, 0x07, 0xc5, 0xf8, 0x2e, 0x05, 0x5f, 0x46, 0xa3, 0x02, 0x0f, 0x93,
        0xc0,
    ],
    place: Place::TraceStub,
};

pub(crate) const CUT_STUB: Site = Site {
    name: "cut_stub",
    beer_site: 0,
    rva: 0x0022_AF02,
    expect: &[0x80, 0x3d, 0x2f, 0x31, 0x92, 0x06, 0x00],
    place: Place::CutStub,
};

pub(crate) const SPATIAL_STUB: Site = Site {
    name: "spatial_stub",
    beer_site: 0,
    rva: 0x01EE_D73E,
    expect: &[0x89, 0x0d, 0xec, 0x08, 0xc6, 0x04],
    place: Place::SpatialStub,
};

pub(crate) const FRAME_PUBLISH: Site = Site {
    name: "frame_publish",
    beer_site: 0,
    rva: 0x0022_AF7F,
    expect: &[
        0xe8, 0x4c, 0xa4, 0xfd, 0x04, 0x8b, 0x0d, 0x16, 0x32, 0x54, 0x08, 0x41, 0xb8, 0xff, 0xff, 0x00, 0x00, 0xba,
        0x3f, 0x00, 0x00, 0x00, 0xc5, 0xf9, 0xef, 0xc0, 0xff, 0xc1, 0x84, 0xc0, 0x41, 0x0f, 0x45, 0xd0, 0x21, 0xca,
        0x80, 0x3d, 0x26, 0x32, 0x54, 0x08, 0x00, 0x89, 0x15, 0xf0, 0x31, 0x54, 0x08, 0x89, 0x15, 0x3a, 0x32,
        0x54, 0x08,
    ],
    place: Place::Check,
};

pub(crate) const FRAME_MASK: Site = Site {
    name: "frame_mask",
    beer_site: 0,
    rva: FRAME_MASK_GETTER,
    expect: &[
        0xe9, 0x0b, 0x00, 0x00, 0x00, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0x56, 0x48,
        0x83, 0xec, 0x20, 0x8b, 0x05, 0x41, 0x37, 0xc0, 0x01, 0x65, 0x48, 0x8b, 0x0c, 0x25, 0x58, 0x00, 0x00, 0x00,
        0x48, 0x8b, 0x04, 0xc1, 0x80, 0xb8, 0x08, 0x00, 0x00, 0x00, 0x00, 0x74, 0x5b, 0x65, 0x48, 0x8b, 0x04, 0x25,
        0x58, 0x00, 0x00, 0x00, 0x48, 0x8b, 0x08, 0x8b, 0x81, 0xd8, 0x12, 0x00, 0x00, 0xa8, 0x06, 0x75, 0x25, 0x8b,
        0x15, 0x0f, 0x37, 0xc0, 0x01, 0x65, 0x4c, 0x8b, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00, 0x49, 0x8b, 0x14, 0xd0,
        0x80, 0xba, 0x08, 0x00, 0x00, 0x00, 0x00, 0x74, 0x30, 0xb9, 0x58, 0x00, 0x00, 0x00, 0xa8, 0x20, 0x74, 0x05,
        0xb9, 0x5c, 0x00, 0x00, 0x00, 0x48, 0x8d, 0x05, 0x70, 0xb8, 0x00, 0x05, 0x48, 0x63, 0x04, 0x01, 0x48, 0x8d,
        0x0d, 0xed, 0x51, 0x45, 0x02, 0x8a, 0x04, 0x08, 0x48, 0x83, 0xc4, 0x20, 0x5e, 0xc3, 0xe8, 0x33, 0x65, 0x3d,
        0x00, 0xeb, 0x9e, 0x48, 0x8d, 0xb1, 0xd8, 0x12, 0x00, 0x00, 0xe8, 0x25, 0x65, 0x3d, 0x00, 0x8b, 0x06, 0xeb,
        0xc0,
    ],
    place: Place::Check,
};

fn checked(site: Site) -> Site {
    Site { place: Place::Check, ..site }
}

pub(crate) fn plan(mode: TitleMode) -> Vec<Site> {
    match mode {
        TitleMode::Off => Vec::new(),
        TitleMode::Beer => [ROUTE_SITES.as_slice(), BEER_SITES.as_slice()].concat(),
        TitleMode::Hooks | TitleMode::Full => {
            let [s1, s2, s3, s4, s5, s6, s7] = BEER_SITES;
            let hooked = [
                checked(s2),
                checked(s3),
                checked(s7),
                FRAME_PUBLISH,
                FRAME_MASK,
                s1,
                SPATIAL_STUB,
                CUT_STUB,
                FRAME_HOOK,
                TRACE_STUB,
                s4,
                s5,
                s6,
            ];
            [ROUTE_SITES.as_slice(), hooked.as_slice()].concat()
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ArmOutcome {
    pub(crate) matched: Vec<bool>,
    pub(crate) placed: Vec<bool>,
    pub(crate) ok: bool,
    pub(crate) partly_patched: bool,
    pub(crate) reason: String,
    pub(crate) code: &'static str,
}

impl ArmOutcome {
    fn refused(reason: &'static str) -> Self {
        ArmOutcome {
            matched: Vec::new(),
            placed: Vec::new(),
            ok: false,
            partly_patched: false,
            reason: reason.to_owned(),
            code: reason,
        }
    }

    pub(crate) fn report(&self, mode: TitleMode, sites: &[Site]) -> larp_gpu::rrraw::ArmReport {
        // ArmReport::complete checks only bit masks. A successful dry run
        // or a rollback failure must never look like a complete Beer arm.
        larp_gpu::rrraw::ArmReport {
            sites: if self.ok { self.sites_mask(sites) } else { 0 },
            hooks: if self.ok { self.hooks_mask(sites) } else { 0 },
            title: gpu_mode(mode),
            reason: self.code,
        }
    }

    pub(crate) fn startup_error(&self) -> Result<(), String> {
        if self.partly_patched {
            return Err(format!("LARP_RR_RAW_TITLE left the title partly patched: {}", self.reason));
        }
        Ok(())
    }

    pub(crate) fn sites_mask(&self, sites: &[Site]) -> u8 {
        sites
            .iter()
            .zip(&self.matched)
            .filter(|(s, m)| **m && s.beer_site > 0)
            .fold(0, |mask, (s, _)| mask | 1 << (s.beer_site - 1))
    }

    pub(crate) fn hooks_mask(&self, sites: &[Site]) -> u8 {
        self.placed_mask(sites, Place::FrameHook, Place::TraceStub)
    }

    pub(crate) fn stubs_mask(&self, sites: &[Site]) -> u8 {
        self.placed_mask(sites, Place::CutStub, Place::SpatialStub)
    }

    fn placed_mask(&self, sites: &[Site], first: Place, second: Place) -> u8 {
        sites.iter().zip(&self.placed).fold(0, |mask, (s, &placed)| match placed {
            true if s.place == first => mask | 1,
            true if s.place == second => mask | 2,
            _ => mask,
        })
    }
}

fn bits(mask: u8, n: u8) -> String {
    (0..n).map(|i| if mask & 1 << i != 0 { '1' } else { '0' }).collect()
}

/// Match every guard and every destination before preparing the host. The
/// loader compares the old bytes again on each patch, including on undo.
fn arm_sites(
    sites: &[Site],
    read: impl Fn(&Site) -> Option<Vec<u8>>,
    tls: &[TlsGuard],
    ready: bool,
    host_ready: impl FnOnce() -> Result<(), &'static str>,
    mut patch: impl FnMut(&Site, &[u8], &[u8]) -> Result<(), String>,
    accept: impl FnOnce(larp_gpu::rrraw::ArmReport) -> bool,
) -> ArmOutcome {
    let matched = sites
        .iter()
        .map(|s| read(s).is_some_and(|live| matches_site(s, &live, tls)))
        .collect();
    let mut outcome = dry_outcome(sites, matched);
    if !ready || outcome.code == "bytes_differ" {
        return outcome;
    }
    if let Err(reason) = host_ready() {
        return ArmOutcome::refused(reason);
    }

    for (i, s) in sites.iter().enumerate() {
        let Place::Write(new) = s.place else { continue };
        // A write site must match stock bytes exactly, so s.expect is the
        // pre-write snapshot. Include even a failing write if it changed.
        let result = patch(s, s.expect, new);
        let live = read(s);
        outcome.placed[i] = live.as_deref() != Some(s.expect);
        if result.is_err() || live.as_deref() != Some(new) {
            outcome.code = "not_placed";
            let why = result.err().unwrap_or_else(|| "readback".to_owned());
            outcome.reason = format!("{}_not_placed({why})", s.name);
            break;
        }
    }
    if outcome.code != "not_placed" {
        outcome.ok = true;
        outcome.code = "ok";
        outcome.reason = "armed".to_owned();
        let report = outcome.report(TitleMode::Beer, sites);
        if report.complete() && accept(report) {
            return outcome;
        }
        outcome.ok = false;
        outcome.code = "host_refused";
        outcome.reason = outcome.code.to_owned();
    }

    for (s, placed) in sites.iter().zip(&mut outcome.placed).rev() {
        let Place::Write(new) = s.place else { continue };
        if *placed {
            // Never overwrite unknown bytes, even when undoing. Attempt
            // every remaining undo if one fails, then refuse startup.
            if patch(s, new, s.expect).is_ok() && read(s).as_deref() == Some(s.expect) {
                *placed = false;
            } else {
                outcome.partly_patched = true;
                outcome.reason.push_str(&format!("_undo_failed({})", s.name));
            }
        }
    }
    outcome
}

pub(crate) fn refusal(base: usize, settings_hooked: bool, reset_hooked: bool) -> Option<&'static str> {
    if base == 0 {
        Some("no_image_base")
    } else if !settings_hooked {
        Some("settings_hook_missing")
    } else if !reset_hooked {
        Some("reset_hook_missing")
    } else {
        None
    }
}

const HELD: &str = "grid,upscale_off";

pub(crate) fn arm_line(mode: TitleMode, sites: &[Site], outcome: &ArmOutcome) -> String {
    format!(
        "LARP_RR_RAW_TITLE mode={} ok={} sites={} hooks={} stubs={} held={} reason={}",
        mode.name(),
        u8::from(outcome.ok),
        bits(outcome.sites_mask(sites), 7),
        bits(outcome.hooks_mask(sites), 2),
        bits(outcome.stubs_mask(sites), 2),
        if outcome.ok { HELD } else { "none" },
        outcome.reason
    )
}

fn log_arm(mode: TitleMode, sites: &[Site], outcome: &ArmOutcome) {
    tracing::info!("{}", arm_line(mode, sites, outcome));
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Asked {
    pub(crate) title: TitleMode,
    pub(crate) requested: bool,
    pub(crate) probe: ProbeMode,
}

fn asked_at_boot() -> Asked {
    Asked { title: title_mode(), requested: larp_gpu::rrraw::requested(), probe: probe_mode() }
}

fn hand_to_host(report: larp_gpu::rrraw::ArmReport) {
    larp_gpu::rrraw::arm(report);
}

fn note_telemetry(requested: bool, probe: ProbeMode) {
    if settings_wanted(requested, probe) {
        TELEMETRY.store(true, Relaxed);
    }
}

pub(crate) fn settings_wanted(requested: bool, probe: ProbeMode) -> bool {
    requested || probe != ProbeMode::Off
}

pub(crate) fn raw_asked(title: TitleMode, requested: bool) -> bool {
    requested || title != TitleMode::Off
}

fn refuse(title: TitleMode, requested: bool, reason: &'static str, report: impl FnOnce(larp_gpu::rrraw::ArmReport)) {
    if !raw_asked(title, requested) {
        return;
    }
    let mode = asked_mode(title);
    let outcome = ArmOutcome::refused(reason);
    log_arm(mode, &[], &outcome);
    if requested {
        report(outcome.report(mode, &[]));
    }
}

/// Logs why the title mode asked for by `LARP_RR_RAW_TITLE` was not tried on this boot.
pub fn refuse_at_boot(reason: &'static str) {
    refuse_asked(asked_at_boot(), reason, hand_to_host);
}

fn refuse_asked(asked: Asked, reason: &'static str, report: impl FnOnce(larp_gpu::rrraw::ArmReport)) {
    let Asked { title, requested, probe } = asked;
    note_telemetry(requested, probe);
    refuse(title, requested, if requested { reason } else { "rr_raw_unset" }, report);
}

pub(crate) fn hooked_mode(mode: TitleMode) -> bool {
    matches!(mode, TitleMode::Hooks | TitleMode::Full)
}

/// Logs that the probe samples nothing on this boot, when the title's per-frame callback is not placed.
pub fn probe_unavailable(reason: &str) {
    if probe_mode() != ProbeMode::Off {
        tracing::info!("LARP_RR_RAW_PROBE unavailable reason={reason}");
    }
}

/// A successful match alone never authorizes a host arm.
fn dry_outcome(sites: &[Site], matched: Vec<bool>) -> ArmOutcome {
    let placed = vec![false; sites.len()];
    match matched.iter().position(|m| !m) {
        Some(i) => ArmOutcome {
            matched,
            placed,
            ok: false,
            partly_patched: false,
            reason: format!("{}_bytes_differ", sites[i].name),
            code: "bytes_differ",
        },
        None => ArmOutcome {
            matched,
            placed,
            ok: false,
            partly_patched: false,
            reason: "dry_run".to_owned(),
            code: "dry_run",
        },
    }
}

struct TlsGuard {
    site: Site,
    written: Vec<u8>,
}

fn matches_site(site: &Site, live: &[u8], tls: &[TlsGuard]) -> bool {
    live == site.expect
        || (site.place == Place::Check && tls.iter().any(|g| g.site == *site && g.written == live))
}

/// Vodka redirects each gs:[58h] load to a register-specific 32-byte
/// thunk. Check that only these instructions changed during mapping, and
/// that every call names the same allocation. Later comparisons include
/// the complete captured rel32, even for the single-load route guard.
fn tls_page(at: usize, original: &[u8], written: &[u8]) -> Option<usize> {
    if original.len() != written.len() {
        return None;
    }
    let mut page = None;
    let mut i = 0;
    while i < original.len() {
        if original[i] == written[i] {
            i += 1;
            continue;
        }
        let &[0x65, rex @ (0x48 | 0x4c), 0x8b, rm, 0x25, 0x58, 0, 0, 0] = original.get(i..i + 9)? else {
            return None;
        };
        let reg = usize::from((rm >> 3) & 7 | (rex & 4) << 1);
        let call = &written[i..i + 9];
        if rm & 0xc7 != 4 || reg == 4 || call[0] != 0xe8 || call[5..] != [0x0f, 0x1f, 0x40, 0] {
            return None;
        }
        let rel = i32::from_le_bytes(call[1..5].try_into().ok()?);
        let target = at.checked_add(i + 5)?.checked_add_signed(rel as isize)?;
        let base = target.checked_sub(reg * 32)?;
        if base == 0 || !base.is_multiple_of(0x10000) || page.is_some_and(|p| p != base) {
            return None;
        }
        page = Some(base);
        i += 9;
    }
    page
}

fn read_site(base: usize, size_of_image: usize, site: &Site) -> Option<Vec<u8>> {
    use windows_sys::Win32::System::{Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess};
    let len = site.expect.len();
    if site.rva.checked_add(len)? > size_of_image {
        return None;
    }
    let at = base.checked_add(site.rva)?;
    let mut bytes = vec![0; len];
    let mut n = 0;
    // SAFETY: the destination has len bytes. The OS checks the source,
    // including unmapped gaps or inaccessible pages in the image.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as _, bytes.as_mut_ptr().cast(), len, &mut n) };
    (ok != 0 && n == len).then_some(bytes)
}

/// The two TLS-containing check sites, sampled immediately after `load`
/// while the original prepared bytes are still available and before hooks.
/// It owns what it sampled: `prepared` is dropped long before the arm.
pub struct BootImage {
    base: usize,
    size_of_image: usize,
    known: bool,
    tls: Vec<TlsGuard>,
}

pub fn loaded(image: &larp_loader::LoadedImage, prepared: &larp_loader::PreparedImage) -> BootImage {
    let known = larp_game::identify(prepared.original_hash.to_hex().as_str()).is_some();
    let mut boot = BootImage {
        base: image.base(),
        size_of_image: image.info().size_of_image as usize,
        known,
        tls: Vec::new(),
    };
    if !known || !larp_gpu::rrraw::requested() || !matches!(larp_loader::title_tls_index(), Some(1..)) {
        return boot;
    }
    let mut page = None;
    for site in [FRAME_MASK, ROUTE_SITES[4]] {
        let Some(offset) = prepared.info.rva_to_file_offset(site.rva as u32) else { continue };
        let start = offset as usize;
        if prepared.bytes.get(start..start + site.expect.len()) != Some(site.expect) {
            continue;
        }
        let Some(written) = read_site(boot.base, boot.size_of_image, &site) else { continue };
        let Some(base) = tls_page(boot.base + site.rva, site.expect, &written) else { continue };
        if page.is_some_and(|p| p != base) {
            boot.tls.clear();
            break;
        }
        page = Some(base);
        boot.tls.push(TlsGuard { site, written });
    }
    boot
}

fn ready_flag(value: Option<&str>) -> bool {
    value == Some("1")
}

fn frame_generation_off() -> bool {
    use larp_gpu::dlssfg;
    // status() is empty only when no generation was requested. The XeSS
    // environment override can select a swap chain before its first present.
    dlssfg::status().is_empty()
        && dlssfg::running().is_none()
        && dlssfg::generated_each() == 0
        && !dlssfg::xess_presents()
        && std::env::var_os("LARP_XESS_FG").is_none_or(|v| v.is_empty() || v == "0")
}

/// # Safety
/// `boot` must be from this boot's original mapping, still loaded, before
/// any title thread starts. An error must prevent the title from starting.
pub unsafe fn arm_at_boot(
    boot: BootImage,
    rr_at_start: bool,
    host_ready: impl FnOnce() -> Result<(), &'static str>,
) -> Result<(), String> {
    let asked = asked_at_boot();
    note_telemetry(asked.requested, asked.probe);
    if !asked.requested {
        refuse(asked.title, false, "rr_raw_unset", hand_to_host);
        return Ok(());
    }
    let backend = startup_backend(crate::settings::boot_upscaler());
    let mode = match boot_mode(asked.title, asked.requested, backend) {
        Ok(mode) => mode,
        Err(reason) => {
            refuse(asked.title, true, reason, hand_to_host);
            return Ok(());
        }
    };
    let sites = plan(mode);
    let base = boot.base;
    let ready = larp_gpu::rrraw::switched_on() || ready_flag(std::env::var("LARP_RR_RAW_READY").ok().as_deref());
    let outcome = if !boot.known {
        ArmOutcome::refused("unknown_build")
    } else if let Some(reason) =
        refusal(base, crate::settings::applied(), !hooked_mode(mode) || larp_gpu::dlss::reset_request_hooked())
    {
        ArmOutcome::refused(reason)
    } else {
        arm_sites(
            &sites,
            |s| read_site(boot.base, boot.size_of_image, s),
            &boot.tls,
            ready,
            || {
                if !rr_at_start {
                    return Err("rr_not_hooked");
                }
                // GEN-LARP: allowed. The raw chain counts the title's frames,
                // not the generated ones (`rrraw::state`), and F10 can turn
                // generation on after this point in any case.
                if !frame_generation_off() {
                    tracing::info!("Beer RR: armed with frame generation on");
                }
                if !larp_gpu::rrraw::preparing() || larp_gpu::rrraw::armed() {
                    return Err("host_not_preparing");
                }
                host_ready()
            },
            |s, old, new| {
                // SAFETY: the known, mapped image is quiescent by contract.
                // The Beer plan contains only same-size checked replacements.
                unsafe { larp_loader::patch(base + s.rva, old, new) }.map_err(|e| e.to_string())
            },
            |report| larp_gpu::rrraw::arm(report) && larp_gpu::rrraw::beer_boot(),
        )
    };
    log_arm(mode, &sites, &outcome);
    if !outcome.ok {
        hand_to_host(outcome.report(mode, &sites));
    }
    outcome.startup_error()
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn site(name: &'static str, rva: usize, expect: &'static [u8]) -> Site {
        Site { name, beer_site: 1, rva, expect, place: Place::Check }
    }

    #[test]
    fn plan_sizes() {
        assert_eq!(plan(TitleMode::Off).len(), 0);
        assert_eq!(plan(TitleMode::Beer).len(), 14);
        assert_eq!(plan(TitleMode::Hooks).len(), 20);
        assert_eq!(plan(TitleMode::Full).len(), 20);
    }

    #[test]
    fn title_and_probe_parsing() {
        assert_eq!(parse_title_mode(None), TitleMode::Off);
        assert_eq!(parse_title_mode(Some(" beer ")), TitleMode::Beer);
        assert_eq!(parse_title_mode(Some("FULL")), TitleMode::Full);
        assert_eq!(parse_title_mode(Some("bogus")), TitleMode::Off);
        assert_eq!(parse_probe_mode(Some("1")), ProbeMode::Dense);
        assert_eq!(parse_probe_mode(Some("sparse")), ProbeMode::Sparse);
        assert_eq!(parse_probe_mode(Some("bogus")), ProbeMode::Off);
    }

    #[test]
    fn dry_run_report_counts_all_beer_sites() {
        let sites = plan(TitleMode::Beer);
        let outcome = ArmOutcome {
            matched: vec![true; sites.len()],
            placed: vec![false; sites.len()],
            ok: false,
            partly_patched: false,
            reason: "dry_run".to_owned(),
            code: "dry_run",
        };
        let report = outcome.report(TitleMode::Beer, &sites);
        // A dry run matched every site, but the host is told of no complete
        // arm: its report carries zero sites.
        assert_eq!(report.sites, 0);
        assert_eq!(outcome.sites_mask(&sites), larp_gpu::rrraw::ArmReport::ALL_SITES);
        let line = arm_line(TitleMode::Beer, &sites, &outcome);
        assert_eq!(
            line,
            "LARP_RR_RAW_TITLE mode=beer ok=0 sites=1111111 hooks=00 stubs=00 held=none reason=dry_run"
        );
    }

    const NAMES: [&str; 7] = ["a", "b", "c", "d", "e", "f", "g"];
    const STOCK: [u8; 7] = [0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16];

    /// Seven sites, one per Beer bit, eight bytes apart, in an image that
    /// holds the stock byte of each.
    fn seven(place: impl Fn(usize) -> Place) -> (Vec<Site>, RefCell<Vec<u8>>) {
        let sites = (0..7)
            .map(|i| Site { name: NAMES[i], beer_site: i as u8 + 1, rva: i * 8, expect: &STOCK[i..=i], place: place(i) })
            .collect();
        let mut image = vec![0u8; 7 * 8];
        for (i, byte) in STOCK.iter().enumerate() {
            image[i * 8] = *byte;
        }
        (sites, RefCell::new(image))
    }

    fn read(image: &RefCell<Vec<u8>>) -> impl Fn(&Site) -> Option<Vec<u8>> + '_ {
        |s: &Site| Some(image.borrow()[s.rva..s.rva + s.expect.len()].to_vec())
    }

    #[test]
    fn arm_sites_places_when_all_match() {
        let (sites, image) = seven(|i| if i == 0 { Place::Write(&[0x90]) } else { Place::Check });
        let placed = RefCell::new(Vec::new());
        let outcome = arm_sites(
            &sites,
            read(&image),
            &[],
            true,
            || Ok(()),
            |s, old, new| {
                placed.borrow_mut().push(s.name);
                let mut image = image.borrow_mut();
                assert_eq!(&image[s.rva..s.rva + old.len()], old);
                image[s.rva..s.rva + new.len()].copy_from_slice(new);
                Ok(())
            },
            |_| true,
        );
        assert!(outcome.ok, "{outcome:?}");
        assert_eq!(placed.borrow().as_slice(), ["a"]);
        assert_eq!(image.borrow()[0], 0x90);
    }

    #[test]
    fn arm_sites_refuses_before_placing_on_mismatch() {
        let (sites, image) = seven(|_| Place::Write(&[0x90]));
        image.borrow_mut()[8] = 0xdd;
        let placed = RefCell::new(Vec::new());
        let outcome = arm_sites(
            &sites,
            read(&image),
            &[],
            true,
            || Ok(()),
            |s, _, _| {
                placed.borrow_mut().push(s.name);
                Ok(())
            },
            |_| true,
        );
        assert!(!outcome.ok);
        assert_eq!(outcome.code, "bytes_differ");
        assert_eq!(outcome.reason, "b_bytes_differ");
        assert!(placed.borrow().is_empty());
    }

    #[test]
    fn arm_sites_undoes_on_place_failure() {
        let (sites, image) = seven(|_| Place::Write(&[0x90]));
        let undone = RefCell::new(Vec::new());
        let outcome = arm_sites(
            &sites,
            read(&image),
            &[],
            true,
            || Ok(()),
            |s, old, new| {
                if s.name == "b" {
                    return Err("nope".to_owned());
                }
                let mut image = image.borrow_mut();
                let placing = old == s.expect;
                assert_eq!(&image[s.rva..s.rva + old.len()], old);
                image[s.rva..s.rva + new.len()].copy_from_slice(new);
                if !placing {
                    undone.borrow_mut().push(s.name);
                }
                Ok(())
            },
            |_| true,
        );
        assert!(!outcome.ok);
        assert!(!outcome.partly_patched, "{outcome:?}");
        assert_eq!(undone.borrow().as_slice(), ["a"]);
        assert_eq!(image.borrow()[0], STOCK[0]);
    }

    #[test]
    fn backend_reasons() {
        assert_eq!(backend_for(None, || true), Err("boot_upscaler_not_rr"));
        assert_eq!(backend_for(Some(larp_gpu::dlss::FSR), || true), Err("boot_upscaler_not_rr"));
        assert_eq!(backend_for(Some(larp_gpu::dlss::DLSS), || false), Err("rr_not_there"));
        assert_eq!(backend_for(Some(larp_gpu::dlss::DLSS), || true), Ok(()));
    }

    #[test]
    fn refusal_order() {
        assert_eq!(refusal(0, false, false), Some("no_image_base"));
        assert_eq!(refusal(1, false, false), Some("settings_hook_missing"));
        assert_eq!(refusal(1, true, false), Some("reset_hook_missing"));
        assert_eq!(refusal(1, true, true), None);
    }
}
