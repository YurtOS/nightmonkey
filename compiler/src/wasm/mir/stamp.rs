//! Class words: the allocation-time word a `new` seeds, the bits a
//! constructor's exit stamp keeps, and the restamp arguments of an init
//! delegate. One rule for the MIR and baseline tiers: an object built,
//! stamped or restamped in baseline (after an exit, say) must carry the
//! word MIR's would.

use super::abi::*;
use crate::ids::{NameId, ScriptId, Site};
use crate::wasm::translate::{StampCtorIn, TranslateCtx};

/// The early key of layout `layout_id`: what a class word carries in its
/// 12-bit key field (`EARLY_KEY_SHIFT`, `EARLY_KEY_MAX`) while an object is
/// under construction for that layout. `None` for an id whose key does not
/// fit the field. The only conversion from a layout id to an early key: a
/// caller that gets `None` produces no keyed word, no keyed stamp arm, no
/// `guard.ctor`, no hint and no constructing type for the id (D10).
pub fn early_key(layout_id: u32) -> Option<u32> {
    (layout_id < EARLY_KEY_MAX).then(|| layout_id + 1)
}

/// Whether some id in `0..layouts` has no early key.
pub(crate) fn outgrows_early_keys(layouts: u32) -> bool {
    layouts
        .checked_sub(1)
        .is_some_and(|last| early_key(last).is_none())
}

/// Whether row `a` is a prefix of row `b`. Not strict: a row is its own
/// prefix, and the empty row is a prefix of every row. The compiler's one
/// prefix relation over layout rows (D5); `LayoutRowIsPrefix`
/// (runtime/NightLayoutTable.h) is the same definition over wire values.
pub fn row_is_prefix(a: &[NameId], b: &[NameId]) -> bool {
    a.len() <= b.len() && b[..a.len()] == *a
}

/// Whether a stamp of `row` is allowed only on a word that is constructing
/// with the row's own early key (D9): the row has a private id. Only under
/// its own key was every add that kept SLOTS checked against this row, so
/// nothing else proves that its opaque slots hold private names. The
/// compiler's side of `NightRowStampAllowed` (runtime/NightLayoutTable.h):
/// such a row's first stamp has the exact arm only (`ctor.publish`), and
/// no restamp to it is emitted (`restamp_args`), in either tier.
pub fn own_key_only(names: &crate::ids::Names, row: &[NameId]) -> bool {
    row.iter().any(|&n| names.is_private(n))
}

/// The construct-time allocation word for a resolved `new` site:
/// sentinel + early key + all three validity bits seeded optimistically
/// -- construction's checked stores maintain them and the ctor-exit stamp
/// carries forward whichever survived. A layout with no early key gets
/// the keyless word, SLOTS still seeded (see the no-key case of
/// `construct_alloc_word`).
/// `keep_shallow`/`keep_ranges`: seed SHALLOW/RANGES only when the
/// resolved layout has masked fields / range claims -- a vacuous bit
/// protects nothing and turns every engine-path non-number store into a
/// demote-and-epoch-bump (see the exit stamp's matching gate).
fn early_stamp_word(layout_id: u32, keep_shallow: bool, keep_ranges: bool) -> u32 {
    let validity = CLASS_WORD_SLOTS
        | if keep_shallow { CLASS_WORD_SHALLOW } else { 0 }
        | if keep_ranges { CLASS_WORD_RANGES } else { 0 };
    CLASS_WORD_SENTINEL | validity | early_key(layout_id).map_or(0, |k| k << EARLY_KEY_SHIFT)
}

/// The ctor full-layout slot count for a `new` at `site` whose likely
/// callee is `mono`, or `NO_NSLOTS` (shared with the baseline tier).
pub(crate) fn construct_nslots(ctx: &TranslateCtx<'_>, mono: Option<ScriptId>, site: Site) -> u32 {
    if let Some(f) = mono {
        if let Some(&n) = ctx.ctor_nslots_in.get(&f) {
            return n;
        }
    }
    if let Some(si) = ctx.construct_sites_in.get(&site) {
        return u32::try_from(si.fields.len()).unwrap().min(16);
    }
    NO_NSLOTS
}

/// The allocation-time class word for a `new` at `site` whose likely
/// callee is `mono` (shared with the baseline tier).
pub(crate) fn construct_alloc_word(
    ctx: &TranslateCtx<'_>,
    mono: Option<ScriptId>,
    site: Site,
) -> u32 {
    let word_of = |si: &StampCtorIn| {
        early_stamp_word(
            si.layout_id,
            si.masks.iter().any(|m| !m.is_none()),
            si.ranges.iter().any(Option::is_some),
        )
    };
    if let Some(f) = mono {
        if let Some(si) = ctx.stamp_ctors_in.get(&f) {
            return word_of(si);
        }
    }
    if let Some(si) = ctx.construct_sites_in.get(&site) {
        return word_of(si);
    }
    // No key: SLOTS still seeds -- the delegate flows' static add
    // checks maintain it (positions are absolute, so an inconsistent
    // flow self-detects by position mismatch), and every unchecked
    // add path clears it conservatively (engine keyless clear; the
    // compiled runtime form's keyless arm).
    CLASS_WORD_SENTINEL | CLASS_WORD_SHALLOW | CLASS_WORD_SLOTS | CLASS_WORD_RANGES
}

/// TYPES (the SHALLOW bit) where layout `k` predicts a type for any field
/// (`layout_field_types_in`, docs/MIR.md §4.6): what the MIR and baseline
/// tiers' allocations seed and their stamps keep. One rule for both tiers:
/// an object built, stamped or restamped in baseline (after an exit, say)
/// must carry the bit as MIR's would.
pub(crate) fn layout_types_bit(ctx: &TranslateCtx<'_>, k: u32) -> u32 {
    let typed = ctx
        .layout_field_types_in
        .get(&crate::ids::LayoutKey::new(k).stamp())
        .is_some_and(|m| m.values().any(|c| !c.is_none()));
    if typed {
        CLASS_WORD_SHALLOW
    } else {
        0
    }
}

/// Every class whose layout types field `name` (a class word's identity,
/// layout key + 1), with its claim for it, by identity: what a store of
/// the field checks its value against to keep TYPES (the MIR tier's
/// `field_types`, the baseline tier's vouched stores).
pub(crate) fn field_classes(
    ctx: &TranslateCtx<'_>,
    name: crate::ids::NameId,
) -> Vec<(u32, crate::facts::Claim)> {
    let mut v: Vec<(u32, crate::facts::Claim)> = ctx
        .layout_field_types_in
        .iter()
        .filter_map(|(k, row)| {
            let c = *row.get(&name).filter(|c| !c.is_none())?;
            Some((k.get(), c))
        })
        .collect();
    v.sort_by_key(|e| e.0);
    v
}

/// The most classes a store checks its value against by the object's
/// identity (`field_classes`) before it settles for no check.
pub(crate) const MAX_STORE_CLASSES: usize = 8;

/// `construct_alloc_word` for the MIR and baseline tiers: TYPES seeded for
/// a layout that predicts field types (`layout_types_bit`).
pub(crate) fn typed_alloc_word(ctx: &TranslateCtx<'_>, mono: Option<ScriptId>, site: Site) -> u32 {
    let w = construct_alloc_word(ctx, mono, site);
    let si = mono
        .and_then(|f| ctx.stamp_ctors_in.get(&f))
        .or_else(|| ctx.construct_sites_in.get(&site));
    match si {
        Some(si) if w & CLASS_WORD_SENTINEL != 0 => w | layout_types_bit(ctx, si.layout_id),
        _ => w,
    }
}

/// `ctor_stamp_keep_bits` for the MIR and baseline tiers (TYPES kept by
/// `layout_types_bit`).
pub(crate) fn typed_keep_bits(ctx: &TranslateCtx<'_>, si: &StampCtorIn) -> u32 {
    ctor_stamp_keep_bits(si) | layout_types_bit(ctx, si.layout_id)
}

/// `restamp_args` for the MIR and baseline tiers (TYPES kept by
/// `layout_types_bit`).
pub(crate) fn typed_restamp_args(ctx: &TranslateCtx<'_>, si: &StampCtorIn) -> Option<[u32; 7]> {
    let mut r = restamp_args(si)?;
    r[2] |= layout_types_bit(ctx, si.layout_id);
    Some(r)
}

/// The validity bits a ctor-exit stamp of `si` carries forward: SLOTS,
/// plus SHALLOW/RANGES only when the layout has masked fields / range
/// claims (see `emit_class_idx_stamp_impl`). And CLOSED where the layout
/// may be, not as a bit to keep (under the sentinel it is a key bit) but
/// to say the stamp sets it where the object holds exactly its row.
pub(crate) fn ctor_stamp_keep_bits(si: &StampCtorIn) -> u32 {
    let closed = if si.closable { CLASS_WORD_CLOSED } else { 0 };
    closed
        | CLASS_WORD_SLOTS
        | if si.masks.iter().any(|m| !m.is_none()) {
            CLASS_WORD_SHALLOW
        } else {
            0
        }
        | if si.ranges.iter().any(Option::is_some) {
            CLASS_WORD_RANGES
        } else {
            0
        }
}

/// The arguments after `this` of `night_runtime_ctor_restamp` for init
/// delegate `si`: layout, field count, kept bits, then up to four prefix
/// layout ids + 1 (0: none). `None` for a delegate with more prefixes
/// (it is then not restamped, which costs typed accesses only), and for
/// an `own_key_only` target: a restamp is what a prefix-keyed, keyless or
/// stamped word takes, and none of those may take that row (D9).
pub(crate) fn restamp_args(si: &StampCtorIn) -> Option<[u32; 7]> {
    if si.own_key_only || si.prefix_keys.len() > 4 {
        return None;
    }
    let mut a = [
        si.layout_id,
        u32::try_from(si.fields.len()).unwrap(),
        ctor_stamp_keep_bits(si),
        0,
        0,
        0,
        0,
    ];
    for (i, &p) in si.prefix_keys.iter().enumerate() {
        a[3 + i] = p + 1;
    }
    Some(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_key_boundaries() {
        assert_eq!(early_key(0), Some(1));
        assert_eq!(early_key(0x0FFE), Some(0x0FFF));
        assert_eq!(early_key(0x0FFF), None);
        // Compared before the addition: no overflow.
        assert_eq!(early_key(u32::MAX), None);
        for k in [0x1000, 0x2000, 0x2001, 0x4000, 0x4001] {
            assert_eq!(early_key(k - 1), None, "k={k:#x}");
        }
        for id in 0x0FFF..=0x7FFE {
            assert_eq!(early_key(id), None, "id={id:#x}");
        }
        for id in 0..0x0FFF {
            assert_eq!(early_key(id), Some(id + 1), "id={id:#x}");
        }
    }

    /// The first layout without an early key is the 4,096th (id 4,095).
    #[test]
    fn early_keys_run_out_at_the_4096th_layout() {
        let cases = [
            (0, false),
            (1, false),
            (4_094, false),
            (4_095, false),
            (4_096, true),
            (4_097, true),
            (0x7FFE, true),
        ];
        let mut failures = vec![];
        for (layouts, want) in cases {
            if outgrows_early_keys(layouts) != want {
                failures.push(format!("outgrows_early_keys({layouts}) is not {want}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    fn row(ids: &[u32]) -> Vec<NameId> {
        ids.iter().map(|&i| NameId(i)).collect()
    }

    /// The prefix relation is not strict, and compares ids, not lengths.
    #[test]
    fn row_is_prefix_is_not_strict() {
        let (e, a, ab, abc, ax) = (
            row(&[]),
            row(&[1]),
            row(&[1, 2]),
            row(&[1, 2, 3]),
            row(&[1, 9]),
        );
        // (a, b, is `a` a prefix of `b`)
        let cases = [
            (&ab, &ab, true),
            (&e, &e, true),
            (&e, &abc, true),
            (&a, &abc, true),
            (&ab, &abc, true),
            (&abc, &ab, false),
            (&a, &e, false),
            (&ax, &abc, false),
            (&ab, &ax, false),
        ];
        let mut failures = vec![];
        for (a, b, want) in cases {
            if row_is_prefix(a, b) != want {
                failures.push(format!("row_is_prefix({a:?}, {b:?}) is not {want}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn own_key_only_is_a_row_with_a_private_id() {
        let mut names = crate::ids::Names::default();
        let (a, p) = (names.intern_str("a"), names.intern_private(7, 2));
        assert!(!own_key_only(&names, &[]));
        assert!(!own_key_only(&names, &[a]));
        assert!(own_key_only(&names, &[p]));
        assert!(own_key_only(&names, &[a, p]));
        assert!(own_key_only(&names, &[p, a]));
    }

    /// A `StampCtorIn` for layout 5 with two named fields and one prefix
    /// layout (3).
    fn test_stamp_in() -> StampCtorIn {
        StampCtorIn {
            cell_addr: 0,
            layout_id: 5,
            fields: row(&[1, 2]),
            masks: vec![crate::facts::Claim::NONE; 2],
            ranges: vec![None; 2],
            prefix_keys: vec![3],
            ext_bound: 0,
            closable: false,
            own_key_only: false,
        }
    }

    /// No restamp to an own-key-only target, with or without prefix keys.
    #[test]
    fn no_restamp_to_an_own_key_only_target() {
        let mut si = test_stamp_in();
        assert!(restamp_args(&si).is_some());
        si.own_key_only = true;
        assert!(restamp_args(&si).is_none());
        si.prefix_keys.clear();
        assert!(restamp_args(&si).is_none());
    }
}
