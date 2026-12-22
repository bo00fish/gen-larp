//! Raw reflections compute PSOs, adapted from larp-more-better 0.8.1
//! pipeline/host.rs (GPL-3.0-or-later), Beer by Foxhound/readmet3xt-lab.
use super::*;
use crate::pipeline::{blobs, dual};

impl HostPipeline {
    #[inline]
    pub(crate) fn bound_pso(&self, token: crate::rrraw::state::Token) -> &ID3D12PipelineState {
        self.sibling.as_ref().and_then(|raw| raw.bound(token)).unwrap_or(&self.pso)
    }

    pub(crate) fn prepare_raw_frame(&self) {
        let (Some(raw), Some(stage)) = (&self.sibling, self.stages.first()) else { return };
        if blobs::warming_only() { return; }
        if raw.deferred {
            raw.make(stage, &self.root, crate::rrraw::state::boot_keep());
        }
        if raw.program == crate::rrraw::state::CULL
            && let Some(keep) = crate::rrraw::state::keep_asked()
        {
            raw.make(stage, &self.root, keep);
        }
    }

    pub(crate) fn raw_executed(
        &self,
        list: &crate::host::HostList,
        program: u64,
        token: crate::rrraw::state::Token,
        boot: Option<crate::rrraw::state::BootFrame>,
        pso: usize,
    ) {
        let sibling = matches!(&self.sibling, Some(raw)
            if raw.bound(token).is_some_and(|sibling| sibling.as_raw() as usize == pso));
        if let Some(frame) = boot {
            use crate::rrraw::state::{BootNote, boot_note};
            boot_note(list, frame, BootNote::Dispatch { program, sibling });
            return;
        }
        match raw_dispatch(token, sibling) {
            RawDispatch::Sibling => crate::rrraw::state::note_bound(program, token),
            RawDispatch::Absent => raw_sibling_absent(),
            RawDispatch::Stock => {}
        }
    }

    pub(crate) fn raw_program(&self) -> Option<u64> {
        self.raw_programs().next()
    }

    pub(crate) fn raw_programs(&self) -> impl Iterator<Item = u64> + Clone + '_ {
        self.stages.iter().filter_map(|stage| u64::from_str_radix(&stage.shader.hash, 16).ok())
    }

}

const RAW_KEEP_SLOTS: usize = 4;

type RawName = Box<dyn Fn(&[u8]) -> String + Send + Sync>;

struct KeepSlot<T> {
    key: u16,
    made: std::sync::OnceLock<Option<T>>,
}

struct KeepSlots<T>([std::sync::OnceLock<KeepSlot<T>>; RAW_KEEP_SLOTS]);

impl<T> KeepSlots<T> {
    fn new() -> Self {
        Self(Default::default())
    }

    fn made(&self, key: u16) -> Option<&T> {
        self.0.iter().filter_map(std::sync::OnceLock::get).find(|slot| slot.key == key)?.made.get()?.as_ref()
    }

    fn reserve(&self, key: u16) -> Option<&KeepSlot<T>> {
        self.0
            .iter()
            .map(|slot| slot.get_or_init(|| KeepSlot { key, made: std::sync::OnceLock::new() }))
            .find(|slot| slot.key == key)
    }

    fn fill(
        &self,
        key: u16,
        make: impl FnOnce() -> Result<T, crate::rrraw::state::Refusal>,
    ) -> Option<crate::rrraw::state::SiblingResult> {
        let Some(slot) = self.reserve(key) else {
            return Some(Err(crate::rrraw::state::Refusal::NoSlot));
        };
        let mut published = None;
        slot.made.get_or_init(|| {
            let made = make();
            published = Some(made.as_ref().map(|_| ()).map_err(|refusal| *refusal));
            made.ok()
        });
        published
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RawDispatch {
    Sibling,
    Absent,
    Stock,
}

fn raw_dispatch(token: crate::rrraw::state::Token, sibling_bound: bool) -> RawDispatch {
    match (sibling_bound, token.raw) {
        (true, _) => RawDispatch::Sibling,
        (false, true) => RawDispatch::Absent,
        (false, false) => RawDispatch::Stock,
    }
}

fn raw_key(program: u64, keep: u16) -> u16 {
    if program == crate::rrraw::state::CULL { keep } else { 0 }
}

fn raw_bound_key(program: u64, token: crate::rrraw::state::Token) -> Option<u16> {
    token.raw.then(|| raw_key(program, token.knobs.keep))
}

pub(super) struct RawSibling {
    program: u64,
    device: ID3D12Device,
    name: RawName,
    made: KeepSlots<ID3D12PipelineState>,
    deferred: bool,
}

impl RawSibling {
    pub(super) fn new(program: u64, stage: &Stage, device: &ID3D12Device, root: &ID3D12RootSignature, name: RawName) -> Self {
        let deferred = blobs::warming_only();
        let sibling = Self { program, device: device.clone(), name, made: KeepSlots::new(), deferred };
        if !deferred {
            sibling.make(stage, root, crate::rrraw::state::boot_keep());
        }
        sibling
    }

    #[inline]
    fn bound(&self, token: crate::rrraw::state::Token) -> Option<&ID3D12PipelineState> {
        self.made.made(raw_bound_key(self.program, token)?)
    }

    fn make(&self, stage: &Stage, root: &ID3D12RootSignature, keep: u16) {
        let filled = self.made.fill(raw_key(self.program, keep), || rr_raw_sibling(stage, &self.device, root, &self.name, keep));
        if let Some(result) = filled {
            crate::rrraw::state::note_sibling(self.program, keep, result);
        }
    }
}

#[cold]
fn raw_sibling_absent() {
    crate::rrraw::state::taint(crate::rrraw::state::Taint::Refused(crate::rrraw::SIBLING_ABSENT));
}

fn rr_raw_sibling(
    stage: &Stage,
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    name: &dyn Fn(&[u8]) -> String,
    keep: u16,
) -> Result<ID3D12PipelineState, crate::rrraw::state::Refusal> {
    use crate::rrraw::state::Refusal;
    let hash = &stage.shader.hash;
    let stock = stage.translated();
    if stage.quad || stage.fallback || stage.lean || stock.replaced {
        return Err(Refusal::BoundOther);
    }
    if blobs::warming_only() {
        return Err(Refusal::CachedOnly);
    }
    let other_keep;
    let variant = if keep == crate::rrraw::state::boot_keep() {
        stage.shader.rr_raw_translated()
    } else {
        other_keep = stage.shader.rr_raw_translated_for(keep);
        other_keep.as_ref()
    }
    .ok_or(Refusal::NoDxil)?;
    if let Some(field) = dual::abi_difference(&stock.host, &variant.host) {
        return Err(Refusal::Abi(field));
    }
    // native_half starts with inline DXIL; finalized translations move it
    // into the shared slot. Neither case may reload the stock cache entry.
    let held = variant.dxil.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let code = held.as_deref().unwrap_or(&variant.host.dxil);
    if code.is_empty() {
        return Err(Refusal::NoDxil);
    }
    let original = stage.shader.dxil_bytes(false, false).ok_or(Refusal::NoDxil)?;
    if original.as_ref() == code {
        return Err(Refusal::SameAsStock);
    }
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        // SAFETY: root is borrowed for this synchronous creation only;
        // the descriptor wraps its COM handle in ManuallyDrop.
        pRootSignature: unsafe { std::mem::transmute_copy(root) },
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        ..Default::default()
    };
    // SAFETY: the root, shader and any cached blob outlive this call.
    match blobs::pipeline(&name(code), "compute", |attempt| unsafe {
        let desc = with_cached(&desc, attempt.cached, |d, c| d.CachedPSO = c);
        attempt.create(PipelineDesc::Compute(device, &desc))
    }) {
        Ok(pso) => {
            crate::host::name(&pso, || format!("{hash} rr raw {keep:03x}"));
            Ok(pso)
        }
        Err(error) => {
            ::tracing::warn!(%hash, keep, %error, "rr raw variant: refused, the stock program stays bound");
            Err(Refusal::PsoRefused)
        }
    }
}

#[cfg(test)]
mod rr_raw_slot_tests {
    use super::{KeepSlots, RAW_KEEP_SLOTS, RawDispatch, raw_bound_key, raw_dispatch, raw_key};
    use crate::rrraw::state::{CULL, Knobs, MATERIAL, OPAQUE, Refusal, Token, WATER, WATER_SSR};

    fn token(raw: bool, keep: u16) -> Token {
        Token { title_frame: 7, serial: 3, raw, issued: true, knobs: Knobs { keep, ..Knobs::BOOT } }
    }

    #[test]
    fn rr_raw_only_the_cull_is_keyed_by_the_keep_mask() {
        assert_eq!(raw_key(CULL, 0x444), 0x444);
        assert_eq!(raw_key(CULL, 0x244), 0x244);
        for program in [OPAQUE, WATER, WATER_SSR, MATERIAL] {
            assert_eq!(raw_key(program, 0x444), raw_key(program, 0x244), "{program:016x}");
        }
    }

    #[test]
    fn rr_raw_stock_token_selects_no_sibling() {
        for program in [OPAQUE, WATER, WATER_SSR, CULL, MATERIAL] {
            assert_eq!(raw_bound_key(program, Token::STOCK), None, "{program:016x}");
            assert_eq!(raw_bound_key(program, token(false, 0x244)), None, "{program:016x}");
            assert_eq!(raw_bound_key(program, token(true, 0x244)), Some(raw_key(program, 0x244)), "{program:016x}");
        }
    }

    #[test]
    fn rr_raw_keep_slots_hold_one_program_per_mask_and_make_each_once() {
        let slots = KeepSlots::<u32>::new();
        assert_eq!(slots.made(0x444), None);
        assert_eq!(slots.fill(0x444, || Ok(1)), Some(Ok(())));
        assert_eq!(slots.fill(0x244, || Ok(2)), Some(Ok(())));
        assert_eq!(slots.made(0x444), Some(&1));
        assert_eq!(slots.made(0x244), Some(&2));
        assert_eq!(slots.made(0x144), None);
        assert_eq!(slots.fill(0x444, || panic!("a mask that has its program is not made again")), None);
        assert_eq!(slots.made(0x444), Some(&1));
    }

    #[test]
    fn rr_raw_refused_mask_stays_refused_and_binds_nothing() {
        let slots = KeepSlots::<u32>::new();
        assert_eq!(slots.fill(0x744, || Err(Refusal::Abi("user_data"))), Some(Err(Refusal::Abi("user_data"))));
        assert_eq!(slots.made(0x744), None);
        assert_eq!(slots.fill(0x744, || panic!("a refused mask is not tried again")), None);
        assert_eq!(slots.fill(0x444, || Ok(1)), Some(Ok(())));
        assert_eq!(slots.made(0x444), Some(&1));
    }

    #[test]
    fn rr_raw_keep_slot_is_reserved_before_its_program_is_made_and_only_the_maker_reports() {
        let slots = std::sync::Arc::new(KeepSlots::<u32>::new());
        let (entered, has_entered) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let first = {
            let slots = slots.clone();
            std::thread::spawn(move || {
                slots.fill(0x244, || {
                    entered.send(()).unwrap();
                    released.recv().unwrap();
                    Ok(1)
                })
            })
        };
        has_entered.recv().unwrap();
        assert_eq!(slots.made(0x244), None, "a reserved mask binds nothing until its program is published");
        assert_eq!(slots.fill(0x444, || Ok(2)), Some(Ok(())), "another mask takes the next slot meanwhile");
        let (started, has_started) = std::sync::mpsc::channel();
        let second = {
            let slots = slots.clone();
            std::thread::spawn(move || {
                started.send(()).unwrap();
                slots.fill(0x244, || panic!("a reserved mask is not made a second time"))
            })
        };
        has_started.recv().unwrap();
        release.send(()).unwrap();
        assert_eq!(first.join().unwrap(), Some(Ok(())), "the maker reports what it published");
        assert_eq!(second.join().unwrap(), None, "the caller that found the mask reserved reports nothing");
        assert_eq!((slots.made(0x244), slots.made(0x444)), (Some(&1), Some(&2)));
    }

    #[test]
    fn rr_raw_dispatch_under_a_raw_token_without_a_published_sibling_is_absent() {
        let raw = token(true, 0x244);
        let bound = |slots: &KeepSlots<u32>, token: Token| {
            raw_dispatch(token, raw_bound_key(CULL, token).and_then(|key| slots.made(key)).is_some())
        };
        let slots = KeepSlots::<u32>::new();
        assert_eq!(bound(&slots, raw), RawDispatch::Absent, "a mask nobody made");
        assert_eq!(slots.fill(0x244, || Err(Refusal::PsoRefused)), Some(Err(Refusal::PsoRefused)));
        assert_eq!(bound(&slots, raw), RawDispatch::Absent, "a refused mask");
        let full = KeepSlots::<u32>::new();
        for mask in 0..RAW_KEEP_SLOTS as u16 {
            full.fill(mask, || Ok(0));
        }
        assert_eq!(full.fill(0x244, || Ok(1)), Some(Err(Refusal::NoSlot)));
        assert_eq!(bound(&full, raw), RawDispatch::Absent, "a mask past the last slot");
        let made = KeepSlots::<u32>::new();
        made.fill(0x244, || Ok(1));
        assert_eq!(bound(&made, raw), RawDispatch::Sibling, "the control: a published mask binds");
        assert_eq!(bound(&made, token(false, 0x244)), RawDispatch::Stock, "a stock token is not absent and binds no sibling");
        assert_eq!(bound(&made, Token::STOCK), RawDispatch::Stock);
    }

    #[test]
    fn rr_raw_mask_past_the_last_slot_is_refused_without_being_made() {
        let slots = KeepSlots::<u32>::new();
        for mask in 0..RAW_KEEP_SLOTS as u16 {
            assert_eq!(slots.fill(mask, || Ok(u32::from(mask))), Some(Ok(())));
        }
        assert_eq!(slots.fill(0x444, || panic!("no slot is left to hold it")), Some(Err(Refusal::NoSlot)));
        assert_eq!(slots.made(0x444), None);
        assert_eq!(slots.made(1), Some(&1));
    }
}
