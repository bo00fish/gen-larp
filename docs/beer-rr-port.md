# Beer RR (raw reflections): port from larp-more-better v0.8.1

## Summary

Beer RR replaces the stock reflection resolve with a raw reflection chain: the
five reflection programs are translated into raw variants, dispatched as
sibling compute pipelines, and their trace, hit distance, energy and
water/glass layers feed DLSS Ray Reconstruction directly.

This branch ports the chain from **larp-more-better (LMB) v0.8.1** onto Vodka
v0.8.1, and it has been run in game: arming, raw shader variants, sibling PSOs,
the draw token and dispatch, the deferred evaluate tail, surface captures and
the DLSS evaluate route.

## Credit and license

Full credit for the raw reflection design and implementation goes to the
larp-more-better project and the people behind Beer:

- **larp-more-better (LMB) v0.8.1** - GPL-3.0-or-later - source of the ported
  raw chain (`rrraw`, `rrhit`, `rrdecode`, guides, raw shader lowering, deferred
  evaluate).
- **Beer**, by **Foxhound / readmet3xt-lab** - the raw reflection concept the
  Beer mode is named for.
- **rickestricker/larp** - the lineage LMB derives from.

Every ported file keeps its upstream notice ("Adapted from larp-more-better
v0.8.1, GPL-3.0-or-later; Beer by Foxhound"). This is a GPL-3.0-or-later
derivative work and is not relicensed.

## Shape of the port

- `larp-shader`: the raw program table (`by_hash/rr_raw.rs`), the lowering
  hooks (`emit/lower/rr_raw.rs`) and the `RrRaw` translation variant, which is
  part of the shader-cache key.
- `larp-gpu/rrraw`: the chain aggregator plus `hit`, `energy`, `distance`,
  `layers`, `indirect`, `guides` (water, glass, surfaces) and the `state`
  machine (tokens, Beer frames, ledger, stamps).
- `larp-gpu/rrhit.rs`, `rrdecode.rs`: trace camera and the guide decode pass.
- `larp-gpu/pipeline*`: keep-sensitive raw sibling PSOs and ABI comparison
  against the stock translation.
- `larp-gpu/draw.rs`: raw binding token, safe descriptor reads, dispatch hooks.
- `larp-gpu/dlss.rs`: the evaluate integration (raw guides, hit chain, camera
  matrices, raw-eval bookkeeping).
- `larp-gpu/list/thin.rs`: deferred `RR_EVALUATE` tails, surface capture
  context, publishing and prefix layouts.
- `larp-hle/rrtitle.rs`: boot-site verification and arming.

## Findings worth carrying into any port

1. **The deferred tail must be released before the submission drain.** It runs
   after its producer lists are published; otherwise evaluates request
   render-sequence keys while producers publish submitted-sequence keys (ring
   misses every frame, no recorded guides).
2. **`hand_over` must not hand over a deferred tail.** Keep the tail in the
   front until release, or workers translate it early.
3. **Publish producers after the last tail.** A batch without an evaluate still
   feeds a later submission.
4. **A shader-replaced program refuses its raw sibling** (`bound_other`). The
   material mask program was replaced by Vodka; its replacement has to be
   disabled in the raw profile for the fifth sibling to bind.
5. **Owners are optional.** Their layout is often unprovable (pooled alias or an
   explicit discard); dropping them is safe and the water/glass layers still
   record.
6. **Boot evaluates are their own route.** `begin_eval` is stock in boot mode;
   take the boot frame independently and decode guides with the raw decoder.
7. **The jitter the raw chain sees is pre-negation** (and sanitized); NGX gets
   the signed copy.
8. **A failed raw hit is not bound.** Binding the stale texture feeds NGX
   garbage.
9. **The first frames fall back to SR** while the decode pass compiles; that is
   expected, not a failure.
10. **Boot-frame reports belong at the submission fence**, even when the
    evaluate failed.

## Evidence

- `larp-gpu` 2027 passed, `larp-hle` 572, `larp-shader` 304, zero failures
  (60/6/7 ignored). The eight WARP `rt::prebuilt_tests` are parallel-flaky and
  pass in isolation.
- In session: armed with 5/5 raw siblings and 4/4 host PSOs;
  `LARP_RR_RAW_STAMP_VERDICT` matched/raw/energy/layers/hit/reconstructed over
  thousands of frames; water and glass guides recorded at about 97% with zero
  ring misses.

## Remaining work

- Owners mask: layout unprovable in Vodka, dropped safely.
- `rr_broken` is still a stub in the packed-RR integration.
- Some LMB baseline details (camera carry, reset composition) are documented
  gaps.

Related: #5090 (draft rc.4 reference port).
