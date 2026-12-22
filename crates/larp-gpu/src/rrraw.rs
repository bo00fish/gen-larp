//! Raw reflection dispatch, trace capture and guide recording.
//!
//! Adapted from larp-more-better v0.8.1 (GPL-3.0-or-later; Beer by Foxhound).

pub(crate) mod distance;
pub(crate) mod energy;
pub(crate) mod guides;
pub(crate) mod hit;
pub(crate) mod indirect;
pub(crate) mod layers;
pub mod state;

pub use state::{
    switched_on,
    ArmReport, TitleMode, arm, arm_status_line, armed, beer_boot, frame_token, issue_token, preparing, requested, wanted,
};

use crate::descriptor::View;
use crate::host::HostList;
use crate::object::This;
use crate::resource::HostTexture;
use guides::surfaces;
use state::{BootFrame, Fault, HostPass, PerToken, Producer, Role, Sight, Taint, Token};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

pub(crate) type Lookup<'a> = &'a dyn Fn(usize, u64) -> Option<View>;

type Slot = (usize, u64);

const FRAME: Slot = (0, 1032);
const FRAME_BYTES: usize = 0x194;
const FRAME_VALUE: usize = 0x180;
const SCALES: Slot = (0, 176);
const EXPOSURE: Slot = (0, 688);
const DEPTH: Slot = (0, 752);
const RAYS: Slot = (1, 136);
const SAMPLES: Slot = (1, 48);
const MATERIAL: Slot = (1, 96);
const OUTPUTS: [Slot; 2] = [(1, 120), (1, 136)];
const LAYER_SAMPLES: Slot = (1, 72);
const LAYER_OWNERS: Slot = (1, 40);
// The layer shaders select separate linear and packed store paths (320 and
// 352 bits into table 1). A route may leave its unused UAV unset.
const LAYER_OUTPUTS: [Slot; 2] = [(1, 80), (1, 88)];
const OUTPUT_REFUSALS: [&str; 4] = [
    "the first opaque output is not bound", "the second opaque output is not bound",
    "the first layer output is not bound", "the second layer output is not bound",
];
const COMPUTE_TRACE: [Slot; 3] = [(1, 16), (1, 32), (1, 88)];
const DRAWN_TRACE: [Slot; 3] = [(1, 8), (1, 32), (1, 96)];
const TRACE_VERTEX: u64 = 0x66d4_8483_2187_660b;
const TRACE_PIXEL: [u64; 2] = [0xb0b1_3939_3368_8a5a, 0x791a_92af_b55b_daf6];
const TRACES_KEPT: usize = 8;
const READBACKS_KEPT: usize = 8;

pub(crate) const SIBLING_ABSENT: &str = "sibling_absent";
const FRAME_UNREADABLE: &str = "the frame constants are unreadable";

struct Traced {
    frame: u64,
    distance: Arc<HostTexture>,
    owners: Arc<HostTexture>,
}

struct BootView {
    generation: u64,
    depth: ID3D12Resource,
    render: [u32; 2],
    grid: [u32; 2],
    distance: ID3D12Resource,
    owners: ID3D12Resource,
    stamp: ID3D12Resource,
    clock: ID3D12Resource,
    captures: Vec<BootCapture>,
    /// The last frame it was asked for in.
    used: u64,
}

/// The views remembered at once, the frames one is kept unused, and the frames after
/// which the card is surely done with it.
const VIEWS: usize = 4;
const VIEW_KEPT: u64 = 240;
const VIEW_DONE: u64 = 16;

/// Which of the views last `used` then to forget for a new one in `frame`: `Ok(None)` with
/// room, the oldest the card is done with, or an error. The title makes a new depth buffer
/// at each change of size or quality, and five of them ended Beer RR for the run.
fn view_to_forget(used: impl ExactSizeIterator<Item = u64>, frame: u64) -> Result<Option<usize>, &'static str> {
    if used.len() < VIEWS {
        return Ok(None);
    }
    used.enumerate()
        .min_by_key(|v| v.1)
        .filter(|v| v.1.saturating_add(VIEW_DONE) < frame)
        .map(|v| Some(v.0))
        .ok_or("too many raw reflection depth routes")
}

struct BootCapture {
    frame: BootFrame,
    pair: [Arc<HostTexture>; 2],
    camera: Option<hit::Camera>,
}

impl BootView {
    fn reserve(&mut self, frame: BootFrame, pair: [Arc<HostTexture>; 2]) -> bool {
        if let Some(capture) = self.captures.iter().find(|capture| capture.frame == frame) {
            return Arc::ptr_eq(&capture.pair[0], &pair[0]) && Arc::ptr_eq(&capture.pair[1], &pair[1]);
        }
        self.captures.retain(|capture| capture.frame.sequence.saturating_add(8) >= frame.sequence);
        self.captures.push(BootCapture { frame, pair, camera: None });
        true
    }
}

struct Seen {
    rays: PerToken<Result<Arc<HostTexture>, &'static str>>,
    boot_prepass_rays: Option<(BootFrame, Arc<HostTexture>, [u32; 2])>,
    boot_rays: Option<(u64, [u32; 2], ID3D12Resource)>,
    boot_views: Vec<BootView>,
    traces: Vec<Traced>,
    readbacks: Vec<energy::WordReadback>,
}

impl Seen {
    fn take_boot_prepass_rays(&mut self, frame: BootFrame) -> Option<(BootFrame, Arc<HostTexture>, [u32; 2])> {
        if self.boot_prepass_rays.as_ref().is_some_and(|(pending, _, _)| *pending == frame) {
            self.boot_prepass_rays.take()
        } else {
            None
        }
    }
}

static SEEN: Mutex<Seen> = Mutex::new(Seen {
    rays: PerToken::new(),
    boot_prepass_rays: None,
    boot_rays: None,
    boot_views: Vec::new(),
    traces: Vec::new(),
    readbacks: Vec::new(),
});
static PREPARED: AtomicBool = AtomicBool::new(false);
static EVAL_RAW: AtomicBool = AtomicBool::new(false);
static OTHER_VIEWS: AtomicU64 = AtomicU64::new(0);
static BLOCKS: AtomicU64 = AtomicU64::new(0);

fn seen() -> MutexGuard<'static, Seen> {
    SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn said(n: u64) -> bool {
    n <= 8 || n.is_power_of_two()
}

fn blocked(why: &'static str) {
    let n = BLOCKS.fetch_add(1, Relaxed) + 1;
    if said(n) {
        tracing::warn!("LARP_RR_RAW_BLOCKED n={n} why=\"{why}\"");
    }
}

fn blocked_output(why: &'static str, (table, dword): Slot, detail: &'static str) {
    // Throttle the same reason independently from failures at other stages.
    static OUTPUT_BLOCKS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    let index = [OUTPUTS, LAYER_OUTPUTS].into_iter().flatten()
        .position(|slot| slot == (table, dword)).unwrap();
    let count = OUTPUT_BLOCKS[index].fetch_add(1, Relaxed) + 1;
    let n = BLOCKS.fetch_add(1, Relaxed) + 1;
    if said(count) {
        tracing::warn!("LARP_RR_RAW_BLOCKED n={n} why=\"{why}\" table={table} dword={dword} detail=\"{detail}\"");
    }
}

#[derive(Clone)]
struct Bound {
    copy: Arc<HostTexture>,
    words: Option<[u32; 10]>,
    title: This,
}

impl Bound {
    fn resource(&self) -> &ID3D12Resource {
        &self.copy.texture
    }

    fn format(&self) -> DXGI_FORMAT {
        self.words.as_ref()
            .map(|words| DXGI_FORMAT(crate::resource::pc_format(words[0]) as i32))
            .filter(|&format| format != DXGI_FORMAT_UNKNOWN)
            .unwrap_or_else(|| unsafe { self.copy.texture.GetDesc() }.Format)
    }

    fn srv(&self) -> Option<D3D12_SHADER_RESOURCE_VIEW_DESC> {
        self.words.map(|mut words| {
            words[0] = crate::resource::pc_format(words[0]);
            unsafe { std::ptr::from_ref(&words).cast::<D3D12_SHADER_RESOURCE_VIEW_DESC>().read_unaligned() }
        })
    }

    fn target(&self) -> energy::PackedTarget<'_> {
        energy::PackedTarget { resource: self.resource(), format: self.format() }
    }

    fn into_input(
        mut self,
        host_copy: impl FnOnce(This) -> Option<Arc<HostTexture>>,
    ) -> Result<Self, &'static str> {
        require_own(&self.copy)?;
        if let Some(producer) = crate::resource::alias_of(self.title) {
            let copy = host_copy(producer).ok_or("raw reflection alias has no live source")?;
            require_own(&copy)?;
            use crate::resource::family;
            let view = self.format().0 as u32;
            let format = unsafe { copy.texture.GetDesc() }.Format.0 as u32;
            // A typed producer needs an explicit cast list even for its own format family.
            let typeless = family(format) == format && family(format + 1) == format;
            if view != format && !copy.casts().contains(&view) && !(typeless && family(view) == format) {
                return Err("raw reflection alias view format is incompatible with its producer");
            }
            self.copy = copy;
            self.title = producer;
        }
        Ok(self)
    }
}

pub(super) const SHARED_BINDING: &str = "a raw reflection binding lies in shared pool memory";

pub(super) fn require_own(copy: &HostTexture) -> Result<(), &'static str> {
    if copy.pooled() { Err(SHARED_BINDING) } else { Ok(()) }
}

fn bound(lookup: Lookup<'_>, slot: Slot) -> Option<Bound> {
    texture(lookup(slot.0, slot.1)?)
}

fn texture(view: View) -> Option<Bound> {
    let (resource, words) = match view {
        View::Shader(resource, words) => (resource, words),
        View::Unordered(resource, _, words) => (resource, words),
        _ => return None,
    };
    let title = resource as This;
    Some(Bound { copy: crate::resource::host_copy(title)?, words, title })
}

fn input(lookup: Lookup<'_>, slot: Slot, missing: &'static str) -> Result<Bound, &'static str> {
    bound(lookup, slot).ok_or(missing)?.into_input(crate::resource::host_copy)
}

fn output(list: &HostList, lookup: Lookup<'_>, slot: Slot, transition: bool) -> Result<(Bound, u32), &'static str> {
    lookup(slot.0, slot.1)
        .ok_or("descriptor missing")
        .and_then(|view| output_view(list, view, texture, transition))
}

fn opaque_output(list: &HostList, lookup: Lookup<'_>, index: usize) -> Result<Bound, &'static str> {
    let slot = OUTPUTS[index];
    let why = OUTPUT_REFUSALS[index];
    output(list, lookup, slot, false).map(|(target, _)| target).map_err(|detail| {
        if detail == SHARED_BINDING { return detail; }
        blocked_output(why, slot, detail);
        why
    })
}

fn output_view(
    list: &HostList,
    view: View,
    resolve: impl FnOnce(View) -> Option<Bound>,
    transition: bool,
) -> Result<(Bound, u32), &'static str> {
    match &view {
        View::Unordered(0, _, _) => return Err("null UAV"),
        View::Unordered(_, counter, _) if *counter != 0 => return Err("UAV has a counter"),
        View::Unordered(_, _, _) => {}
        View::Placed(true, _, _) => return Err("placed UAV has no native texture binding"),
        View::Shader(..) | View::Placed(false, ..) => return Err("descriptor is an SRV"),
        _ => return Err("descriptor is not a texture UAV"),
    }
    let target = resolve(view).ok_or("UAV has no host texture")?;
    require_own(&target.copy)?;
    if crate::resource::alias_of(target.title).is_some() {
        return Err("UAV resolves to a separate alias copy");
    }
    let desc = unsafe { target.resource().GetDesc() };
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || desc.DepthOrArraySize != 1
        || desc.SampleDesc.Count != 1
    {
        return Err("UAV is not a single-sampled non-array 2D texture");
    }
    if !desc.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS) {
        return Err("host texture lacks ALLOW_UNORDERED_ACCESS");
    }
    if let Some(words) = target.words.as_ref() {
        let view = unsafe { std::ptr::from_ref(words).cast::<D3D12_UNORDERED_ACCESS_VIEW_DESC>().read_unaligned() };
        if view.ViewDimension != D3D12_UAV_DIMENSION_TEXTURE2D {
            return Err("UAV dimension is not Texture2D");
        }
        let part = unsafe { view.Anonymous.Texture2D };
        if part.MipSlice != 0 || part.PlaneSlice != 0 {
            return Err("UAV does not select mip and plane zero");
        }
    }
    let layout = if transition {
        surfaces::ordered_layout0(list, &target.copy)
            .or_else(|| list.guide_layout_of_now(&target.copy, 0))
            .ok_or("UAV layout is untracked")?
    } else {
        list.guide_layout_of_now(&target.copy, 0).ok_or("UAV layout is untracked")?
    };
    if layout == crate::barriers::LAYOUT_UNDEFINED {
        return Err("UAV layout is UNDEFINED");
    }
    if !transition && !crate::barriers::holds(layout, crate::barriers::ACCESS_UNORDERED_ACCESS) {
        return Err("UAV layout does not allow unordered access");
    }
    Ok((target, layout))
}

fn constant_range(view: &View) -> Option<(u64, u64)> {
    match view {
        View::Constant(address, size) => Some((*address, u64::from(*size))),
        view => crate::descriptor::host::buffer_range(view),
    }
}

fn read_constants<const N: usize>(address: u64, size: u64) -> Option<[u8; N]> {
    let address = usize::try_from(address).ok()?;
    address.checked_add(N)?;
    if address == 0 || size < N as u64 || crate::regions::touches_taken(address, N) {
        return None;
    }
    let mut bytes = [0; N];
    crate::host::read_into(address as *const u8, &mut bytes).then_some(bytes)
}

fn constants<const N: usize>(view: Option<View>) -> Option<[u8; N]> {
    let (address, size) = constant_range(&view?)?;
    read_constants(address, size)
}

pub(crate) enum ConstantSlice<const N: usize> {
    Cpu([u8; N]),
    Gpu { buffer: ID3D12Resource, offset: u64 },
}

impl<const N: usize> ConstantSlice<N> {
    pub(crate) fn gpu(&self) -> Option<energy::BufferSlice<'_>> {
        match self {
            Self::Gpu { buffer, offset } => Some(energy::BufferSlice { resource: buffer, offset: *offset, size: N as u32 }),
            Self::Cpu(_) => None,
        }
    }

    fn energy<const M: usize>(&self, offsets: [usize; M]) -> energy::Constants<'_, [f32; M]> {
        match self {
            Self::Cpu(bytes) => energy::Constants::Cpu(offsets.map(|at| float(bytes, at))),
            Self::Gpu { buffer, offset } => energy::Constants::Gpu(energy::BufferSlice {
                resource: buffer, offset: *offset, size: N as u32,
            }),
        }
    }
}

/// Reads a bound constant range where the title's shader reads it. The GPU resource
/// and refresh belong to the consuming list, including on deferred-list boots.
pub(crate) fn resolve_gpu_constant_slice<const N: usize>(
    list: &HostList,
    view: Option<View>,
) -> Option<ConstantSlice<N>> {
    let view = view?;
    let (address, size) = constant_range(&view)?;
    let len = u64::from(u32::try_from(N).ok()?);
    if address == 0 || len == 0 || size < len || !len.is_multiple_of(4) {
        return None;
    }
    let end = address.checked_add(len)?;
    let taken = crate::regions::touches_taken(usize::try_from(address).ok()?, N);
    let shadow = match view {
        // Vodka's loose windows reject any ask touching taken memory.
        View::Constant(..) if taken => crate::shadow::try_find(address, len).ok()?,
        View::Constant(..) => crate::shadow::peek_existing(address, len),
        _ => crate::descriptor::host::try_buffer_copy(&view).ok()?
            .filter(|(_, base, bytes)| *base == address && *bytes >= len)
            .map(|(copy, _, _)| copy.shared()),
    };
    let card_written = crate::host::late() && crate::host::flights_write(address as usize, end as usize);
    if let Some(shadow) = shadow
        && (!taken || shadow.only_held())
        && (taken || shadow.only_held() || card_written || !matches!(view, View::Constant(..)))
    {
        use crate::askwhy::{Ask, Who};
        let offset = shadow.offset_in(address)?;
        if !offset.is_multiple_of(4) || shadow.left(address) < len {
            return None;
        }
        shadow.refresh(list, address, len, Ask::sized(Who::TableCbv, len));
        // The host constants scratch path orders preceding in-flight GPU writes.
        let desc = unsafe { shadow.buffer.GetDesc() };
        let (buffer, offset) = if (card_written && !shadow.writes_stay())
            || desc.Flags.contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE)
        {
            list.card_constants_at(&shadow, address, len)?
        } else {
            (shadow.buffer.clone(), offset)
        };
        list.keep(&buffer);
        return Some(ConstantSlice::Gpu { buffer, offset });
    }
    if taken || card_written {
        return None;
    }
    read_constants(address, size).map(ConstantSlice::Cpu)
}

fn snapshot_water_bias(list: &HostList, source: energy::BufferSlice<'_>) -> Option<ID3D12Resource> {
    let size = surfaces::BIAS_BYTES as u64;
    energy::validate_slice(&source, size as u32).ok()?;
    let host = crate::host::host()?;
    let buffer = hit::make_buffer(
        &host.device, size, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_COMMON,
    ).ok()?;
    crate::barriers::flush(list);
    crate::barriers::card_copy_before(list, Some(source.resource), &buffer, false);
    // SAFETY: the validated source range and the dedicated destination are kept by the list.
    unsafe { list.list.CopyBufferRegion(&buffer, 0, source.resource, source.offset, size) };
    crate::barriers::card_copy_after(list, Some(source.resource), &buffer);
    list.mark_work();
    list.keep(source.resource);
    list.keep(&buffer);
    Some(buffer)
}

fn stable_texture(extent: [u32; 2], format: DXGI_FORMAT) -> Result<ID3D12Resource, &'static str> {
    energy::check_extent(extent)?;
    let host = crate::host::host().ok_or("no host device for raw reflections")?;
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(extent[0]),
        Height: extent[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    let mut resource = None;
    // SAFETY: the descriptor describes a single-sampled texture with a typed format.
    unsafe {
        host.device.CreateCommittedResource(
            &heap, D3D12_HEAP_FLAG_NONE, &desc, energy::GUIDES_READ, None, &mut resource,
        )
    }
    .map_err(|_| "creating a raw reflection texture failed")?;
    resource.ok_or("creating a raw reflection texture returned no resource")
}

/// Leaves the reserved texture in its read state between submitted lists.
fn copy_to_stable(
    list: &HostList,
    copy: &Arc<HostTexture>,
    target: &ID3D12Resource,
    extent: [u32; 2],
    format: DXGI_FORMAT,
) -> Result<(), &'static str> {
    hit::list2(&list.list)?;
    let resource = &copy.texture;
    energy::check_texture(resource, extent, format)?;
    crate::barriers::flush(list);
    let layout = list.guide_layout_of_now(copy, 0)
        .filter(|layout| *layout != crate::barriers::LAYOUT_UNDEFINED)
        .ok_or("raw reflection copy source layout is unknown")?;
    let bracket = (!crate::barriers::holds(layout, crate::barriers::ACCESS_COPY_SOURCE))
        .then(|| crate::barriers::around(resource, [0; 6], layout, crate::barriers::ACCESS_COPY_SOURCE));
    if let Some([enter, _]) = bracket.as_ref() {
        crate::barriers::record_textures7(&list.list7, std::slice::from_ref(enter));
    }
    let location = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: borrowed interface is retained by the list before returning.
        pResource: std::mem::ManuallyDrop::new(Some(unsafe { std::mem::transmute_copy(resource) })),
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let region = D3D12_BOX { left: 0, top: 0, front: 0, right: extent[0], bottom: extent[1], back: 1 };
    let read = energy::GUIDES_READ;
    let copy_dest = D3D12_RESOURCE_STATE_COPY_DEST;
    // SAFETY: both textures cover the same region, with copy-compatible formats.
    unsafe {
        list.list.ResourceBarrier(&[crate::host::transition(target, read, copy_dest)]);
        list.list.CopyTextureRegion(&location(target), 0, 0, 0, &location(resource), Some(&region));
        list.list.ResourceBarrier(&[crate::host::transition(target, copy_dest, read)]);
    }
    if let Some([_, back]) = bracket.as_ref() {
        crate::barriers::record_textures7(&list.list7, std::slice::from_ref(back));
    }
    list.mark_work();
    list.hold(Box::new(copy.clone()));
    list.keep(target);
    Ok(())
}

fn boot_rays(frame: BootFrame, extent: [u32; 2]) -> Result<ID3D12Resource, &'static str> {
    let mut seen = seen();
    if frame.generation != state::boot_generation() {
        return Err("the ray words belong to a retired render generation");
    }
    if let Some((generation, size, rays)) = &seen.boot_rays
        && *generation == frame.generation && *size == extent
    {
        return Ok(rays.clone());
    }
    let rays = stable_texture(extent, DXGI_FORMAT_R32_UINT)?;
    seen.boot_rays = Some((frame.generation, extent, rays.clone()));
    Ok(rays)
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn float(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(word(bytes, at))
}

fn frame_constants(lookup: Lookup<'_>) -> Option<[u8; FRAME_BYTES]> {
    constants(lookup(FRAME.0, FRAME.1))
}

fn frame_value(lookup: Lookup<'_>) -> Option<u32> {
    frame_constants(lookup).map(|bytes| word(&bytes, FRAME_VALUE))
}

fn live_render() -> Result<[u32; 2], &'static str> {
    if state::boot_mode() {
        return crate::dlss::raw_render().ok_or("no live render size");
    }
    crate::dlss::live_sizes().map(|(render, _)| render).ok_or("no live render size")
}

fn trace_grid(render: [u32; 2]) -> [u32; 2] {
    if crate::rrhit::full_res_reflections() { render } else { render.map(|n| n.div_ceil(2)) }
}

fn asked() -> bool {
    state::decision().0
}

fn sighted(observed: Option<u32>, sight: Sight) -> Token {
    if observed.is_some() {
        return state::note_sight(observed, sight);
    }
    blocked(FRAME_UNREADABLE);
    state::note_sight(None, Sight::Blocked);
    Token::STOCK
}

fn token_at(observed: Option<u32>) -> Token {
    let token = state::token_of(observed);
    if token.issued && observed == Some(token.title_frame) { token } else { Token::STOCK }
}

fn refuse(token: Token, why: &'static str) {
    if token.raw {
        state::taint(Taint::Refused(why));
    } else {
        if !OUTPUT_REFUSALS.contains(&why) {
            blocked(why);
        }
        state::note_sight(Some(token.title_frame), Sight::Blocked);
    }
}

/// The token one of the five programs binds under: found by the frame value in its own scene constants, stock, counted and tainting a raw frame when that value is missing or unexplained. The dither declares no frame constants: it is bound by the value its table holds when a token explains it, else by the newest two tokens.
pub(crate) fn bind_token(program: u64, lookup: Lookup<'_>) -> Token {
    if let Some(frame) = state::boot_frame() {
        return frame.token;
    }
    if program == state::MATERIAL {
        return state::bind_dither(frame_value(lookup));
    }
    let value = frame_value(lookup);
    if value.is_none() {
        blocked(FRAME_UNREADABLE);
    }
    state::bind(program, value)
}

fn surface_capture_frame(boot: Option<BootFrame>, lookup: Lookup<'_>) -> Option<surfaces::FrameKey> {
    let token = boot.map_or_else(|| token_at(frame_value(lookup)), |frame| frame.token);
    if !token.raw || !token.knobs.guides {
        return None;
    }
    match boot {
        Some(_) => surfaces::capture_key(),
        None => Some(surfaces::FrameKey::Legacy(state::frame_of(token))),
    }
}

/// Runs what the raw chain owes after a title compute dispatch of `program`; true when a host pass was recorded and the title's state must be set again.
pub(crate) fn dispatched(list: &HostList, program: u64, lookup: Lookup<'_>, boot: Option<BootFrame>) -> bool {
    let Some(role) = state::role_of(program) else {
        return false;
    };
    if surfaces::captures(program)
        && let Some(key) = surface_capture_frame(boot, lookup)
    {
        if indirect::condition().is_some() {
            // A zero-count indirect dispatch does not produce readable guides.
            surfaces::note_predicated_capture();
        } else {
            surfaces::note(list, key, program, lookup, || {
                let (slot, dwords) = surfaces::FRAME;
                match resolve_gpu_constant_slice::<{ surfaces::BIAS_BYTES }>(list, lookup(slot, dwords))? {
                    ConstantSlice::Cpu(bytes) => surfaces::Bias::of_bytes(&bytes),
                    gpu => {
                        let backing = gpu.gpu()?;
                        let buffer = snapshot_water_bias(list, backing)?;
                        surfaces::Bias::of_slice(energy::BufferSlice {
                            resource: &buffer, offset: 0, size: surfaces::BIAS_BYTES as u32,
                        })
                    }
                }
            });
        }
    }
    if let Some(frame) = boot {
        return boot_dispatched(list, frame, role, lookup);
    }
    match role {
        Role::Sibling | Role::Cull => false,
        Role::Prepass => {
            rays_seen(lookup);
            false
        }
        Role::Resolve => resolved(list, lookup),
        Role::Water => layered(list, layers::Layer::Water, lookup),
        Role::Alpha => layered(list, layers::Layer::Alpha, lookup),
        Role::StockOnly => {
            sighted(frame_value(lookup), Sight::StockOnly);
            false
        }
        Role::SsrVariant => {
            sighted(frame_value(lookup), Sight::SsrVariant);
            false
        }
        Role::ComputeForm => {
            sighted(frame_value(lookup), Sight::ComputeForm);
            false
        }
        Role::ComputeTrace => {
            let token = sighted(frame_value(lookup), Sight::ComputeForm);
            if token.raw || (token.issued && asked()) {
                capture(list, lookup, COMPUTE_TRACE, None, token);
            }
            false
        }
    }
}

fn boot_dispatched(list: &HostList, frame: BootFrame, role: Role, lookup: Lookup<'_>) -> bool {
    let token = frame.token;
    let recorded = match role {
        Role::Prepass => {
            if let Err(why) = live_render().and_then(|render| remember_boot_prepass(frame, render, lookup)) {
                blocked(why);
                state::boot_refused(frame, why);
            }
            return false;
        }
        Role::Cull => {
            let pending = seen().take_boot_prepass_rays(frame);
            if let Some((_, rays, grid)) = pending {
                let save = || {
                    let target = boot_rays(frame, grid)?;
                    copy_to_stable(list, &rays, &target, grid, DXGI_FORMAT_R32_UINT)
                };
                match save() {
                    Ok(()) => state::boot_producer(list, frame, Producer::Rays),
                    Err(why) => {
                        blocked(why);
                        state::boot_refused(frame, why);
                    }
                }
            }
            return false;
        }
        Role::Resolve => boot_opaque(list, frame, || opaque(list, lookup, token, Some(frame))),
        Role::Water | Role::Alpha => {
            let layer = if role == Role::Water { layers::Layer::Water } else { layers::Layer::Alpha };
            boot_layer(list, frame, layer, layer_bindings(list, lookup))
        }
        Role::ComputeTrace => {
            boot_trace(list, frame, lookup, COMPUTE_TRACE, None);
            return false;
        }
        Role::Sibling | Role::ComputeForm => return false,
        Role::StockOnly | Role::SsrVariant => {
            // Some stock programs run for secondary views. The primary energy/hit stamps
            // determine whether this evaluate consumed a complete raw view.
            return false;
        }
    };
    if let Err(why) = recorded {
        if !OUTPUT_REFUSALS.contains(&why) {
            blocked(why);
        }
        if role != Role::Resolve && why == SHARED_BINDING {
            state::boot_refused(frame, why);
        }
        return false;
    }
    true
}

fn remember_boot_prepass(frame: BootFrame, render: [u32; 2], lookup: Lookup<'_>) -> Result<(), &'static str> {
    let grid = trace_grid(render);
    let rays = input(lookup, RAYS, "the opaque ray words are unavailable")?;
    // Cull rewrites the ray words in place. Keep the source until that dispatch.
    seen().boot_prepass_rays = Some((frame, rays.copy, grid));
    Ok(())
}

fn rays_seen(lookup: Lookup<'_>) {
    let token = token_at(frame_value(lookup));
    if !token.issued || !(token.raw || asked()) {
        return;
    }
    if let Some(rays) = bound(lookup, RAYS) {
        let rays = rays.into_input(crate::resource::host_copy).map(|binding| binding.copy);
        seen().rays.put(token, rays);
    }
}

struct Opaque {
    samples: Bound,
    rays: ID3D12Resource,
    title_rays: Option<Arc<HostTexture>>,
    material: Bound,
    exposure: Bound,
    outputs: [Bound; 2],
    scales: ConstantSlice<8>,
    frame: ConstantSlice<FRAME_BYTES>,
    extent: [u32; 2],
}

fn opaque(list: &HostList, lookup: Lookup<'_>, token: Token, boot: Option<BootFrame>) -> Result<Opaque, &'static str> {
    let samples = input(lookup, SAMPLES, "the opaque samples are not bound")?;
    let material = input(lookup, MATERIAL, "the material guide is not bound")?;
    let exposure = input(lookup, EXPOSURE, "the exposure is not bound")?;
    let outputs = [opaque_output(list, lookup, 0)?, opaque_output(list, lookup, 1)?];
    let extent = live_render()?;
    let (rays, title_rays) = if let Some(boot) = boot {
        boot_opaque_rays(list, boot, extent)?
    } else {
        let rays = seen().rays.get(token).cloned().ok_or("the ray words of this frame were not seen")??;
        (rays.texture.clone(), Some(rays))
    };
    let scales = resolve_gpu_constant_slice(list, lookup(SCALES.0, SCALES.1))
        .ok_or("the energy scale constants have no usable backing")?;
    let frame = resolve_gpu_constant_slice(list, lookup(FRAME.0, FRAME.1))
        .ok_or("the frame constants have no usable backing")?;
    Ok(Opaque { samples, rays, title_rays, material, exposure, outputs, scales, frame, extent })
}

fn boot_opaque_rays(
    list: &HostList,
    frame: BootFrame,
    extent: [u32; 2],
) -> Result<(ID3D12Resource, Option<Arc<HostTexture>>), &'static str> {
    hit::list2(&list.list)?;
    let pending = seen().take_boot_prepass_rays(frame);
    if let Some((_, rays, _)) = pending {
        require_own(&rays)?;
        state::boot_producer(list, frame, Producer::Rays);
        Ok((rays.texture.clone(), Some(rays)))
    } else {
        Ok((boot_rays(frame, trace_grid(extent))?, None))
    }
}

struct Readable<'a> {
    list: &'a HostList,
    back: Vec<crate::barriers::Texture>,
}

impl Drop for Readable<'_> {
    fn drop(&mut self) {
        crate::barriers::record_textures7(&self.list.list7, &self.back);
    }
}

/// Brackets reads of already validated own-memory inputs.
fn readable<'a, 'tex>(
    list: &'a HostList,
    reads: impl IntoIterator<Item = &'tex Arc<HostTexture>>,
) -> Result<Readable<'a>, &'static str> {
    crate::barriers::flush(list);
    let mut done: Vec<*const HostTexture> = Vec::new();
    let (mut to, mut back) = (Vec::new(), Vec::new());
    for copy in reads {
        if done.contains(&Arc::as_ptr(copy)) {
            continue;
        }
        done.push(Arc::as_ptr(copy));
        match list.guide_layout_of_now(copy, 0) {
            None => {}
            Some(crate::barriers::LAYOUT_UNDEFINED) => return Err("a raw reflection input has no defined layout"),
            Some(layout) if crate::barriers::holds(layout, crate::barriers::ACCESS_SHADER_RESOURCE) => {}
            Some(layout) => {
                let [enter, leave] =
                    crate::barriers::around(&copy.texture, [0; 6], layout, crate::barriers::ACCESS_SHADER_RESOURCE);
                to.push(enter);
                back.push(leave);
            }
        }
    }
    if !to.is_empty() {
        list.mark_work();
        crate::barriers::record_textures7(&list.list7, &to);
    }
    Ok(Readable { list, back })
}

fn record_energy(list: &HostList, token: Token, opaque: &Opaque, boot: Option<BootFrame>) -> Result<(), &'static str> {
    let reads = [&opaque.samples.copy, &opaque.material.copy, &opaque.exposure.copy];
    let _readable = readable(list, reads.into_iter().chain(&opaque.title_rays))?;
    let fault = state::fault();
    let ray_grid = trace_grid(opaque.extent);
    let readback = energy::record(
        list,
        energy::Inputs {
            samples: opaque.samples.resource(),
            rays: &opaque.rays,
            ray_grid,
            material: opaque.material.resource(),
            material_srv: opaque.material.srv(),
            exposure: opaque.exposure.resource(),
            exposure_srv: opaque.exposure.srv(),
        },
        [opaque.outputs[0].target(), opaque.outputs[1].target()],
        opaque.extent,
        energy::Params {
            scales: opaque.scales.energy([0, 4]),
            frame: opaque.frame.energy([0x190, 0x90, 0x74]),
            keep_mask: token.knobs.keep,
            force_unit_factor: unit_factor(fault),
            tint: tint(fault),
        },
        state::words_asked().then(|| u64::from(token.serial)),
    )?;
    if let Some(frame) = boot {
        state::boot_producer(list, frame, Producer::Energy);
    } else {
        state::note_energy();
    }
    if let Some(readback) = readback {
        let mut seen = seen();
        if seen.readbacks.len() >= READBACKS_KEPT {
            seen.readbacks.remove(0);
        }
        seen.readbacks.push(readback);
    }
    Ok(())
}

fn boot_opaque(
    list: &HostList,
    frame: BootFrame,
    bindings: impl FnOnce() -> Result<Opaque, &'static str>,
) -> Result<(), &'static str> {
    let result = bindings().and_then(|opaque| record_energy(list, frame.token, &opaque, Some(frame)));
    if let Err(why) = result {
        state::boot_refused(frame, why);
    }
    result
}

fn resolved(list: &HostList, lookup: Lookup<'_>) -> bool {
    let Some(value) = frame_value(lookup) else {
        state::forget_resolve();
        sighted(None, Sight::Resolve);
        return false;
    };
    let token = token_at(Some(value));
    if !token.issued || !(token.raw || asked()) {
        state::resolved(value, true);
        return false;
    }
    let result = opaque(list, lookup, token, None).and_then(|bindings| {
        if token.raw {
            record_energy(list, token, &bindings, None)?;
        }
        Ok(())
    });
    match result {
        Ok(()) => {
            state::resolved(value, true);
            token.raw
        }
        Err(why) => {
            if !OUTPUT_REFUSALS.contains(&why) {
                blocked(why);
            }
            state::resolved(value, false);
            false
        }
    }
}

struct Layered {
    samples: Bound,
    owners: Bound,
    outputs: [(Bound, u32); 2],
    extent: [u32; 2],
}

fn layer_outputs(
    results: [Result<(Bound, u32), &'static str>; 2],
) -> Result<[(Bound, u32); 2], &'static str> {
    match results {
        [Err(SHARED_BINDING), _] | [_, Err(SHARED_BINDING)] => Err(SHARED_BINDING),
        [Ok(first), Ok(second)] => Ok([first, second]),
        [Ok(only), Err(_)] | [Err(_), Ok(only)] => Ok([only.clone(), only]),
        [Err(first), Err(second)] => {
            blocked_output(OUTPUT_REFUSALS[2], LAYER_OUTPUTS[0], first);
            blocked_output(OUTPUT_REFUSALS[3], LAYER_OUTPUTS[1], second);
            Err(OUTPUT_REFUSALS[2])
        }
    }
}

fn layer_bindings(list: &HostList, lookup: Lookup<'_>) -> Result<Layered, &'static str> {
    let outputs = LAYER_OUTPUTS.map(|slot| {
        let (target, layout) = output(list, lookup, slot, true)?;
        if target.format() != DXGI_FORMAT_R32_UINT {
            return Err("UAV does not hold packed R32_UINT reflection color");
        }
        Ok((target, layout))
    });
    let outputs = layer_outputs(outputs)?;
    let samples = input(lookup, LAYER_SAMPLES, "the layer samples are not bound")?;
    let owners = input(lookup, LAYER_OWNERS, "the layer owners are not bound")?;
    Ok(Layered {
        samples,
        owners,
        outputs,
        extent: live_render()?,
    })
}

fn record_layer(list: &HostList, layer: layers::Layer, token: Token, layered: &Layered) -> Result<(), &'static str> {
    let [(first, _), (second, _)] = &layered.outputs;
    if [first, second].iter().any(|output| {
        output.resource() == layered.samples.resource() || output.resource() == layered.owners.resource()
    }) {
        return Err("a layer output aliases a layer input");
    }
    let pass = layers::plan(
        layer,
        layers::Inputs {
            samples: layered.samples.resource(),
            sample_format: layered.samples.format(),
            sample_srv: layered.samples.srv(),
            owners: layered.owners.resource(),
            owner_srv: layered.owners.srv(),
        },
        [first.target(), second.target()],
        layered.extent,
        token.knobs.keep,
        tint(state::fault()),
    )?;
    let _readable = readable(list, [&layered.samples.copy, &layered.owners.copy])?;
    let (to, back): (Vec<_>, Vec<_>) = layered.outputs.iter().enumerate().filter_map(|(i, (target, layout))| {
        let same = i == 1 && first.resource() == second.resource();
        (!same && !crate::barriers::holds(*layout, crate::barriers::ACCESS_UNORDERED_ACCESS))
            .then(|| surfaces::bracket(target.resource(), surfaces::Use::Write, *layout))
    }).map(|[enter, leave]| (enter, leave)).unzip();
    crate::barriers::record_textures7(&list.list7, &to);
    pass.record(list);
    crate::barriers::record_textures7(&list.list7, &back);
    Ok(())
}

fn boot_layer(
    list: &HostList,
    frame: BootFrame,
    layer: layers::Layer,
    bindings: Result<Layered, &'static str>,
) -> Result<(), &'static str> {
    let result = bindings.and_then(|bindings| record_layer(list, layer, frame.token, &bindings));
    state::boot_producer(list, frame, Producer::Layer { recorded: result.is_ok() });
    result
}

fn layered(list: &HostList, layer: layers::Layer, lookup: Lookup<'_>) -> bool {
    let token = sighted(frame_value(lookup), Sight::Sibling);
    if !token.issued || !(token.raw || asked()) {
        return false;
    }
    let bindings = match layer_bindings(list, lookup) {
        Ok(bindings) => bindings,
        Err(why) => {
            refuse(token, why);
            return false;
        }
    };
    if !token.raw {
        return false;
    }
    match record_layer(list, layer, token, &bindings) {
        Ok(()) => state::note_layer(),
        Err(why) => state::taint(Taint::Refused(why)),
    }
    true
}

fn with_boot_view<T>(
    frame: BootFrame,
    depth: &ID3D12Resource,
    render: [u32; 2],
    f: impl FnOnce(&mut BootView) -> T,
) -> Result<T, &'static str> {
    let mut seen = seen();
    let grid = trace_grid(render);
    if frame.generation != state::boot_generation() {
        return Err("the trace belongs to a retired render generation");
    }
    seen.boot_views.retain(|view| {
        view.generation == frame.generation && view.used.saturating_add(VIEW_KEPT) >= frame.sequence
    });
    let index = match seen.boot_views.iter().position(|view| {
        view.depth == *depth && view.render == render && view.grid == grid
    }) {
        Some(index) => index,
        None => {
            if let Some(old) = view_to_forget(seen.boot_views.iter().map(|view| view.used), frame.sequence)? {
                seen.boot_views.swap_remove(old);
            }
            let host = crate::host::host().ok_or("no host device for raw reflection trace")?;
            seen.boot_views.push(BootView {
                generation: frame.generation, depth: depth.clone(), render, grid,
                distance: stable_texture(grid, DXGI_FORMAT_R16G16_FLOAT)?,
                owners: stable_texture(grid, DXGI_FORMAT_R32_UINT)?,
                stamp: hit::boot_stamp(&host.device)?,
                clock: hit::clock()?,
                captures: Vec::new(),
                used: frame.sequence,
            });
            seen.boot_views.len() - 1
        }
    };
    let view = &mut seen.boot_views[index];
    view.used = view.used.max(frame.sequence);
    Ok(f(view))
}

fn matches_viewport(render: [u32; 2], viewport: [f32; 4]) -> bool {
    let [x, y, w, h] = viewport;
    x == 0.0 && y == 0.0 && w.is_finite() && h.is_finite()
        && [w, h].map(|v| v.round() as u32) == render
}

fn boot_trace(
    list: &HostList,
    frame: BootFrame,
    lookup: Lookup<'_>,
    slots: [Slot; 3],
    viewport: Option<[f32; 4]>,
) {
    let capture = || {
        let render = live_render()?;
        if viewport.is_some_and(|viewport| !matches_viewport(render, viewport)) {
            return Ok(());
        }
        let grid = trace_grid(render);
        let depth = bound(lookup, DEPTH).ok_or("the trace depth is not bound")?;
        require_own(&depth.copy)?;
        distance::depth_view(depth.resource(), render)?;
        let distance = input(lookup, slots[0], "the trace distance is not bound")?;
        let owners = input(lookup, slots[1], "the trace owners are not bound")?;
        energy::check_texture(distance.resource(), grid, DXGI_FORMAT_R16G16_FLOAT)?;
        energy::check_texture(owners.resource(), grid, DXGI_FORMAT_R32_UINT)?;
        let camera = constants::<480>(lookup(slots[2].0, slots[2].1))
            .and_then(|bytes| hit::Camera::of_bytes(&bytes))
            .ok_or("the raw trace camera is unavailable")?;
        let pair = [distance.copy.clone(), owners.copy.clone()];
        let reserved = with_boot_view(frame, depth.resource(), render, |view| {
            view.reserve(frame, pair).then(|| {
                (view.distance.clone(), view.owners.clone(), view.stamp.clone(), view.clock.clone())
            })
        })?;
        let Some((hit, words, stamp, clock)) = reserved else {
            return Ok(());
        };
        // The GPU may execute this producer before an evaluate that recorded first.
        let view = hit::View { frame: frame.sequence, depth_serial: depth.resource().as_raw() as u64, render };
        let written = (|| {
            copy_to_stable(list, &distance.copy, &hit, grid, DXGI_FORMAT_R16G16_FLOAT)?;
            copy_to_stable(list, &owners.copy, &words, grid, DXGI_FORMAT_R32_UINT)?;
            hit::mark_boot(list, &stamp, &clock, camera, view, state::fault() == Some(Fault::Stamp))?;
            list.hold(Box::new(depth.copy.clone()));
            Ok::<(), &'static str>(())
        })();
        with_boot_view(frame, depth.resource(), render, |view| {
            if written.is_ok() {
                if let Some(capture) = view.captures.iter_mut().find(|capture| capture.frame == frame) {
                    capture.camera = Some(camera);
                }
            } else {
                view.captures.retain(|capture| capture.frame != frame || capture.camera.is_some());
            }
        })?;
        written?;
        Ok::<(), &'static str>(())
    };
    if let Err(why) = capture() {
        // A secondary draw with a missing descriptor cannot revoke a valid primary capture.
        blocked(why);
        if why == SHARED_BINDING {
            state::boot_refused(frame, why);
        }
    }
}

pub(crate) fn boot_trace_camera(
    frame: BootFrame,
    depth: &ID3D12Resource,
    render: [u32; 2],
    jitter: [f32; 2],
) -> Option<hit::Camera> {
    let seen = seen();
    let camera = seen.boot_views.iter()
        .find(|view| view.generation == frame.generation && view.depth == *depth && view.render == render)?
        .captures.iter().find(|capture| capture.frame == frame)?.camera?;
    hit::jitter_matches(camera.jitter_pixels(render), jitter).then_some(camera)
}

pub(crate) fn boot_hit_trace(
    frame: BootFrame,
    depth: &ID3D12Resource,
    render: [u32; 2],
    camera: hit::Camera,
) -> Result<hit::Matched, &'static str> {
    distance::depth_view(depth, render)?;
    with_boot_view(frame, depth, render, |view| hit::Matched {
        distance: view.distance.clone(), owners: view.owners.clone(),
        grid: view.grid, camera,
        view: hit::View { frame: frame.sequence, depth_serial: depth.as_raw() as u64, render },
        stamp: view.stamp.clone(), clock: view.clock.clone(),
    })
}

fn traced(
    list: &HostList,
    lookup: Lookup<'_>,
    slots: [Slot; 3],
    viewport: Option<[f32; 2]>,
    token: Token,
) -> Result<(), &'static str> {
    let render = live_render()?;
    if let Some(drawn) = viewport.map(|size| size.map(|n| n.round() as u32))
        && drawn != render
    {
        let n = OTHER_VIEWS.fetch_add(1, Relaxed) + 1;
        if said(n) {
            tracing::info!(
                "LARP_RR_RAW_TRACE_OTHER_VIEW n={n} viewport={}x{} render={}x{}",
                drawn[0],
                drawn[1],
                render[0],
                render[1]
            );
        }
        return Ok(());
    }
    let distance = bound(lookup, slots[0]).ok_or("the trace distance is not bound")?;
    let owners = bound(lookup, slots[1]).ok_or("the trace owners are not bound")?;
    let camera = constants::<480>(lookup(slots[2].0, slots[2].1)).ok_or("the trace view constants are unreadable")?;
    let depth = bound(lookup, DEPTH).ok_or("the trace depth is not bound")?;
    for binding in [&distance, &owners, &depth] {
        require_own(&binding.copy)?;
    }
    let frame = state::frame_of(token);
    let depth_serial = depth.resource().as_raw() as u64;
    let view = match viewport {
        Some(viewport) => hit::View::from_drawn_viewport(frame, depth_serial, viewport)?,
        None => hit::View { frame, depth_serial, render },
    };
    if !token.raw {
        return Ok(());
    }
    hit::note(
        list,
        view,
        trace_grid(render),
        distance.resource(),
        owners.resource(),
        &camera,
        state::fault() == Some(Fault::Stamp),
    )?;
    let mut seen = seen();
    if seen.traces.len() >= TRACES_KEPT {
        seen.traces.remove(0);
    }
    seen.traces.push(Traced { frame, distance: distance.copy, owners: owners.copy });
    Ok(())
}

fn capture(list: &HostList, lookup: Lookup<'_>, slots: [Slot; 3], viewport: Option<[f32; 2]>, token: Token) {
    if let Err(why) = traced(list, lookup, slots, viewport, token) {
        blocked(why);
    }
}

/// Whether a pipeline with these stage programs is the drawn form of the reflection trace.
pub(crate) fn trace_stages(mut programs: impl Iterator<Item = u64> + Clone) -> bool {
    programs.clone().any(|program| program == TRACE_VERTEX) && programs.any(|program| TRACE_PIXEL.contains(&program))
}

/// Notes the drawn form of the trace for the frame whose constants it carries; a draw at another extent than the render size is another view and is left alone.
pub(crate) fn trace_drawn(list: &HostList, viewport: Option<[f32; 4]>, lookup: Lookup<'_>) {
    let Some(viewport) = viewport else { return };
    if let Some(frame) = state::boot_frame() {
        boot_trace(list, frame, lookup, DRAWN_TRACE, Some(viewport));
        return;
    }
    let [x, y, w, h] = viewport;
    if x != 0.0 || y != 0.0 {
        return;
    }
    let viewport = Some([w, h]);
    let token = match frame_value(lookup) {
        Some(value) => token_at(Some(value)),
        None => sighted(None, Sight::Sibling),
    };
    if viewport.is_none() || !token.issued || !(token.raw || asked()) {
        return;
    }
    capture(list, lookup, DRAWN_TRACE, viewport, token);
}

fn prepare() {
    if PREPARED.load(Relaxed) || !state::preparing() {
        return;
    }
    PREPARED.store(true, Relaxed);
    // Compiled on a thread of its own. Begun at the first frame of the world it took nine
    // seconds beside everything else there, all of them shown with the raw reflections'
    // noise.
    crate::rrdecode::prepare();
    if !crate::vendor::policy().compact_prebuilt_rt {
        state::note_own_compaction_off();
    }
    let made = |pass: HostPass, result: Result<(), &'static str>| {
        if let Err(why) = result {
            tracing::warn!("LARP_RR_RAW_HOST_PASS pass={} refused=\"{why}\"", pass.name());
        }
        state::note_host_pso(pass, result.is_ok());
    };
    made(HostPass::Energy, energy::prepare());
    made(HostPass::Water, layers::prepare());
    made(HostPass::Alpha, layers::prepare());
    made(HostPass::Distance, distance::prepare().and_then(|()| hit::prepare()));
    if state::words_asked()
        && let Err(why) = energy::prepare_counts()
    {
        tracing::warn!("LARP_RR_RAW_WORDS refused=\"{why}\"");
    }
}

fn poll_words() {
    seen().readbacks.retain(|readback| match readback.poll() {
        Ok(Some(counts)) => {
            state::note_words(state::Words {
                serial: counts.serial as u16,
                sentinel: counts.sentinel,
                canon_nan: counts.canon_nan,
            });
            false
        }
        Ok(None) => true,
        Err(_) => false,
    });
}

fn unit_factor(fault: Option<Fault>) -> f32 {
    if fault == Some(Fault::Energy) { 1.0 } else { 0.0 }
}

fn tint(fault: Option<Fault>) -> f32 {
    if fault == Some(Fault::Tint) { 1.3 } else { 1.0 }
}

const STAMP_POLLS: usize = 16;

fn drain_stamps(
    mut poll: impl FnMut() -> Result<Option<(u64, hit::Stamp)>, (u64, &'static str)>,
    mut report: impl FnMut(u64, bool, Option<&'static str>),
) {
    for _ in 0..STAMP_POLLS {
        match poll() {
            Ok(None) => return,
            Ok(Some((serial, stamp))) => report(serial, stamp == hit::Stamp::Matched, None),
            Err((serial, why)) => report(serial, false, Some(why)),
        }
    }
}

pub(crate) fn poll_stamps() {
    state::poll_boot_reports();
    drain_stamps(hit::poll_stamp, |serial, matched, lost| {
        if let Some(why) = lost {
            blocked(why);
        }
        state::stamped(serial, matched);
    });
}

fn present_armed(list: &HostList) {
    prepare();
    poll_stamps();
    poll_words();
    let present = crate::queue::presented();
    if present.is_multiple_of(120) {
        let counts = surfaces::counts();
        tracing::info!(
            present, water_captured = counts.water_captured, glass_captured = counts.glass_captured,
            water_recorded = counts.water_recorded, glass_recorded = counts.glass_recorded, water_dropped = counts.water_dropped,
            glass_dropped = counts.glass_dropped, owners_dropped = counts.owners_dropped,
            water_no_owners = counts.water_no_owners, glass_no_owners = counts.glass_no_owners,
            water_unused = counts.water_unused, glass_unused = counts.glass_unused,
            water_superseded = counts.water_superseded, glass_superseded = counts.glass_superseded,
            ring_miss = counts.ring_miss, predicated_captures = counts.predicated_captures,
            "LARP_RR_RAW_SURFACES"
        );
    }
    let clock = if state::boot_mode() {
        Some(present + 1)
    } else {
        state::clock()
    };
    if let Some(clock) = clock
        && let Err(why) = hit::present(list, clock)
    {
        blocked(why);
    }
}

fn present_with(armed: bool, run: impl FnOnce()) {
    if armed {
        run();
    }
}

/// The present-time work of an armed boot: host passes are prepared once, late reports are read and the clock of the next frame is written.
pub(crate) fn present(list: &HostList) {
    present_with(armed(), || present_armed(list));
}

/// The token an upscaler evaluate runs under: the one the opaque resolve of this frame ran under.
pub(crate) fn begin_eval(reconstruction_capable: bool) -> state::Eval {
    if !armed() || state::boot_mode() {
        return state::Eval::STOCK;
    }
    let eval = state::begin_eval(reconstruction_capable);
    EVAL_RAW.store(eval.raw, Relaxed);
    eval
}

/// Reports how the evaluate begun last ended; false means the result must not count as an RR fallback.
pub(crate) fn evaluated(reconstructed: Option<bool>) -> bool {
    state::boot_mode() || state::evaluated(reconstructed)
}

/// Whether the resolve snapshot of the stock hit distance has no reader this frame: the frame being recorded and the last evaluate are both raw.
pub(crate) fn replaces_snapshot() -> bool {
    replaces_hit() && frame_token().raw
}

/// Whether the evaluate being recorded takes its hit distance from the raw chain instead of the resolve snapshot.
pub(crate) fn replaces_hit() -> bool {
    armed() && (state::boot_mode() || EVAL_RAW.load(Relaxed))
}

fn hit_chain(
    list: &HostList,
    token: Token,
    depth: &ID3D12Resource,
    diffuse_albedo: &ID3D12Resource,
    targets: guides::Targets<'_>,
    render: [u32; 2],
    jitter: [f32; 2],
) -> Result<(), &'static str> {
    let frame = state::frame_of(token);
    let trace = hit::take(hit::View { frame, depth_serial: depth.as_raw() as u64, render }, jitter)?;
    let copies = seen()
        .traces
        .iter()
        .rev()
        .find(|traced| {
            traced.frame == frame && traced.distance.texture == trace.distance && traced.owners.texture == trace.owners
        })
        .map(|traced| (traced.distance.clone(), traced.owners.clone()))
        .ok_or("the trace of this frame is no longer held")?;
    let _readable = readable(list, [&copies.0, &copies.1])?;
    // In a raw boot the frame's captures are keyed by the submission (as
    // larp-more-better v0.8.1's dispatch passes surface_key); otherwise by
    // the title frame the trace was taken for.
    let key = if state::boot_mode() && token.knobs.guides {
        surfaces::capture_key()
    } else {
        Some(surfaces::FrameKey::Legacy(frame))
    };
    record_surface_chain(list, &trace, depth, diffuse_albedo, targets, jitter, token, key)
}

/// Records the optional layers with the matched trace's frame key and keeps their
/// title-resource transitions active until all guide passes have been recorded.
pub(crate) fn record_surface_chain(
    list: &HostList,
    trace: &hit::Matched,
    depth: &ID3D12Resource,
    diffuse_albedo: &ID3D12Resource,
    targets: guides::Targets<'_>,
    jitter: [f32; 2],
    token: Token,
    key: Option<surfaces::FrameKey>,
) -> Result<(), &'static str> {
    let render = trace.view.render;
    let surface_guides = token.raw && token.knobs.guides;
    let held = key.filter(|_| surface_guides).map(surfaces::take_for_eval).unwrap_or_default();
    let policy = if surface_guides { surfaces::GuidePolicy::Surfaces } else { surfaces::GuidePolicy::Off };
    let mut layers = held.layers(list, surfaces::Scene { depth, render, grid: trace.grid, diffuse_albedo, policy });
    let inputs = ChainInputs { water: layers.water.take(), glass: layers.glass.take(), motion: None };
    let (water, glass) = (inputs.water.is_some(), inputs.glass.is_some());
    let result = record_chain(list, trace, depth, targets, render, jitter, token.serial, inputs);
    drop(layers);
    result.map(|_| surfaces::note_recorded(water, glass))
}

/// Optional surface plans share the same trace, scene depth and output textures.
struct ChainInputs<'a> {
    pub water: Option<guides::water::Inputs<'a>>,
    pub glass: Option<guides::glass::Inputs<'a>>,
    pub motion: Option<guides::ChainMotion<'a>>,
}

fn record_chain<'a>(
    list: &HostList,
    trace: &'a hit::Matched,
    depth: &'a ID3D12Resource,
    targets: guides::Targets<'a>,
    render: [u32; 2],
    jitter: [f32; 2],
    serial: u16,
    inputs: ChainInputs<'a>,
) -> Result<guides::ChainOutput<'a>, &'static str> {
    guides::record_chain(list, guides::Chain {
        trace, depth, targets, render, jitter, serial,
        water: inputs.water, glass: inputs.glass, motion: inputs.motion,
    })
}

/// Writes the raw hit distance of the evaluated frame into the decode targets; false binds no hit distance and taints the frame.
pub(crate) fn guide_hit(
    list: &HostList,
    depth: Option<&ID3D12Resource>,
    diffuse_albedo: &ID3D12Resource,
    targets: guides::Targets<'_>,
    render: [u32; 2],
    jitter: [f32; 2],
) -> bool {
    let token = state::evaluating();
    let written = match depth {
        Some(depth) if token.raw => hit_chain(list, token, depth, diffuse_albedo, targets, render, jitter),
        Some(_) => Err("the evaluated frame is not raw"),
        None => Err("the evaluate has no depth"),
    };
    if let Err(why) = written {
        state::taint(Taint::Refused(why));
    }
    state::note_hit_bound(written.is_ok());
    written.is_ok()
}

/// Drops what the chain holds of the title's resources, on the teardown of ray reconstruction.
pub(crate) fn clear() {
    surfaces::clear();
    if !armed() {
        return;
    }
    poll_stamps();
    state::reset_boot_generation();
    hit::clear();
    guides::clear();
    let mut seen = seen();
    seen.rays.clear();
    seen.boot_prepass_rays = None;
    seen.boot_rays = None;
    seen.boot_views.clear();
    seen.traces.clear();
    seen.readbacks.clear();
    EVAL_RAW.store(false, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_depth_buffer_takes_the_place_of_the_oldest_unused_one() {
        use super::view_to_forget;
        assert_eq!(view_to_forget([5, 9, 7].into_iter(), 500), Ok(None));
        assert_eq!(view_to_forget([105, 90, 300, 299].into_iter(), 300), Ok(Some(1)));
        assert!(view_to_forget([299, 300, 298, 290].into_iter(), 300).is_err(), "all may be in flight");
    }

    #[test]
    fn drawn_trace_needs_both_stages() {
        for pixel in TRACE_PIXEL {
            assert!(trace_stages([TRACE_VERTEX, pixel].into_iter()));
            assert!(trace_stages([pixel, TRACE_VERTEX].into_iter()));
            assert!(!trace_stages([pixel].into_iter()));
        }
        assert!(!trace_stages([TRACE_VERTEX, state::RESOLVE].into_iter()));
    }

    #[test]
    fn secondary_viewports_do_not_match_the_primary_capture() {
        let render = [2560, 1440];
        assert!(matches_viewport(render, [0.0, 0.0, 2560.0, 1440.0]));
        assert!(!matches_viewport(render, [0.0, 4.0, 2560.0, 1440.0]));
        assert!(!matches_viewport(render, [0.0, 0.0, 1280.0, 720.0]));
        assert!(!matches_viewport(render, [0.0, 0.0, f32::NAN, 1440.0]));
    }

    #[test]
    fn delayed_stamps_keep_their_full_serial_and_stop_at_the_poll_limit() {
        use hit::Stamp::{Matched, Mismatched};
        let mut reports = [
            Ok(Some((65_539, Mismatched))), Ok(Some((65_540, Matched))),
            Err((65_541, "lost")), Ok(None), Ok(Some((65_542, Mismatched))),
        ].into_iter();
        let mut verdicts = Vec::new();
        drain_stamps(|| reports.next().unwrap(), |serial, matched, lost| verdicts.push((serial, matched, lost)));
        assert_eq!(verdicts, [(65_539, false, None), (65_540, true, None), (65_541, false, Some("lost"))]);
        let mut count = 0;
        drain_stamps(|| Err((1, "lost")), |_, _, _| count += 1);
        assert_eq!(count, STAMP_POLLS);
    }

    #[test]
    fn frame_constants_preserve_word_bits() {
        let mut bytes = [0u8; FRAME_BYTES];
        bytes[FRAME_VALUE..FRAME_VALUE + 4].copy_from_slice(&0xdead_beefu32.to_le_bytes());
        bytes[0x190..0x194].copy_from_slice(&1.5f32.to_le_bytes());
        bytes[0x90..0x94].copy_from_slice(&0.25f32.to_le_bytes());
        bytes[0x74..0x78].copy_from_slice(&9u32.to_le_bytes());
        assert_eq!(word(&bytes, FRAME_VALUE), 0xdead_beef);
        let energy::Constants::Cpu(values) = ConstantSlice::Cpu(bytes).energy([0x190, 0x90, 0x74]) else {
            panic!("CPU constants unexpectedly used GPU storage");
        };
        assert_eq!(values.map(f32::to_bits), [1.5f32.to_bits(), 0.25f32.to_bits(), 9]);
    }
}
