//! ABI comparison of two host shaders of the same program (Beer RR: the raw
//! variant against the stock translation): the fields that decide how a
//! pipeline binds it.
//!
//! Ported from larp-more-better v0.8.1 `pipeline/dual.rs` (GPL-3.0-or-later),
//! reduced to the `HostShader` fields Vodka has (no `global_sampler_regs`,
//! `flat_tables`, `promo_cbvs` or `static_views`).

type AbiField =
    (&'static str, fn(&larp_shader::emit::HostShader, &larp_shader::emit::HostShader) -> bool);

const ABI_FIELDS: &[AbiField] = &[
    ("stage", |a, b| a.stage == b.stage),
    ("user_data", |a, b| a.user_data == b.user_data),
    ("samplers", |a, b| a.samplers == b.samplers),
    ("static_samplers", |a, b| a.static_samplers == b.static_samplers),
    ("root_cbvs", |a, b| a.root_cbvs == b.root_cbvs),
    ("root_srvs", |a, b| a.root_srvs == b.root_srvs),
    ("root_uavs", |a, b| a.root_uavs == b.root_uavs),
    ("root_indexed_views", |a, b| a.root_indexed_views == b.root_indexed_views),
    ("half_views", |a, b| a.half_views == b.half_views),
    ("slot_views", |a, b| a.slot_views == b.slot_views),
    ("promoted_cbvs", |a, b| a.promoted_cbvs == b.promoted_cbvs),
    ("promoted_srvs", |a, b| a.promoted_srvs == b.promoted_srvs),
    ("promoted_table_srvs", |a, b| a.promoted_table_srvs == b.promoted_table_srvs),
    ("promoted_bundle", |a, b| a.promoted_bundle == b.promoted_bundle),
    ("promoted_samplers", |a, b| a.promoted_samplers == b.promoted_samplers),
    ("promoted_table_uavs", |a, b| a.promoted_table_uavs == b.promoted_table_uavs),
    ("raw_uav_shift_base", |a, b| a.raw_uav_shift_base == b.raw_uav_shift_base),
    ("packed_shifts", |a, b| a.packed_shifts == b.packed_shifts),
    ("constant_reads", |a, b| a.constant_reads == b.constant_reads),
    ("lds_meetings", |a, b| a.lds_meetings == b.lds_meetings),
];

/// The first ABI field two host shaders of one program differ in, if any.
pub(super) fn abi_difference(
    a: &larp_shader::emit::HostShader,
    b: &larp_shader::emit::HostShader,
) -> Option<&'static str> {
    ABI_FIELDS.iter().find(|(_, same)| !same(a, b)).map(|(name, _)| *name)
}
