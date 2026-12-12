//! The F10 menu's Menu tab: weather, wind, time and game speed, set with the
//! title's own script functions (natives), called from inside the title.
//!
//! How, after ViceHook (Ethan Aldrich, MIT) and Kerosene (ACDevkit and the
//! Kerosene contributors, MIT), whose sources showed the way:
//!
//! - Every native handler opens with `cmp dword [rcx+10h], 0` (its argument
//!   count) and a `js` to a cold block that writes the handler's own 64-bit
//!   id with `mov r64, imm64`. Reading the ids back from the image binds the
//!   natives by id, with no table of addresses.
//! - Nearly every game script calls `PLAYER_PED_ID` every frame, on the
//!   title's script threads. An entry hook there (`callhook::hook_entry`)
//!   runs our calls once per game frame (`GET_FRAME_COUNT` changes), on the
//!   title's script update path, never two at once.
//! - `SET_WEATHER_TYPE (hash, now, persist, overTime, seconds, flags, p6)`:
//!   now and persistent forces a weather and stops the cycle while it is
//!   persistent; flags bit 1 switches the clouds at once (Kerosene's notes,
//!   read from the handler). Giving it back is Kerosene's way too.
//!
//! The menu (`settings::menu`) only asks ([`ask`]) and reads what is in
//! force ([`state`]); nothing here runs on the menu's thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use larp_loader::callhook::{self, Regs};

/// What the title's handlers are given (`rcx`).
#[repr(C)]
struct NativeContext {
    args: *mut u64,
    ret: *mut u64,
    argc: i32,
    retc: i32,
}

type Handler = unsafe extern "C" fn(*mut NativeContext);

// Natives by id (NativeDB of 1.0.2.1, ScriptHook VI, CC BY 4.0).
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const GET_FRAME_COUNT: u64 = 0x030E_FF3E_8820_56A7;
const GET_GAME_TIMER: u64 = 0x582C_0998_B098_1713;
const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
const SET_WEATHER_TYPE: u64 = 0x01F6_A4A5_A6E8_B0E5;
const SET_WEATHER_TYPE_FROZEN: u64 = 0x247E_EB50_28B5_3208;
const GET_FORCED_WEATHER: u64 = 0x0A2C_87B3_22A9_F541;
const CLEAR_OVERRIDE_WEATHER: u64 = 0x9001_C33C_7F5C_670E;
const CLEAR_WEATHER_TYPE_PERSIST: u64 = 0xECE1_B516_27A2_01A3;
const SET_RANDOM_WEATHER_TYPE: u64 = 0x1354_C38D_91A5_8041;
const GET_NEXT_WEATHER_TYPE_HASH_NAME: u64 = 0x09D5_557C_AEFD_E2C9;
const SET_WIND_SPEED: u64 = 0x23FB_5660_2FF3_D27D;
const SET_CLOCK_TIME: u64 = 0x04D2_1127_C5AD_3A60;
const PAUSE_CLOCK: u64 = 0x6D40_C881_B2E5_A6F3;
const GET_CLOCK_HOURS: u64 = 0x3D4E_6E66_37D3_0DF7;
const GET_CLOCK_MINUTES: u64 = 0x47DC_2440_B1E9_DDCE;
const SET_TIME_SCALE: u64 = 0xAF7A_B7A9_697D_509F;

const WANTED: &[u64] = &[
    PLAYER_PED_ID,
    GET_FRAME_COUNT,
    GET_GAME_TIMER,
    GET_ENTITY_COORDS,
    SET_WEATHER_TYPE,
    SET_WEATHER_TYPE_FROZEN,
    GET_FORCED_WEATHER,
    CLEAR_OVERRIDE_WEATHER,
    CLEAR_WEATHER_TYPE_PERSIST,
    SET_RANDOM_WEATHER_TYPE,
    GET_NEXT_WEATHER_TYPE_HASH_NAME,
    SET_WIND_SPEED,
    SET_CLOCK_TIME,
    PAUSE_CLOCK,
    GET_CLOCK_HOURS,
    GET_CLOCK_MINUTES,
    SET_TIME_SCALE,
];

/// The natives the tick can ride on, in order, with their first
/// instructions in 1.0.2.1 (whole, position independent). Nearly every game
/// script calls each of them every frame. ViceHook (Kerosene) hooks
/// `PLAYER_PED_ID` itself, from a thread of its own while the title starts:
/// with it loaded the tick rides on `GET_GAME_TIMER`, so the two never write
/// the same bytes; a native already hooked is passed over.
const RIDES: &[(u64, &str, &[u8])] = &[
    // push rsi; push rdi; push rbx; sub rsp, 30h
    (PLAYER_PED_ID, "PLAYER_PED_ID", &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30]),
    // push rsi; sub rsp, 20h
    (GET_GAME_TIMER, "GET_GAME_TIMER", &[0x56, 0x48, 0x83, 0xEC, 0x20]),
    // push rsi; push rdi; push rbx; sub rsp, 40h
    (GET_ENTITY_COORDS, "GET_ENTITY_COORDS", &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40]),
];

fn vicehook_loaded() -> bool {
    let name: Vec<u16> = "ViceHook.dll\0".encode_utf16().collect();
    // SAFETY: a NUL-terminated name.
    !unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(name.as_ptr()) }.is_null()
}

/// The weathers of the main list (the game's `weather.xml`, as Kerosene
/// lists them): the name the game hashes, and what the menu calls it.
pub const WEATHERS: &[(&str, &str)] = &[
    ("am_highpressure", "High Pressure"),
    ("am_highpressure_cool", "High Pressure, Cool"),
    ("am_clear", "Clear"),
    ("am_clear_cool", "Clear, Cool"),
    ("am_sunny", "Sunny"),
    ("am_scattered_clouds", "Scattered Clouds"),
    ("am_clouds", "Cloudy"),
    ("am_mixed", "Mixed Clouds"),
    ("am_mixed_heavy", "Heavy Clouds"),
    ("am_overcast_light", "Light Overcast"),
    ("am_overcast_bright", "Bright Overcast"),
    ("am_overcast", "Overcast"),
    ("am_haze", "Haze"),
    ("am_haze_cool", "Haze, Cool"),
    ("am_veryhaze", "Heavy Haze"),
    ("am_misty", "Misty"),
    ("am_patchymist", "Patchy Mist"),
    ("am_fog", "Fog"),
    ("am_veryfoggy", "Thick Fog"),
    ("am_seafog", "Sea Fog"),
    ("am_drizzle", "Drizzle"),
    ("am_shower", "Showers"),
    ("am_heavyshowera", "Heavy Showers"),
    ("am_heavyshowerb", "Heavy Showers 2"),
    ("am_rain", "Rain"),
    ("am_heavyrain", "Heavy Rain"),
    ("am_convection", "Storm Clouds Building"),
    ("am_thunder", "Thunder"),
    ("am_thunder_lightning", "Thunder and Lightning"),
    ("am_thunder_storm", "Thunderstorm"),
    ("am_tropical_storm", "Tropical Storm"),
    ("am_hurricane", "Hurricane"),
    ("sandstorm", "Sandstorm"),
    ("highpressure", "High Pressure (Classic)"),
    ("sunny", "Sunny (Classic)"),
    ("misty", "Misty (Classic)"),
    ("fog", "Fog (Classic)"),
    ("clouds", "Cloudy (Classic)"),
    ("overcastdark", "Dark Overcast (Classic)"),
    ("drizzle", "Drizzle (Classic)"),
    ("rain", "Rain (Classic)"),
    ("thunder", "Thunder (Classic)"),
    ("thunderstorm", "Thunderstorm (Classic)"),
    ("hurricane", "Hurricane (Classic)"),
    ("shower", "Showers (Classic)"),
];

/// Wind: what the menu calls it, and the speed asked (negative: the weather's).
pub const WINDS: &[(&str, f32)] =
    &[("Weather decides", -1.0), ("Calm", 0.0), ("Breeze", 3.0), ("Windy", 6.0), ("Strong", 9.0), ("Gale", 12.0)];

/// Game speed: what the menu calls it, and the time scale.
pub const SPEEDS: &[(&str, f32)] = &[("Normal", 1.0), ("0.75x", 0.75), ("0.5x", 0.5), ("0.25x", 0.25), ("0.1x", 0.1)];

/// What the menu asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// A weather of [`WEATHERS`], forced now and kept until given back.
    Weather(usize),
    /// Whether the game's weather update is stopped as well (no cycle and no
    /// script changes) while a weather is forced.
    Keep(bool),
    /// The weather back to the game's own.
    GameWeather,
    /// A wind of [`WINDS`].
    Wind(usize),
    /// The clock set to this hour and minute.
    Clock(i32, i32),
    /// The clock stopped, or running.
    Freeze(bool),
    /// A game speed of [`SPEEDS`].
    Speed(usize),
}

static HANDLERS: OnceLock<HashMap<u64, usize>> = OnceLock::new();
static QUEUE: Mutex<Vec<Ask>> = Mutex::new(Vec::new());
static BUSY: AtomicBool = AtomicBool::new(false);
static LAST_FRAME: AtomicI64 = AtomicI64::new(i64::MIN);
/// Whether the hook has run at least once (the title's scripts are running).
static TICKING: AtomicBool = AtomicBool::new(false);
static HOURS: AtomicI32 = AtomicI32::new(-1);
static MINUTES: AtomicI32 = AtomicI32::new(-1);
static NEXT_WEATHER: AtomicU32 = AtomicU32::new(0);

/// What is in force, kept by the tick (the script thread) alone.
struct Force {
    weather: Option<usize>,
    /// The game's own weather when the menu first took over, to give back.
    game_weather: u32,
    keep: bool,
    speed: f32,
}

static FORCE: Mutex<Force> = Mutex::new(Force { weather: None, game_weather: 0, keep: false, speed: 1.0 });

/// What the menu shows: whether the tab works, the game's clock and weather.
#[derive(Clone, Copy, Debug)]
pub struct State {
    /// The natives are bound and the hook is placed.
    pub available: bool,
    /// The title's scripts run (asks are carried out now, not later).
    pub ticking: bool,
    /// The game's clock, once known.
    pub clock: Option<(i32, i32)>,
    /// The weather the game is going to (or in), as its hash.
    pub weather: u32,
}

pub fn state() -> State {
    let (h, m) = (HOURS.load(Ordering::Relaxed), MINUTES.load(Ordering::Relaxed));
    State {
        available: HOOKED.load(Ordering::Relaxed),
        ticking: TICKING.load(Ordering::Relaxed),
        clock: (h >= 0 && m >= 0).then_some((h, m)),
        weather: NEXT_WEATHER.load(Ordering::Relaxed),
    }
}

/// Asks for `what`, carried out at the next game frame.
pub fn ask(what: Ask) {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push(what);
}

/// The name of a weather hash, if it is one of [`WEATHERS`].
pub fn weather_name(hash: u32) -> Option<&'static str> {
    WEATHERS.iter().find(|w| joaat(w.0) == hash).map(|w| w.1)
}

/// The game's name hash (Jenkins one-at-a-time, lower case).
pub fn joaat(s: &str) -> u32 {
    let mut h: u32 = 0;
    for b in s.bytes() {
        h = h.wrapping_add(u32::from(b.to_ascii_lowercase()));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// The PE image's `.text` range and exception directory.
///
/// # Safety
/// `base` is a mapped PE32+ image.
unsafe fn layout(base: usize) -> Option<((usize, usize), (usize, usize))> {
    let rd32 = |at: usize| unsafe { (at as *const u32).read_unaligned() } as usize;
    let rd16 = |at: usize| unsafe { (at as *const u16).read_unaligned() } as usize;
    if unsafe { (base as *const u16).read_unaligned() } != 0x5A4D {
        return None;
    }
    let nt = base + rd32(base + 0x3C);
    if rd32(nt) != 0x4550 {
        return None;
    }
    let sections = rd16(nt + 6);
    let optional = nt + 24;
    let optional_size = rd16(nt + 20);
    // PE32+: the data directories start 112 bytes into the optional header;
    // entry 3 is the exception table.
    let exceptions = (rd32(optional + 112 + 3 * 8), rd32(optional + 112 + 3 * 8 + 4));
    let first = optional + optional_size;
    let text = (0..sections).map(|i| first + i * 40).find_map(|s| {
        let name = unsafe { std::slice::from_raw_parts(s as *const u8, 8) };
        (name.starts_with(b".text\0")).then(|| {
            let va = rd32(s + 12);
            (va, va + rd32(s + 8))
        })
    })?;
    Some((text, exceptions))
}

/// Reads every native handler's id from the image (see the module) and keeps
/// those of [`WANTED`]; an id found twice is never bound.
///
/// # Safety
/// `base` is the title's mapped image.
unsafe fn scan(base: usize) -> HashMap<u64, usize> {
    let mut found: HashMap<u64, (usize, u32)> = HashMap::new();
    let Some(((t0, t1), (pdata, size))) = (unsafe { layout(base) }) else { return HashMap::new() };
    let byte = |at: usize| unsafe { *(at as *const u8) };
    for i in 0..size / 12 {
        let entry = base + pdata + i * 12;
        let (begin, end) =
            unsafe { ((entry as *const u32).read_unaligned() as usize, ((entry + 4) as *const u32).read_unaligned() as usize) };
        if begin < t0 || end > t1 || end - begin < 0x10 {
            continue;
        }
        let f = base + begin;
        let len = (end - begin).min(0x50);
        let Some(o) = (0..len.saturating_sub(3))
            .find(|&o| byte(f + o) == 0x83 && byte(f + o + 1) == 0x79 && byte(f + o + 2) == 0x10 && byte(f + o + 3) == 0)
        else {
            continue;
        };
        let mut target = None;
        let mut k = o + 4;
        while k < o + 16 && k + 6 <= end - begin {
            if byte(f + k) == 0x78 {
                target = Some((f + k + 2).wrapping_add_signed(byte(f + k + 1) as i8 as isize));
                break;
            }
            if byte(f + k) == 0x0F && byte(f + k + 1) == 0x88 {
                let rel = unsafe { ((f + k + 2) as *const i32).read_unaligned() };
                target = Some((f + k + 6).wrapping_add_signed(rel as isize));
                break;
            }
            k += 1;
        }
        let Some(cold) = target.filter(|&c| c >= base + t0 && c + 24 <= base + t1) else { continue };
        for k in 0..14 {
            if matches!(byte(cold + k), 0x48 | 0x49) && (0xB8..=0xBF).contains(&byte(cold + k + 1)) {
                let id = unsafe { ((cold + k + 2) as *const u64).read_unaligned() };
                if WANTED.contains(&id) {
                    let e = found.entry(id).or_insert((f, 0));
                    e.1 += 1;
                }
                break;
            }
        }
    }
    found.into_iter().filter(|(_, (_, n))| *n == 1).map(|(id, (f, _))| (id, f)).collect()
}

/// Binds the natives and hooks `PLAYER_PED_ID`. Call before the title runs.
///
/// # Safety
/// `base` is the title's mapped image, which no thread runs yet.
pub unsafe fn install(base: usize) {
    let handlers = unsafe { scan(base) };
    let missing: Vec<String> = WANTED.iter().filter(|id| !handlers.contains_key(id)).map(|id| format!("{id:#018x}")).collect();
    if handlers.get(&GET_FRAME_COUNT).is_none() {
        tracing::warn!(?missing, "menu: GET_FRAME_COUNT not found: the Menu tab (weather, time) does nothing");
        return;
    }
    let ride_ons: Vec<(usize, &str, &[u8])> = RIDES
        .iter()
        .filter(|r| !(r.0 == PLAYER_PED_ID && vicehook_loaded()))
        .filter_map(|&(id, name, prologue)| handlers.get(&id).map(|&at| (at, name, prologue)))
        .collect();
    let _ = HANDLERS.set(handlers);
    let mut refused = Vec::new();
    for (entry, name, prologue) in ride_ons {
        // SAFETY: the title's idle image; the prologue is checked before it is written.
        match unsafe { callhook::hook_entry(entry, prologue, on_tick) } {
            Ok(()) => {
                HOOKED.store(true, Ordering::Relaxed);
                tracing::info!(
                    on = name,
                    at = format_args!("title+{:#x}", entry - base),
                    ?missing,
                    ?refused,
                    "menu: natives bound, weather and time ready (F10, Menu tab)"
                );
                return;
            }
            Err(e) => refused.push(format!("{name}: {e}")),
        }
    }
    tracing::warn!(?refused, ?missing, "menu: no native to run on: the Menu tab (weather, time) does nothing");
}

static HOOKED: AtomicBool = AtomicBool::new(false);

/// Whether the Menu tab can work this run.
pub fn available() -> bool {
    HOOKED.load(Ordering::Relaxed)
}

/// Calls native `id` with `args` (one 64-bit cell each) and gives its first
/// return cell, or 0 when it is not bound.
///
/// # Safety
/// On a title script thread, inside the tick; `args` as the native takes them.
unsafe fn call(id: u64, args: &[u64]) -> u64 {
    let Some(&handler) = HANDLERS.get().and_then(|h| h.get(&id)) else { return 0 };
    let mut cells = [0u64; 8];
    let n = args.len().min(cells.len());
    cells[..n].copy_from_slice(&args[..n]);
    let mut ret = [0u64; 4];
    let mut ctx = NativeContext { args: cells.as_mut_ptr(), ret: ret.as_mut_ptr(), argc: n as i32, retc: 4 };
    // SAFETY: a native handler of this image, given its context.
    unsafe { std::mem::transmute::<usize, Handler>(handler)(&mut ctx) };
    ret[0]
}

fn float(v: f32) -> u64 {
    u64::from(v.to_bits())
}

/// The hook: the native the tick rides on is being called (`rcx` its context).
unsafe extern "C" fn on_tick(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers; rcx is the handler's context.
    let ctx = unsafe { (*regs).rcx } as *const NativeContext;
    // A negative count is the title asking the handler for its id.
    if ctx.is_null() || unsafe { (*ctx).argc } < 0 {
        return;
    }
    if BUSY.swap(true, Ordering::Acquire) {
        return;
    }
    // SAFETY: on a title script thread, inside the native call.
    let frame = i64::from(unsafe { call(GET_FRAME_COUNT, &[]) } as i32);
    if LAST_FRAME.swap(frame, Ordering::Relaxed) != frame {
        // SAFETY: same.
        unsafe { tick() };
    }
    BUSY.store(false, Ordering::Release);
}

/// Once per game frame, on a title script thread.
///
/// # Safety
/// From [`on_tick`] alone.
unsafe fn tick() {
    TICKING.store(true, Ordering::Relaxed);
    let asks: Vec<Ask> = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
    let mut force = FORCE.lock().unwrap_or_else(|e| e.into_inner());
    for a in asks {
        // SAFETY: inside the tick.
        unsafe { carry_out(&mut force, a) };
    }
    // A slowed game is held every frame (the game sets it back otherwise).
    if force.speed != 1.0 {
        // SAFETY: inside the tick.
        unsafe { call(SET_TIME_SCALE, &[float(force.speed)]) };
    }
    // SAFETY: inside the tick.
    unsafe {
        HOURS.store(call(GET_CLOCK_HOURS, &[]) as i32, Ordering::Relaxed);
        MINUTES.store(call(GET_CLOCK_MINUTES, &[]) as i32, Ordering::Relaxed);
        NEXT_WEATHER.store(call(GET_NEXT_WEATHER_TYPE_HASH_NAME, &[]) as u32, Ordering::Relaxed);
    }
}

/// Whether the game still keeps a forced weather.
unsafe fn forced() -> bool {
    let (mut persist, mut other) = (0u32, 0u32);
    // SAFETY: inside the tick; the native writes the two values.
    unsafe { call(GET_FORCED_WEATHER, &[&raw mut persist as u64, &raw mut other as u64]) };
    persist != 0
}

unsafe fn carry_out(force: &mut Force, a: Ask) {
    // SAFETY (all calls): inside the tick, arguments as each native takes them.
    unsafe {
        match a {
            Ask::Weather(i) => {
                let Some(&(name, label)) = WEATHERS.get(i) else { return };
                if force.weather.is_none() {
                    force.game_weather = call(GET_NEXT_WEATHER_TYPE_HASH_NAME, &[]) as u32;
                }
                force.weather = Some(i);
                let hash = joaat(name);
                // Now, persistent, at once; clouds too.
                call(SET_WEATHER_TYPE, &[u64::from(hash), 1, 1, 0, float(0.0), 2, 0]);
                if force.keep {
                    call(SET_WEATHER_TYPE_FROZEN, &[1]);
                }
                let now = call(GET_NEXT_WEATHER_TYPE_HASH_NAME, &[]) as u32;
                tracing::info!(weather = label, hash = format_args!("{hash:#010x}"), now = format_args!("{now:#010x}"), "menu: weather");
            }
            Ask::Keep(on) => {
                force.keep = on;
                if force.weather.is_some() || !on {
                    call(SET_WEATHER_TYPE_FROZEN, &[u64::from(on)]);
                }
            }
            Ask::GameWeather => {
                call(SET_WEATHER_TYPE_FROZEN, &[0]);
                call(CLEAR_OVERRIDE_WEATHER, &[]);
                call(CLEAR_WEATHER_TYPE_PERSIST, &[]);
                // A forced weather that is not in the cycle stays persistent
                // after the clear: one of the cycle's, set the cycle's way
                // (now, not persistent), ends it (Kerosene).
                for h in [force.game_weather, call(GET_NEXT_WEATHER_TYPE_HASH_NAME, &[]) as u32] {
                    if !forced() {
                        break;
                    }
                    if h != 0 {
                        call(SET_WEATHER_TYPE, &[u64::from(h), 1, 0, 0, float(0.0), 0, 0]);
                    }
                }
                if forced() {
                    call(SET_RANDOM_WEATHER_TYPE, &[0, 0]);
                    let h = call(GET_NEXT_WEATHER_TYPE_HASH_NAME, &[]) as u32;
                    if h != 0 {
                        call(SET_WEATHER_TYPE, &[u64::from(h), 1, 0, 0, float(0.0), 0, 0]);
                    }
                }
                force.weather = None;
                force.game_weather = 0;
                tracing::info!("menu: weather back to the game's");
            }
            Ask::Wind(i) => {
                if let Some(&(_, speed)) = WINDS.get(i) {
                    call(SET_WIND_SPEED, &[float(speed)]);
                }
            }
            Ask::Clock(h, m) => {
                call(SET_CLOCK_TIME, &[h.clamp(0, 23) as u64, m.clamp(0, 59) as u64, 0, 0]);
                tracing::info!(hour = h, minute = m, "menu: clock");
            }
            Ask::Freeze(on) => {
                call(PAUSE_CLOCK, &[u64::from(on), 0]);
            }
            Ask::Speed(i) => {
                if let Some(&(_, scale)) = SPEEDS.get(i) {
                    force.speed = scale;
                    call(SET_TIME_SCALE, &[float(scale)]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joaat_matches_the_games_hashes() {
        // Known weather hashes (GTA V names the game still has).
        assert_eq!(joaat("CLEAR"), 0x36A8_3D84);
        assert_eq!(joaat("clear"), 0x36A8_3D84);
        assert_eq!(joaat("EXTRASUNNY"), 0x97AA_0A79);
        assert_eq!(joaat("THUNDER"), 0xB677_829F);
    }

    #[test]
    fn every_list_entry_is_named_once() {
        let mut names: Vec<_> = WEATHERS.iter().map(|w| w.0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), WEATHERS.len());
        assert_eq!(weather_name(joaat("am_clear")), Some("Clear"));
    }
}
