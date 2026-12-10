//! The caller NVIDIA's DLSS neural rendering model (`nvngx_dlssnr.dll`, NGX
//! feature 18, "DLSS 5") accepts.
//!
//! The model looks up the module its call came from and refuses any whose
//! path does not contain `nvngx.dll` (the driver's core is `_nvngx.dll`),
//! before it reads an argument. This library is shipped as
//! `nvngx.dll_gen-larp-dlssnr.dll` and only passes the four calls through,
//! so that they come from it. The approach is OptiScaler-DLSSNR's
//! forwarder (Dagherbou, GPL-3.0).
//!
//! No call here may be a tail call: a `jmp` would leave this module's frame
//! and the model would see the engine as its caller. Every result goes
//! through `black_box` after the call returns.

#![allow(clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::hint::black_box;
use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type InitExt = unsafe extern "C" fn(u64, *const u16, *mut c_void, i32, *const c_void) -> i32;
type Create = unsafe extern "C" fn(*mut c_void, i32, *const c_void, *mut *mut c_void) -> i32;
type Evaluate = unsafe extern "C" fn(*mut c_void, *const c_void, *const c_void, *mut c_void) -> i32;
type Release = unsafe extern "C" fn(*mut c_void) -> i32;

struct Model {
    init: InitExt,
    create: Create,
    evaluate: Evaluate,
    release: Release,
}

static MODEL: OnceLock<Option<Model>> = OnceLock::new();

/// NGX's feature number for neural rendering.
const FEATURE_NEURAL_RENDERING: i32 = 18;

/// Loads the model from `path` (UTF-16, terminated): 1 loaded, 0 not (no
/// file, or not the model's exports). Only the first call loads.
#[unsafe(no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn gl_nr_load(path: *const u16) -> i32 {
    let model = MODEL.get_or_init(|| {
        // SAFETY: the caller's terminated path.
        let module = unsafe { LoadLibraryW(path) };
        if module.is_null() {
            return None;
        }
        // SAFETY: a loaded module and terminated names; each export has
        // the signature `nvsdk_ngx.h` gives it.
        unsafe {
            let init = GetProcAddress(module, c"NVSDK_NGX_D3D12_Init_Ext".as_ptr().cast())?;
            let create = GetProcAddress(module, c"NVSDK_NGX_D3D12_CreateFeature".as_ptr().cast())?;
            let evaluate = GetProcAddress(module, c"NVSDK_NGX_D3D12_EvaluateFeature".as_ptr().cast())?;
            let release = GetProcAddress(module, c"NVSDK_NGX_D3D12_ReleaseFeature".as_ptr().cast())?;
            Some(Model {
                init: std::mem::transmute::<unsafe extern "system" fn() -> isize, InitExt>(init),
                create: std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(create),
                evaluate: std::mem::transmute::<unsafe extern "system" fn() -> isize, Evaluate>(evaluate),
                release: std::mem::transmute::<unsafe extern "system" fn() -> isize, Release>(release),
            })
        }
    });
    i32::from(model.is_some())
}

fn model() -> Option<&'static Model> {
    MODEL.get().and_then(Option::as_ref)
}

/// The model's `NVSDK_NGX_D3D12_Init_Ext`: its NGX result (1 success), or
/// 0 with no model loaded.
#[unsafe(no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn gl_nr_init(app: u64, data: *const u16, device: *mut c_void, sdk: i32, params: *const c_void) -> i32 {
    let Some(m) = model() else { return 0 };
    // SAFETY: forwarded from the caller.
    let result = unsafe { (m.init)(app, data, device, sdk, params) };
    black_box(result)
}

/// Creates the neural rendering feature on `list` from `params`.
#[unsafe(no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn gl_nr_create(list: *mut c_void, params: *const c_void, handle: *mut *mut c_void) -> i32 {
    let Some(m) = model() else { return 0 };
    // SAFETY: forwarded from the caller.
    let result = unsafe { (m.create)(list, FEATURE_NEURAL_RENDERING, params, handle) };
    black_box(result)
}

/// Records the feature's evaluation on `list`.
#[unsafe(no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn gl_nr_evaluate(list: *mut c_void, handle: *const c_void, params: *const c_void) -> i32 {
    let Some(m) = model() else { return 0 };
    // SAFETY: forwarded from the caller.
    let result = unsafe { (m.evaluate)(list, handle, params, std::ptr::null_mut()) };
    black_box(result)
}

/// Releases a feature `gl_nr_create` made.
#[unsafe(no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn gl_nr_release(handle: *mut c_void) -> i32 {
    let Some(m) = model() else { return 0 };
    // SAFETY: forwarded from the caller.
    let result = unsafe { (m.release)(handle) };
    black_box(result)
}
