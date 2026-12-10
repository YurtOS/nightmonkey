//! Module-level tables: what ops reference by id rather than carry inline
//! (MIR.md §1). The builder fills these from `LikelyFacts` and the
//! snapshot; after that, nothing downstream of the MIR reads the facts.

use std::collections::BTreeMap;

use crate::ids::{EnvSlot, JsString, LayoutKey, RegionRoot, ScriptId};
use crate::mir::entity::{AtomId, BindingId, EntityVec, FuseId, NativeId, RegionId, SnapObj};
use crate::mir::func::Func;
use crate::mir::types::{FieldSet, KeyRange, ObjKind, Type};
use crate::opsem::TaKind;

/// One predicted field of a layout: its name and the type its `TYPES`
/// bit guarantees (a `Val` type) when a load finds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldDef {
    pub name: AtomId,
    pub claim: Type,
}

/// A predicted instance layout. Field `i` is fixed slot `i`; a `None`
/// is a slot the module does not describe (`hole` in the text format),
/// or, with bit `i` of `opaque`, an opaque one (`priv`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Layout {
    pub fields: Vec<Option<FieldDef>>,
    /// The opaque positions: slot `i` holds a property keyed by some
    /// private name. Occupancy, never identity: such a slot has no
    /// `FieldDef`, so no by-name op can reach it.
    pub opaque: FieldSet,
    /// Typed fields with no slot prediction (`named` in the text format):
    /// a `TYPES` claim by name, whose accesses find the slot by IC.
    pub named: Vec<FieldDef>,
    /// For array layouts: the class region the stamp proves, which names
    /// the `Elements`/`ArrayLength` alias regions of its accesses.
    pub elements: Option<RegionRoot>,
    /// Whether its stamp may be CLOSED (`closed_layouts`): publishing an
    /// object of exactly its row then makes it so.
    pub closed: bool,
}

impl Layout {
    /// Describe slot `slot` as the named field `def`. `false` (no slot's
    /// description changes; `fields` may grow by holes up to `slot`) where
    /// the slot is opaque or holds another definition. With
    /// `define_opaque`, the one rule for what two descriptions of a slot
    /// agree on: named with named iff equal, opaque with opaque, never
    /// named with opaque.
    pub fn define_field(&mut self, slot: usize, def: FieldDef) -> bool {
        if self.fields.len() <= slot {
            self.fields.resize(slot + 1, None);
        }
        if self.is_opaque(slot) {
            return false;
        }
        match &self.fields[slot] {
            None => self.fields[slot] = Some(def),
            Some(f) => return *f == def,
        }
        true
    }

    /// Describe slot `slot` as opaque. `false` (no slot's description
    /// changes) where it holds a named field, or is past the entries a
    /// constructor's row can have (`LAY_CAP`): only such a row has a
    /// private name.
    pub fn define_opaque(&mut self, slot: usize) -> bool {
        if slot >= crate::constants::LAY_CAP {
            return false;
        }
        if self.fields.len() <= slot {
            self.fields.resize(slot + 1, None);
        }
        if self.fields[slot].is_some() {
            return false;
        }
        self.opaque = self.opaque.with(slot as u32);
        true
    }

    pub fn is_opaque(&self, slot: usize) -> bool {
        u32::try_from(slot).is_ok_and(|i| self.opaque.contains(i))
    }

    pub fn named_field(&self, name: AtomId) -> Option<&FieldDef> {
        self.named.iter().find(|f| f.name == name)
    }

    pub fn field(&self, name: AtomId) -> Option<(usize, &FieldDef)> {
        self.fields
            .iter()
            .enumerate()
            .find_map(|(i, f)| f.as_ref().filter(|f| f.name == name).map(|f| (i, f)))
    }
}

/// A snapshot object referenced by identity. Only its immutable
/// components are recorded: its layout is heap state, and a `const.obj`
/// type never claims it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SnapObjDef {
    pub kind: ObjKind,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FuseDef {
    pub name: String,
    /// The fuse word's address (armed while it reads 1); 0 in a module
    /// with no runtime behind it.
    pub addr: u32,
}

/// A global binding, with the type its fast-path load may assume.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BindingDef {
    pub name: AtomId,
    pub claim: Type,
    /// The runtime's binding row (its syntactic global id, `syn_gnames`).
    pub slot: u32,
    /// The script whose function the analysis predicts the binding holds
    /// (`gname_fns`): `check.binding.fn` tests that it does, and a read
    /// under that check is the function, typed.
    pub pred: Option<ScriptId>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NativeDef {
    pub name: String,
}

/// An alias region (§6). `None` in a key/root position is the partial
/// wildcard (`Field(*, name)`, `Elements(*)`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Region {
    Field {
        name: AtomId,
        keys: Option<KeyRange>,
    },
    Elements(Option<RegionRoot>),
    ArrayLength(Option<RegionRoot>),
    TypedArrayData(TaKind),
    TypedArrayLength,
    Global(BindingId),
    Env(EnvSlot),
    /// The frame's current environment (its env slot). Only this frame's
    /// scope ops (`env.set`, `env.pop`) write it: code the frame calls
    /// runs in frames of its own, so `Unknown` does not cover it.
    FrameEnv,
    /// The frame's local slots, as baseline's frame holds them (`FrameStore`).
    /// Only this frame's assignments write them, and the collector reads them
    /// as roots wherever it can run: code the frame calls runs in frames of
    /// its own, so `Unknown` does not cover them, and an assignment is never
    /// code motion's to move, merge or drop.
    FrameSlots,
    /// Every region.
    Unknown,
}

impl Region {
    /// May an access to `self` touch the same memory as one to `o`?
    pub fn overlaps(&self, o: &Region) -> bool {
        use Region::*;
        match (self, o) {
            (Unknown, FrameEnv | FrameSlots) | (FrameEnv | FrameSlots, Unknown) => false,
            (Unknown, _) | (_, Unknown) => true,
            (Field { name: a, keys: ka }, Field { name: b, keys: kb }) => {
                a == b
                    && match (ka, kb) {
                        (Some(x), Some(y)) => x.overlaps(y),
                        _ => true,
                    }
            }
            (Elements(a), Elements(b)) | (ArrayLength(a), ArrayLength(b)) => {
                a.is_none() || b.is_none() || a == b
            }
            (a, b) => a == b,
        }
    }
}

/// The tables, plus the functions that reference them.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Module {
    pub atoms: EntityVec<AtomId, JsString>,
    pub layouts: BTreeMap<LayoutKey, Layout>,
    pub snap_objs: EntityVec<SnapObj, SnapObjDef>,
    pub fuses: EntityVec<FuseId, FuseDef>,
    pub bindings: EntityVec<BindingId, BindingDef>,
    pub natives: EntityVec<NativeId, NativeDef>,
    pub regions: EntityVec<RegionId, Region>,
    pub funcs: Vec<Func>,
    /// The runtime `JSScript*` of each script a `guard.script` names
    /// (§5.5). Not printed: a module parsed from text has none.
    pub script_addrs: BTreeMap<crate::ids::ScriptId, u32>,
    /// Restamp descriptors `restamp` ops index: the runtime helper's
    /// arguments (`stamp::restamp_args`: layout, field count, kept bits,
    /// prefix keys + 1). Printed with each `restamp` that indexes it, and
    /// read back by the parser.
    pub restamps: Vec<[u32; 7]>,
    /// The least stamp idx an array allocation carries (array keys grow
    /// down from the top of the key space, layout keys up from 1); `None`
    /// if none does. An element store's claim duty is to arrays: on any
    /// other object TYPES is its fields' claim. Not printed.
    pub array_key_min: Option<u32>,
}

impl Module {
    pub fn intern_atom(&mut self, s: &[u16]) -> AtomId {
        if let Some((id, _)) = self.atoms.iter().find(|(_, a)| a.chars() == s) {
            return id;
        }
        self.atoms.push(JsString::from_chars(s.to_vec()))
    }

    pub fn intern_region(&mut self, r: Region) -> RegionId {
        if let Some((id, _)) = self.regions.iter().find(|(_, x)| **x == r) {
            return id;
        }
        self.regions.push(r)
    }

    pub fn func(&self, script: crate::ids::ScriptId) -> Option<&Func> {
        self.funcs.iter().find(|f| f.script == script)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_overlap() {
        let x = AtomId::from_u32(0);
        let y = AtomId::from_u32(1);
        let k = |lo, hi| {
            Some(KeyRange {
                lo: LayoutKey::new(lo),
                hi: LayoutKey::new(hi),
            })
        };
        let f = |name, keys| Region::Field { name, keys };
        assert!(f(x, k(1, 3)).overlaps(&f(x, k(3, 4))));
        assert!(!f(x, k(1, 2)).overlaps(&f(x, k(3, 4))));
        assert!(!f(x, k(1, 3)).overlaps(&f(y, k(1, 3))));
        assert!(f(x, None).overlaps(&f(x, k(9, 9))));
        assert!(!f(x, None).overlaps(&f(y, None)));
        assert!(!f(x, None).overlaps(&Region::Elements(None)));
        let r = |n| Region::Elements(Some(RegionRoot::new(n)));
        assert!(!r(1).overlaps(&r(2)));
        assert!(Region::Elements(None).overlaps(&r(2)));
        assert!(!Region::Elements(None).overlaps(&Region::ArrayLength(None)));
        assert!(Region::Unknown.overlaps(&Region::Env(EnvSlot::new(0))));
        // Only the frame's own scope ops write its env slot.
        assert!(!Region::Unknown.overlaps(&Region::FrameEnv));
        assert!(Region::FrameEnv.overlaps(&Region::FrameEnv));
        assert!(!Region::Unknown.overlaps(&Region::FrameSlots));
        assert!(Region::FrameSlots.overlaps(&Region::FrameSlots));
        assert!(!Region::FrameSlots.overlaps(&Region::FrameEnv));
    }

    /// What two descriptions of one slot agree on: named with named iff
    /// equal, opaque with opaque, never named with opaque; a hole takes
    /// either.
    #[test]
    fn layout_slot_rule() {
        let def = |a: u32, claim: Type| FieldDef {
            name: AtomId::from_u32(a),
            claim,
        };
        let x = || def(0, Type::VAL_TOP);
        let mut failures = vec![];
        let mut check = |ok: bool, what: &str| {
            if !ok {
                failures.push(what.to_string());
            }
        };
        let mut l = Layout::default();
        check(l.define_opaque(1), "opaque refused on an undescribed slot");
        check(
            l.fields == vec![None, None],
            "an opaque slot has a FieldDef, or no slot",
        );
        check(
            l.is_opaque(1) && !l.is_opaque(0),
            "the opaque bit is not exactly slot 1's",
        );
        check(l.define_opaque(1), "opaque refused on an opaque slot");
        check(
            !l.define_field(1, x()),
            "a named field accepted on an opaque slot",
        );
        check(
            l.fields[1].is_none() && l.is_opaque(1),
            "the refused field changed the slot",
        );
        check(l.define_field(0, x()), "a named field refused on a hole");
        check(l.define_field(0, x()), "the same named field refused");
        check(
            !l.define_field(0, def(1, Type::VAL_TOP)),
            "another name accepted",
        );
        check(
            !l.define_field(0, def(0, Type::OBJ_TOP)),
            "another claim accepted",
        );
        check(!l.define_opaque(0), "opaque accepted on a named slot");
        check(
            l.fields[0] == Some(x()) && !l.is_opaque(0),
            "the refused opaque changed the slot",
        );
        check(l.define_field(3, x()), "a named field refused past the end");
        check(
            l.fields.len() == 4 && l.fields[2].is_none() && !l.is_opaque(2),
            "slot 2 is not a hole",
        );
        // A constructor's row has at most LAY_CAP (16) entries.
        check(l.define_opaque(15), "opaque refused at slot 15");
        check(!l.define_opaque(16), "opaque accepted at slot 16");
        check(
            l.fields.len() == 16 && !l.is_opaque(16) && !l.is_opaque(40),
            "the refused slot 16 exists, or a slot past 15 reads as opaque",
        );
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
