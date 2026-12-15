# Fast private-field define on the constructor path: slices 2 and 3 of #53

Date: 2026-12-15. Issue: YurtOS/nightmonkey#53. Status: **design, revision 1, for the user's
Gate 1**; not reviewed, nothing implemented. Base: `yurt` at `3a3e6b6` (steps H, K, T, 1a, 1b
and the #83 fix); every `file:line` is to that tree, paths relative to the repository root.
Engine headers are those of the pinned release `engine-v161.0-5` (`engine/ENGINE_RELEASE`),
cited as `engine:<path>`.

Parent spec: `2026-12-08-private-name-ctor-layouts-design.md` (its "Slice 2 outline" and
"Slice 3 outline", `:1274-1308`, and its gate, open question 1, `:1373-1374`). This document
replaces both outlines. It also answers the 1b plan's follow-up 7 (profile before sizing
slice 2; `plans/2026-12-12-private-name-ctor-layouts-1b.md:2730-2736`).

Every factual statement is one of: **measured** (a timing or census run of 2026-12-15,
Appendix A), **read** (from the code or the pinned engine's headers, not run), **guessed**.
Choices are **decided** (the user, 2026-12-15) or **proposed** (this document, open until
Gate 1).

## 1. Summary

- A private field costs 203 to 227 ns more than a public one per construction on the
  measurement host (measured). About 125 ns is the engine's generic define, about 55 ns the
  rest of the define helper call, about 40 ns the presence check. Nothing else is above 5 ns.
- **PR 2 (slice 2, decided: option B2).** The lowering of the existing `js.rt.initelem`
  private define first tries the site's own cache row inline: old shape, the actual key
  symbol and a class-word rule are compared, then slot, shape and word are written. On a
  miss it calls today's helper, which fills the row. No new MIR opcode, no fail edge, no
  resume rule. Prototype: Priv/Pub 3.71x to **1.37x** (measured). About 180 to 240
  production lines (guessed), 6 tasks.
- **PR 3 (slice 3, decided: stacked on PR 2, no `guard.private_absent` op).** The
  `CheckPrivateField ThrowHas` before a private define is answered `false` from the define's
  row: a hit on (shape, key) proves the key absent. With the check removed entirely (an
  unsound stub, as a bound) Priv/Pub is **1.05x** (measured). About 60 to 95 production
  lines (guessed), 4 tasks. It needs a rule for the engine's `canAddPrivateElement` host
  hook, which is **open** (section 6.2).
- The parent's gate, Priv within 1.25x of Pub, is met by PR 2 and PR 3 together, not by
  PR 2 alone.
- Private reads and writes are out of scope and recorded as a follow-up with their numbers
  (section 10).

## 2. Contract, severity, target

**Problem.** After 1b a base class with private-name simple fields no longer leaves the
compiled tier, but each private field still runs two generic engine calls. Priv/Pub is 3.71x
on this host and 3.80x on the 1b plan's (measured).

**Contract.** No guest-observable change. For every program, with either PR:

1. the result of each `CheckPrivateField` and each `InitHiddenElem`, the `TypeError` of a
   second initialization and the pc it is thrown at, property order, and `#x in o` are the
   interpreter's;
2. after a private define the object's shape, slot contents and class word are the ones the
   helper path of `3a3e6b6` leaves for the same receiver, key and value. The inline arm is
   an exact replay or it is not taken;
3. the invariant of the parent spec (`:68-77`) holds unchanged: SLOTS on a row with an
   opaque entry says the slot holds *some* private name, **occupancy, never identity**; no
   consumer learns which private name an object has, or lacks, from its layout.

JavaScript semantics follow ECMAScript and the pinned engine (`AGENTS.md`); there is no
Linux interface here. Consumers: guest programs with private fields in base classes whose
constructors have the supported shape of the parent spec (section 1 there).

**Severity.** Minor: a speed defect on a supported shape, no wrong result. It is the
remainder of #53's goal ("about public-field speed").

**Target.** The parent's gate (`:1373-1374`): **Priv <= 1.25 x Pub in the same run**, after
PR 3, on the harness of section 8. Expected from the prototype: 1.37x after PR 2 (range 1.34
to 1.49 over passes), 1.05x with the check removed by a stub; a real check arm keeps two
compares and a load, so 1.05 to 1.10 after PR 3 (the range is guessed). PR 2 alone is
expected to miss 1.25x; what PR 2 is held to on its own is open question 2.

## 3. Decisions

| # | Decision | Status |
|---|---|---|
| U1 | Slice 2 is option B2: an inline arm in the lowering of the existing op, keyed by the site's own row; the helper fills the row through a dedicated populate. No new MIR opcode, no fail or resume edge. Options A and B are rejected (section 9). | decided |
| U2 | Slice 3 is a second PR stacked on slice 2: the paired `CheckPrivateField ThrowHas` is answered from the define's row. No `guard.private_absent` op. | decided |
| U3 | Read-side work (private reads and writes) is out of scope; follow-up with numbers. | decided |
| S1 | The key lives in the site row, at the word the named rows use for prototype pointer 0. | proposed |
| S2 | The arm compares the **actual key symbol**. The layout contributes only which word bit to set (case 2). | proposed |
| S3 | Two class-word cases are inline; every other word goes to the helper (section 5.4). | proposed |
| S4 | The op carries an optional prediction `(K, i)`; it is a hint, checked at run time, never trusted. | proposed |
| S5 | The helper learns the site through a new `cacheIdx` argument, as `night_runtime_init_prop` does. Baseline passes "none": it gets neither the arm nor the fill. | proposed |
| S6 | The check's arm finds the define's row by a pairing rule in the lowering; the pairing is a lookup aid and carries no proof (section 6.1). | proposed |
| S7 | Host hook rule: read the engine's own hook word inline (H3), with the embedding rule (H1) as the smaller alternative. | **open**, section 6.2 |

## 4. Common ground (read)

- **The pair.** Bytecode: `CheckPrivateField ThrowHas; Pop; <value>; InitHiddenElem`. MIR
  today, from the dump of `class Kpriv1 { #x = 0; constructor(a, b) {...} }`
  (`/home/user/nm-logs/slice2/Kpriv1.head.mir:82-88`):

      js.rt.checkprivatefield v1, v19 0, 3 -> ok_clean b6(v20), ok_dirty b6(v20), err b7
      b6(v20: val{boolean}):
        ...
        js.rt.initelem v1, v19, v24 1 -> ok_clean b8, ok_dirty b8, err b9

  Builder: `compiler/src/wasm/mir/build/op_misc.rs:85-97` (check),
  `build/op_objects.rs:91-110` (define, then `ctor_note_private_add`,
  `build/ctors.rs:244-276`). Lowering: `compiler/src/wasm/mir/lower/inst_runtime.rs:56-76`
  and `:304-307`, both ending in the generic `js_call` (`:314`, `lower/calls.rs:150-166`),
  whose success edge is chosen by the stamp epoch (`lower/rooting.rs:474-489`). After the
  defines the next constructor store re-guards the hinted receiver with `guard.unbox.obj` +
  `guard.ctor` (`build/ctors.rs:316-335`, lowering `lower/inst_construct.rs:199-224`).
- **Helpers.** `night_runtime_init_elem` (`runtime/NightRuntime.cpp:4686-4742`): the define
  runs under `AutoVouchedStore` when the key is a private name and the receiver is a plain,
  extensible object without the key (`:4737-4741`). `night_runtime_check_private_field`
  (`:6622-6662`): the host hook first (`:6638-6645`), then `HasOwnProperty`, then the throw.
- **Site rows.** One row per property site in linear memory, 48 bytes: old shape, new
  shape, slot byte offset, absolute slot, four (prototype pointer, prototype shape) pairs
  (`compiler/src/wasm/mir/abi.rs:377-380`, `:401-407`). The runtime reaches a row only
  through its cache index (`InlineTransRow`, `NightRuntime.cpp:802-807`; five callers:
  `:3344`, `:3377`, `:3477`, `:4643`, `:4674`). Two sweeps zero whole rows and interpret no
  word: `NightPurgeMovableCaches` zeroes the whole region (`:3825-3836`) at the begin and
  end of every major GC and at the end of each slice of a shrinking one (`:3952-3958`); the
  minor-GC callback zeroes every row when one held a nursery prototype (`:4002-4013`). A
  zeroed row matches no live shape (`abi.rs:363-364`). A hidden-define site has no row
  today.
- **The add hook and the store mask.** The engine calls `propertyAdded` only for an object
  whose word is nonzero (`engine:include/js/ExternalCompilerHooks.h:100-103`); it is
  `NightAddPropCheck` (`runtime/NightHooks.cpp:98-102`, `NightRuntime.cpp:7796-7897`). That
  function clears CLOSED on a stamped word (`:7799`, `runtime/NightObjectWord.h:118-125`)
  and returns at once without SLOTS (`:7801-7803`); with SLOTS, a private key at an opaque
  entry of the receiver's own row keeps SLOTS and, under the sentinel, sets the entry's bit
  (D6, `:7847-7850`, `:7887-7892`). Under the vouch every engine-path store clears RANGES and
  nothing else (`NightRuntime.cpp:2354-2376`; masks at
  `engine:include/js/ExternalCompilerHooks.h:94-99`).
- **Slot placement.** `NightShapeForAdd` returns without placing anything unless the flags
  are the default data-property flags (`NightRuntime.cpp:7700-7703`); a hidden define is not
  enumerable, so the engine appends it at the slot span.
- **Symbols.** `JS::Symbol` is a tenured cell (`engine:include-private/vm/SymbolType.h:69`)
  whose alloc kind is neither nursery-allocable nor compacted
  (`engine:include-private/gc/AllocKind.h:100`). The parent spec listed "symbols are always
  tenured in 161" as unverified; it is now read, and PR 2 pins it with a `static_assert`.
- **The host hook.** `cx->runtime()->canAddPrivateElement`
  (`engine:include-private/vm/Runtime.h:477`), set through
  `JS::SetHostEnsureCanAddPrivateElementHook` (`engine:include/js/Context.h:86-101`) at any
  time; the interpreter consults it only for `ThrowHas`
  (`engine:include-private/vm/Interpreter-inl.h:546-556`). Nothing in `runtime/`, `shell/`,
  `compiler/`, `nightmonkey/`, `guest/` or `wasm-jit-runner/` installs one (grep; the only
  mention is the helper's read at `NightRuntime.cpp:6639-6640`).
- **Precedent for an inline add that skips the add hook.** `init_prop_inline` sends a
  receiver whose word holds SLOTS or CLOSED to the helper, because the add hook "does
  nothing while the receiver's word holds neither" (`lower/construct.rs:457-490`).
  `init_field` replays a named add inline under a proven constructing type and writes the
  word itself (`lower/props.rs:651-738`).

## 5. PR 2: the inline define

### 5.1 The row (S1)

A hidden-define site owns one site row, with a layout of its own over the same 48 bytes:

| Offset | Word | Constant |
|---|---|---|
| +0 | old shape (written last; 0 = empty) | `IC_TRANS_OLDSHAPE` |
| +4 | new shape | `IC_TRANS_NEWSHAPE` |
| +8 | fixed-slot byte offset of the new property | `IC_TRANS_SLOTOFF` |
| +12 | absolute slot | `IC_TRANS_ABSSLOT` |
| +16 | **the key: the private-name symbol's cell address** | new, shared by `abi.rs` and the runtime through the region-shape header |
| +20..+47 | zero | |

Only this site's arm reads the row and only the helper, through this site's cache index,
writes it. The row holds no class word and no layout id.

### 5.2 The op and its hint (S4)

`RtOp::InitElem(attrs, ranges)` (`compiler/src/mir/ops.rs:265-269`) gains a third field, an
optional `(LayoutKey, i)`: "the builder predicts that this define is entry `i` of row K".
Signature, effects (`mir/ops/effects.rs:196`), the three edges and the exits are unchanged.
The field is printed and parsed (round-trip test); a site without a prediction prints as
today, so only private-define sites with a row change their dump text.

The prediction has one owner. The body of `ctor_note_private_add` up to its final test
(`build/ctors.rs:252-273`) becomes one function, "the entry of K this site's define adds",
used twice: for the op's field, on the receiver as it stands before the op, and, as today,
for the hint advance after the op's fence. The field is set only when all of
`ctor_note_private_add`'s conditions hold (the site's `private_inits` id is entry `i` of K
as ids, the module layout holds entry `i` opaque, the receiver is predicted with exactly the
first `i` fields) and `early_key(K)` exists (`compiler/src/wasm/mir/stamp.rs:17-19`).

It is a **prediction**: nothing downstream may assume it. The lowering uses it only to
choose which word test to emit (case 2 below), and that test is made on the object's actual
word.

### 5.3 The arm

Emitted for every `InitElem` whose attrs are `INIT_ATTR_HIDDEN` (`abi.rs:440`), before the
helper call. `miss` is the block that makes today's call.

1. The receiver's tag is object and the key's tag is symbol, else `miss`.
2. `row.old == shape(obj)`, else `miss`.
3. `row.key == the key's cell address`, else `miss`.
4. The class-word rule of 5.4 selects a new word `w'`, or `miss`.
5. Store the value at `obj + row.slot_off`; store `row.new` as the shape; post-write barrier
   with `row.abs_slot` unless the value is statically a number; store `w'` if it differs.
6. Take the op's `ok_clean` edge.

Steps 5 and 6 are `init_field`'s (`lower/props.rs:705-725`) without the prototype hops and
without the hole fill: the populate admits no skip transition. The arm makes no call, cannot
GC and cannot throw. On `miss` the lowering counts a slow call when the census is on
(`slow_census`, `lower/props.rs:146-170`), then calls the helper exactly as today, with the
site's cache index as a new last argument.

### 5.4 The class-word rule (S3)

`w` is the receiver's word. Two cases are inline; every other word is a `miss`.

**Case 1: `w & (SLOTS | CLOSED | RANGES) == 0`: `w' = w`.** The helper path would change
nothing: for word 0 the engine calls neither hook; for a nonzero word `NightAddPropCheck`
clears CLOSED only on a stamped word that has it and returns without SLOTS, and the vouched
store clears only RANGES. Bit 19 is CLOSED on a stamped word and an early-key bit under the
sentinel; testing it in both readings sends some constructing words without SLOTS to the
helper, which is correct and costs nothing that matters (such an object is off the layout
path already). Word-0 objects, in particular instances of privates-only classes, take this
case.

**Case 2: the op has `(K, i)` and `w & (SENTINEL | KEY_FIELD | SLOTS) ==
SENTINEL | early_key(K) << 18 | SLOTS` and `row.slot_off == FIXED_SLOTS_BASE + 8 * i`:
`w' = (w & ~RANGES) | 1 << i`.** This is what D6 computes for this add. The word names row
K and has SLOTS; slot `i` is below K's own length, hence below the extension bound; the key
is a private name (step 3 matched a key that only the private populate writes); entry `i` of
K is opaque (checked when the hint was made, on the module's layout, which is the table
install reads back); the slot is fixed (the populate caches fixed slots only). So the add
check sets `pos = i`, keeps SLOTS and sets bit `i` (`NightRuntime.cpp:7847-7850`,
`:7887-7892`), and the vouched store clears RANGES. It is also exactly the word
`init_field` writes (`lower/props.rs:714-723`). `i < 16` always (`LAY_CAP`).

Emitted without a hint, the arm has case 1 only.

**Why a rule and not a cached word.** The prototype cached the word before and after and
compared the whole word. That form rests on the add check being a function of the word
alone; the rule rests on the two branches of the add check named above and is a few
instructions different. Its speed is guessed equal, not measured (section 11).

### 5.5 The helper and the populate

`night_runtime_init_elem` gains `cacheIdx` (`UINT32_MAX` = none), mirroring
`night_runtime_init_prop` (`NightRuntime.cpp:4620-4622`). When `cacheIdx` names a site and
the define was **vouched** (the existing predicate, `:4737-4739`), the helper records the
shape and the shared slot span before the define and, after a successful define, calls a
dedicated populate, `NightPopulatePrivateDefine` (proposed name; beside the others in
`runtime/NightInlineCaches.cpp`). It fills the row only for the **exact fixed-slot append**:

- the object is native with a shared (non-dictionary) shape before and after; no
  `addProperty` class hook; not watched for property adds;
- new span = old span + 1;
- the new shape's last property is this key: a data property with a slot equal to the old
  span and **below the fixed-slot count**, writable, configurable, **not enumerable**.

Anything else leaves the row as it was. The row is written old-shape-last, as `FillTransRow`
does (`:911-926`). The populate does not walk prototypes (a define consults none) and admits
neither a fill nor a skip transition; `NightPopulateAddTransition` does both and refuses
non-enumerable properties (`NightInlineCaches.cpp:118-143`), which is why it is not reused.
The populate has no word condition: the row holds shape facts only.

The `static_assert` on `!IsNurseryAllocable(AllocKind::SYMBOL) &&
!IsCompactingKind(AllocKind::SYMBOL)` sits at the populate.

No ABI version bump: the version covers the registration block, the layout descriptor, the
env regions and the layout-table entries (`runtime/NightRegistration.h:30-32`), none of
which changes. The site region grows by one row per hidden-define site.

### 5.6 Tiers and lanes

| Path | PR 2 | PR 3 |
|---|---|---|
| MIR lowering (default, `--pipeline mir`, `--mir-stress`) | arm, then the helper with the site's index | check arm, then the helper |
| Baseline tier (`compiler/src/wasm/baseline/codegen/op_objects.rs:47-57`, `:115-123`) | the helper with `cacheIdx` none: **no arm, no fill**, today's behaviour | unchanged |
| Runtime helpers | `init_elem` fills the row on request; nothing else changes | `check_private_field` unchanged (plus the hook rule's line, 6.2) |
| Interpreter lane (`NIGHT_INPROCESS_OFF=1`) | no compiled code: unchanged | unchanged |
| Snapshot tool lane (`nightmonkey`) | same lowering; rows are born zero and are not serialized | same |

Baseline gets nothing because the measured cost is in the optimized constructor, a baseline
arm would be a second implementation of the word rule, and option B's helper-side table
(which would serve baseline) is rejected. Not measured: what a baseline-heavy program pays.

Rows and snapshots: the tool reserves the site region when it merges the compiled code into
an existing image (`nightmonkey/src/main.rs:551`, `:698-699`), so no row has been written
when an image is made. Should an image ever be taken with warm rows, the last GC before a
snapshot is a shrinking one (`runtime/NightSnapshotExtras.cpp:497-498`), which zeroes them.

### 5.7 GC and barriers

- **Sweeps.** A major GC zeroes the row at its begin and end, a shrinking one after each
  slice. Shapes move only in a compacting (shrinking) GC; symbols never move. A minor GC
  zeroes rows only when one holds a nursery prototype; a private row holds two shapes and a
  symbol, all tenured, so a minor GC neither needs to touch it nor is harmed by doing so.
- **Lifetime of the key.** The symbol dies with its class's environment, in a major GC.
  Every word of a row was written after that cycle's begin purge by the helper, from an
  object the engine had just transitioned, so the shapes and the symbol were live then; the
  end purge removes them before the next cycle can free them (the argument the shape
  pointers of every existing row rest on).
- **Post-write barrier.** As `init_field`: by `row.abs_slot`, skipped for a value that is
  statically a number.
- **Pre-write barrier.** None on the slot (it held nothing). None on the shape word either,
  as in `init_field` and `init_prop_inline` (`lower/props.rs:706-707`,
  `lower/construct.rs:501-502`), while the runtime's replay uses the barriered `setShape`
  (`NightInlineCaches.cpp:253`). Taken from existing practice, **not verified** (section
  11).

### 5.8 Soundness, by the constraints of the parent outline

- **(old shape, slot, key).** Shape and key are compared on every hit. The slot comes from
  the row and is compared in case 2, the only place a slot fact is used (the word bit); in
  case 1 the word needs no slot fact. `Reflect.construct(A1, [], N)` and
  `Reflect.construct(A2, [], N)` share a shape and differ in the key compare.
- **Exact fixed-slot append only.** The populate, 5.5. A replay on another object of the
  old shape then writes one fixed slot and one shape word, which is all the engine's add
  does for that transition.
- **What the old shape pins.** Class (plain object: no proxy trap, no resolve or
  `addProperty` hook), fixed-slot count, object flags (extensible, not watched) and the
  property list, so the key's absence. These are the vouch's three conditions, so a hit is
  a define the helper would have vouched: it runs no JS and keeps TYPES.
- **Key lifetime against the GC.** 5.7.
- **Slow path, exceptions, relocated receiver.** The miss path is today's call with today's
  rooting; the op's signature is unchanged, so no out-slot convention is added. The arm
  cannot GC or throw.
- **Resume at the pc on `fail`.** There is no fail edge. A miss is the generic define at the
  same op, with the op's existing exits.
- **Occupancy is not identity.** The arm compares the actual symbol; the layout says only
  which bit a hinted transition sets. A foreign private arriving under class C's key (the
  1b plan's misprediction case, "What a key proves" point 1, `:1420-1433`) comes from
  another site, whose hint is absent or names another row: case 2's key test fails, case 1
  fails on SLOTS, and the helper path gives the 1b result (SLOTS kept, bit set, by
  occupancy). The arm adds no reader of an opaque slot (1b follow-up 10).
- **Private brand semantics.** PR 2 does not touch the check. PR 3: section 6.3.
- **Stamp epoch.** Case 1 changes no bit. Case 2 rewrites a sentinel word, on which no fact
  rests and for which no demotion bumps the epoch (`NightObjectWord.h:95-104`); hence
  `ok_clean`.
- **TYPES.** Unchanged by the arm, as under the vouch.
- **Snapshot of rows.** Rows are not serialized (5.6).
- **D9 and the writers of the class word.** The arm is a new writer of the class word and
  joins the parent's table (`:596-610`): *inline private define, case 2: sets bit `i` under
  the sentinel with K's own key, after D6's test made inline.* D9's premise, "under key L
  every add that kept SLOTS was checked against L's row at its slot", keeps holding: the
  arm keeps SLOTS only where D6 would. `NightRowStampAllowed` and `own_key_only` are not
  changed.
- **#83's owner `NightSlotsHoldRow`** (`NightRuntime.cpp:7766-7786`, called from the restamp
  at `:5728-5731`). Not touched and not reached differently. It compares each slot's key
  with `LayoutRowKey`, which is the void key for an opaque entry (`:1336-1340`), so it
  refuses any row with an opaque entry below `n`, before and after this change. An object
  the arm built has the same shape and word as one the helper built, so every stamp and
  restamp gate sees the same input.

### 5.9 Failure modes

- **Row thrash.** One row per site. A class evaluated twice (two symbols, one site, shared
  shapes) whose instances alternate on a hot site misses every time: each construction pays
  today's cost plus one populate (guessed under 10 ns; not measured). The same holds for a
  megamorphic site, for example a mixin's field initializer. Neither is worse than head by
  more than the populate and the failed compares. Option B's table behind the arm would cap
  the miss at about 60 ns over a hit; it is left out until a program needs it.
- **A site that never hits.** A computed-key method (`[k]() {}`) is also an
  `InitHiddenElem`; its key is never a private name, so its row stays empty and the site
  pays three loads and compares before the call. Cold code.
- **Dynamic slots.** A private field past the fixed slots is never cached (populate) and
  takes the helper, as today.
- **A wrong hint.** A hint that does not match the run-time object fails a compare and
  takes the helper. A hint cannot produce a wrong word: case 2's inputs are all read from
  the object and the row.

## 6. PR 3: the presence check from the define's row

### 6.1 Mechanism (S6)

The lowering of `RtOp::CheckPrivateField(ThrowHas, _)` (`inst_runtime.rs:304-307`) gets an
arm, before today's call:

1. receiver tag object, key tag symbol;
2. the host-hook rule of 6.2;
3. `row.old == shape(obj)` and `row.key == key`, on the **paired define's row**;
4. take `ok_clean` with the boxed `false`.

Anything else calls the helper as today, at the check's own pc: "present" is a shape that
differs from `row.old`, so the helper throws the `TypeError` there. MIR is unchanged: no
new op, no new exit, no change to any dump. `ThrowHasNot` and `OnlyCheckRhs` checks are not
touched.

**Pairing.** The check must read the row of a define that is lowered after it. The rule,
with one owner in the lowering: a `ThrowHas` check is paired with a define when both of
the check's success edges lead to one block whose terminator is an `InitElem` with hidden
attrs on the same receiver and key values, which is the shape the builder emits for a
simple initializer (section 4's dump). The check allocates the site row and records it for
that define, which then uses it instead of allocating its own. An unpaired check has no arm.

The pairing carries **no proof**. A hit is sound on any private-define row (6.3); pairing
only decides where to look, so a pairing mistake costs a miss. If a later MIR pass breaks
the pattern, the census of section 8 fails, not a program.

### 6.2 The host hook: **open decision for the user**

The engine runs an installed `canAddPrivateElement` before the presence test, for `ThrowHas`
only, and the hook may throw. An arm that answers from the row would skip it. No embedding
of this runtime installs one today (section 4), and the setter can be called at any time.

| Option | What | Lines (guessed) | Holds when |
|---|---|---|---|
| H1: embedding rule | Release-assert at activation, and again in the check helper, that no hook is installed; state in `docs/INTEGRATION.md` that an embedding of the compiled tier must not install one. | about 10 | the embedder obeys. A hook installed after sites are warm is skipped on every row hit until the helper next runs; the second assert makes that a crash at the next slow check, not a guarantee. |
| H2: mirror cell | A runtime-owned cell the arm loads; the runtime copies the hook's presence into it at activation and in the check helper. | 25 to 35 | as H1 between syncs: the engine has no notification for the setter (`engine:include/js/Context.h:100-101`), so the copy can be stale. Exact only with an engine patch and a new release. |
| H3: the engine's own word | The arm loads `cx -> runtime -> canAddPrivateElement` and takes the helper when it is nonzero. Two loads and a branch per check; the two offsets join the baked-layout contract with `static_assert`s (`runtime/NightInlineHeap.cpp:45-62` is that contract). | 20 to 30 | always: the helper then runs the hook before the presence test, in the interpreter's order. No embedding rule, no copy to go stale. |

**Recommendation: H3.** It is the only option under which the contract of section 2 holds
for every embedding without a rule nobody can enforce; its cost is about 15 lines over H1
and two loads (guessed about 1 ns per check, not measured). H2 is dominated: more lines
than H3 and the same hole as H1. **H1 is the smaller change** and is sound for every
embedding that exists today; if the user prefers it, the rule and both asserts go in as
written.

Not verified for H3: the offset of the runtime pointer in `JSContext` and that the
`MainThreadData` wrapper of the field (`engine:include-private/vm/Runtime.h:477`) adds
nothing before the pointer in this build. Both are read first in PR 3; if either cannot be
pinned by a `static_assert`, the choice comes back to the user.

Testing either rule needs a hook, which no shell can install today: a test-only function in
`js-inproc` (under `NIGHT_TEST_HOOKS`, as PR T's functions) that installs a refusing hook,
about 15 lines of test infrastructure. Under H1 the test is that activation with a hook
aborts; under H3, that a warm site throws the hook's error once the hook is installed.

### 6.3 Soundness

- **A hit proves absence.** A private-define row `(S, k)` is written only by the populate,
  which saw an object of shared shape S gain `k` as a new last property. So `k` is not in
  S's property list, and S is a plain-object shape. Any object whose shape pointer is S is
  a plain object without own `k`, for which the helper's `HasOwnProperty` returns false with
  no hook to run. The arm's answer is the helper's.
- **Occupancy is not identity.** The arm compares the actual key with the row's key and
  uses no layout fact, no class word and no slot.
- **Brand semantics.** A second initialization finds a shape that has the key, which is
  never `row.old` for that key: miss, helper, `TypeError` at the check's pc. `#x in o` is a
  different op.
- **Order with the hook.** 6.2.
- **Between check and define.** The answer is computed at the check's pc, as the helper's
  is. The define re-checks its own row; nothing is carried from the check to the define.
- **GC.** The row is the define's; 5.7 applies. The arm reads two words and writes nothing.
- **D9, `NightSlotsHoldRow`, TYPES, epoch.** The arm writes nothing: unaffected.

## 7. Owners and entry paths

| Invariant or policy | Owner | Entry paths that delegate |
|---|---|---|
| Which transition a private-define row may hold (exact fixed-slot append, vouched) | `NightPopulatePrivateDefine`, called only from `night_runtime_init_elem` | MIR miss path (the only caller with a site); baseline and the interpreter never fill |
| When an inline define may replace the helper, and the word it leaves | one lowering function for the hidden `InitElem` arm (5.3, 5.4) | every MIR lowering of the op; no other tier has an arm |
| What the class word becomes on a private add | `NightAddPropCheck` (D6) for every engine-path add; the arm's case 2 is its inline twin for one branch, pinned by fixtures that compare both paths word for word (section 8) | helper path: engine hook; arm: 5.4 |
| "This site's define is entry `i` of K" (prediction) | the function split out of `ctor_note_private_add` | the op's hint field; the hint advance |
| TYPES across a private define | the vouch predicate in `night_runtime_init_elem` (unchanged); the arm inherits it through the populate's "vouched only" rule | helper; arm |
| Who may stamp an opaque-bearing row | D9: `NightRowStampAllowed`, `own_key_only` (unchanged) | all stamp writers of the parent's table, plus the new row for the arm |
| Presence of a private name, and its error | the engine op in `night_runtime_check_private_field`; the check arm is a cache of its `false` answer, valid by 6.3 | MIR: arm then helper; baseline: helper; interpreter: engine |
| Order of the host hook and the presence test | `night_runtime_check_private_field` (`:6638-6645`); the arm defers to it whenever a hook exists (H3) or the embedding rule excludes one (H1) | as above |
| Which define a check is paired with | one lowering function (6.1); no soundness role | MIR lowering only |
| Row layout | the shared region-shape constants (`abi.rs`, runtime header) | arm, check arm, populate |
| Row lifetime | `NightPurgeMovableCaches` (unchanged) | GC callbacks |

Asynchronous and teardown paths: the purge runs on the GC slice callback and
`NightClearCaches` (`NightRuntime.cpp:3915-3916`); both zero whole rows and need no change.

## 8. Test strategy

Red first: each PR's first commit is its failing tests, shown failing for the stated
reason. Every night test runs in both lanes and in the four tiers the 1b plan used
(default, `--pipeline baseline`, `--pipeline mir`, `--mir-stress 3`). Word assertions are
AOT-lane only, behind `nightTestLane()`.

**A rule for every fixture here: warm, then assert.** The arm replaces the helper only
after a row fill, so a scenario run once tests the helper. Each fixture runs its scenario
in a loop over fresh objects of one shape, asserts on a late iteration, and the census says
how many slow calls were made.

**The signal that the arm ran (PR 2), and its red state.** The miss path counts a slow call
per site (`night: mir slowcall`, kind 97, under `--mir-exit-census`).
`tools/census-check.py` gains an option that bounds the slow calls of a named op (tooling)
and fails when the op has no slow-call record. Red at the test commit: no record exists for
`js.rt.initelem`. Green: for Priv, PrivSum, W3priv, W3lead, P2, P5priv and Lpriv, slow calls
of `js.rt.initelem` are at most a small constant (warm-up and GC refills), exits taken are
zero with no `--allow-exit`, and `publish_layout` or `ctor.publish` counts equal the
constructions, as in the 1b census. For PR 3 the same with `js.rt.checkprivatefield`.

**Night fixtures, one per rule (PR 2).**

| Rule | Fixture | Killed mutant |
|---|---|---|
| Helper path and arm leave the same word | one loop; `nightClassWord(this)` after each define on the first iteration (helper) and a late one (arm): equal, for case 1 (a privates-only class, word 0) and case 2 (`[P, a]`, `[a, P, b]`, private-last) | case 2 sets no bit, the wrong bit, or keeps RANGES (the last needs a keyed word with RANGES: a class with a range-claimed field; if none can be built, a survivor to record) |
| Key compare | a class evaluated twice through one site, instances alternating; `static has(o) { return #x in o }` of each evaluation is true for its own instances only | key compare dropped: the second evaluation's objects get the first's shape |
| Shape compare | second define of the same private on a warm site (`class S extends B { #s = 0 }` over a returned object, twice): `TypeError`, word as after the first | shape compare dropped |
| Case 1's mask | the 1b rows "private past the own row of a stamped word" (must end advance-ineligible) and "foreign private on a stamped `[P, a]`" (CLOSED cleared), **warmed** | SLOTS or CLOSED dropped from the mask |
| Case 2 needs the word's key | the 1b misprediction rows (G under C's key; G under T's key), warmed: words as in 1b | key test dropped or compared with the wrong K |
| Case 2 needs the slot | none found from JavaScript (no route was found to a receiver with K's key, SLOTS and another span at the site); a lowering-level test if one is practical, else a recorded survivor with this reason, as 1b recorded its D2 | slot compare dropped |
| Fixed-slot only | a class with more private fields than fixed slots: fields readable, later ones take the helper (census) | populate admits a dynamic slot |
| Vouched only | a non-extensible receiver and non-plain receivers (array, function, proxy from a return override), warmed: behaviour as the interpreter, no row hit | populate without the vouch test |
| GC | `gc()`, `minorgc()` and a sliced collection (`startgc`/`gcslice`) between and during warm loops; a class and its symbol dropped and collected, then the site reused by a new evaluation | row not purged; stale key |
| Value barrier | nursery object values stored by the arm into a tenured receiver, then `minorgc()`, then read back | post barrier dropped |
| Hint text | `mir-has` on the hinted op for one class, one constructor per file (the runner's limits, parent `:770-775`) | hint not emitted |

Existing private fixtures (`tests/jit-test/night/private-*.js`, 18 files) must pass
unchanged; those that assert words get a warmed loop where they have none.

**PR 3 fixtures.** Double initialization on a warm site throws at the check
(`private-semantics.js`'s cases, warmed); a class evaluated twice (the check must miss on
the other evaluation's key and still answer correctly); `#x in o` unchanged; the hook
fixture of 6.2; a non-simple initializer (`#x = f()`), which is unpaired: correct, and the
census shows its check as a slow call. Mutants: shape compare dropped (a second
initialization does not throw), key compare dropped (same, through the twice-evaluated
class), hook rule dropped (the hook fixture).

**No-change gates.** PR 2 changes no scanner fact: `tools/diff-facts.py --fail-on-diff` over
the 1b manifest shows no difference, pref on and off; MIR dumps differ only by the hint
field on private-define sites, and every difference is listed in the PR. PR 3 changes
neither facts nor MIR text: both diffs are empty.

**Engine suites.** jit-tests in both lanes. Scoped jstests in both lanes with counts:
`non262/PrivateName`, `test262/language/statements/class/elements`,
`test262/language/expressions/class/elements` (the parent's scope, `:767-768`, plus the
class-expression twin). Rust: fmt, check, test, clippy. Because a helper signature changes,
the shipping snapshot flow is run once per PR on a program with private fields and compared
with the interpreter (`AGENTS.md`, "Verification").

**Timing (a measurement, reported apart from correctness).** The harness of Appendix A
(`timeS.sh`, `analyzeS.py`; 1b's method), base and head built from clean trees, same host,
at least 6 passes, the matrix run alone. Reported: the 15 programs, Priv/Pub and
PrivSum/PubSum with ranges, and the census of every timed private shape. **Gate after PR 3:
the median of per-pass Priv/Pub is at most 1.25.** PR 2 reports its ratio against the
prototype's 1.37 (open question 2). A private shape that exits where the base does not is a
failure whatever the timing says (the 1b rule).

## 9. Options, sizes, proportion

| Option | Production lines | Priv/Pub | With the check also removed (stub) |
|---|---|---|---|
| B: replay table inside the helper, runtime only | 70 to 90 (guessed from the 80-line scratch version) | 2.08 (measured) | 1.64 (measured: `c1def`, 284.0 / 173.1) |
| **B2: inline arm on the existing op (chosen)** | 180 to 240 (guessed) | 1.37 (measured) | 1.05 (measured) |
| A: the outline's `init_private(i)` opcode | 500 to 650 (the parent's estimate, not re-derived) | as B2 within noise (not built) | as B2 |

**Smallest viable fix and why it is not chosen.** B is the smallest sound change. It fails
the contract's target: 2.08x, and 1.64x even with the presence check gone, against 1.25x.
It leaves the helper call, 48 to 60 ns per field (measured). B2 is about 2.7x B's size,
inside org.md's 3x, and the reason is that number.

**Why not A.** A must prove everything B2 does and also a resume rule (`fail` resumes
baseline at the `InitHiddenElem` pc with `[obj, key, val]`), the alias region it writes, and
plumbing through ops, printer, parser, verifier, effects, inliner, rooting and liveness.
What it adds is a typed object across the define, which removes the `guard.ctor` after the
defines. That guard, together with everything else that is not the two calls, is under 5 ns
per construction (measured: with the define inline and the check stubbed, Priv is within
6 ns of Pub). About 2.7x B2 for no measured gain.

**Also considered.** The element-add table (`elem_add_arm`,
`compiler/src/wasm/mir/lower/elements.rs:108`) replays keyed adds inline, but its replay
does not set the constructing bit, so `guard.ctor` would fail on every construction, and
the table is shared with string-keyed adds. A cheaper check body (`pure`): no measurable
gain. Carrying the word test in the row instead of a hint on the op (the helper would
record the word pattern it saw D6 accept): about 30 lines fewer and no MIR text change, but
it rests on the add check being a function of the word, which S3 avoids; open question 3.

**Tasks.**

PR 2, six tasks:

1. Red: the census option and the fixtures of section 8 that can be red (slow-call bound,
   hint text).
2. The hint: the prediction function, the op's field, printer and parser, round-trip test.
3. Runtime: row constants, `cacheIdx`, `NightPopulatePrivateDefine`, the symbol
   `static_assert`; baseline passes none. Verified by "no behaviour change" (all night
   tests, both lanes) and by task 4.
4. The arm: steps 1 to 6 and the two word cases; task 1 goes green.
5. Semantic fixtures and mutants (section 8's table), existing fixtures warmed.
6. Verification and measurement.

PR 3, four tasks, after the user's hook decision:

1. Red: slow-call bound for `js.rt.checkprivatefield`; the hook fixture and its test-only
   shell function.
2. The hook rule (H3: offsets, asserts, the load; or H1: asserts and the rule's text).
3. Pairing and the check arm.
4. Mutants, verification, measurement against the 1.25 gate.

| PR | Production lines (guessed) | Tasks | Tests |
|---|---|---|---|
| 2 | 180 to 240: lowering 60 to 80; op field, print, parse 30 to 40; builder 15 to 20; runtime populate, constants, `cacheIdx` 65 to 85; signature and baseline call sites about 10 | 6 | about 10 night files, 1 Rust round trip, tooling |
| 3 | 60 to 95: check arm 25 to 35; pairing 15 to 25; hook rule 20 to 30 (H1: about 10) + 5 | 4 | about 4 night files, the shell test function |
| Both | **240 to 335**, against the parent's 700 to 910 for its two outlines | 10 | |

The scratch prototype is 46 lowering + 40 helper + 27 populate lines without the hint, the
word rule or the argument.

## 10. Out of scope, follow-ups

- **Private reads (follow-up, own design).** A read is two helper calls
  (`js.rt.checkprivatefield 1, 5`, then a keyed get): 43.7 ns against 1.3 for `this.x`
  (measured), of which 18 is the check, 14 the engine's by-value lookup over a cached slot
  and 12 the remaining call. After PR 2, PrivSum/PubSum is 2.02x and the two reads are about
  130 of the 180 ns left; PR 3 takes it to 1.71x (measured with the stub); read-side work
  would go towards 1.3x (guessed). A helper-side cache with no check reaches 12.6 ns
  (measured); an inline arm was not prototyped. The same (shape, symbol) row applies, and a
  hit also proves presence, which removes the `ThrowHasNot` check.
- **Private writes.** 87.6 ns against 0.8 (measured), and a private write drops TYPES
  (parent spec section 10).
- **Rows for privates-only classes** (1b open choice 3, plan `:2651-2656`). Unchanged here:
  they have word 0 and take case 1. Whether a row now pays is a separate measurement.
- **Baseline-tier arm**; a helper-side table behind the arm (5.9); two-phase classes with a
  private (1b follow-up 4); `static` privates, private methods and accessors; derived-class
  initialization as such (an initializer function's hidden defines get the arm with case 1
  only).
- **Unexplained in the generic define** (section 11): worth an issue, since baseline and
  every miss still pay it.

## 11. Risks and what is not verified

Risks.

- **The word rule is not the prototype's.** Section 5.4's rule was not built; its speed is
  guessed equal to the measured whole-word compare.
- **A hand-written twin of D6.** Case 2 restates one branch of `NightAddPropCheck`. If that
  function changes, the arm must change with it. Mitigation: the helper-versus-arm word
  fixtures, and a comment at both sites naming the other.
- **Pairing by MIR shape** (6.1) can be broken by a later pass. It then costs speed, and the
  census gate shows it.
- **H3's offsets** (6.2).
- **Thrash** on twice-evaluated classes and megamorphic sites (5.9): bounded, not measured.

Not verified.

- **Pre-barrier on the inline shape store.** The arm overwrites the shape word without a
  pre-write barrier, as `init_field` and `init_prop_inline` do. An argument was sketched and
  not checked against the engine: the row's shapes were obtained by the engine in the
  current GC cycle through its own barriered transition, so they are marked for that cycle,
  and the old shape of the object being overwritten equals `row.old`. Whether the engine's
  incremental marking can observe the unbarriered store in any other way was not settled;
  the engine's own inline caches do barrier the shape store. If it is a defect it exists
  today in the two named arms.
- **Shape-tree determinism for private keys.** That (old shape, private-name key, hidden
  flags) maps to one new shape, independent of the object's word, is read from the hook's
  contract (`engine:include/js/ExternalCompilerHooks.h:104-113`) and from `NightShapeForAdd`
  declining hidden flags, not from the engine's source. The named rows rest on the same
  property; the prototype ran 28M replays per program with 0 exits.
- **The first private field of an object costs about 100 ns more** than later ones on head
  (Kpriv1 - K0 = 275; (Kpriv4 - Kpriv2) / 2 = 171). Inside the generic define; cause not
  found. Gone with the arm (36 and 37).
- **Objects with a class word pay about 50 ns more per generic define** than word-0 objects
  (P2). The add hook is 12 to 20 of it; the rest was not found. Gone with the arm.
- **No profile.** No `perf` on the host and no engine source in the repository: every
  number is a difference between builds, and the inside of `JS_DefinePropertyById` (100 to
  125 ns) is not split.
- **Timing conditions.** Three pinned streams at once on a shared host, 3 or 4 passes;
  differences under about 20 ns per construction on private programs are noise.
- **Prototype coverage.** The prototypes passed the 167 night tests in the AOT lane only;
  the interpreter lane, jit-tests and jstests were not run on them. The check arm and the
  pairing rule were not prototyped at all: PR 3's 1.05x is a stub's bound.
- **Non-plain receivers** miss by the populate's plain-object test: read, not run.
- **Baseline-heavy programs**: what they pay is not measured.
- **Snapshots with warm rows**: no flow that takes one was found; not exhaustively traced.
- **Line counts** are guesses anchored on the scratch diff.
- **Lpriv and P5priv are faster than their public twins with the arm** (0.94 to 0.97x):
  not investigated.
- **`docs/agents/org.md`** in this repository is still the stale copy (#101); this document
  followed yurtos-rules.

## 12. Questions decided by the user (2026-12-15, Gate 1 at `09cbfcb`)

The user approved this spec at `09cbfcb` with the proposed answers:

1. **The host hook rule (6.2): H3.** The check arm loads the engine's own
   `canAddPrivateElement` word and takes the helper when it is set. The two offsets must be
   pinned by `static_assert` against the engine headers; if they cannot be, the choice
   (H1 or H2) goes back to the user before PR 3 starts.
2. **PR 2 on its own** is held to its correctness gates and its census, with Priv/Pub
   reported; if the head measures above 1.50 the work stops and comes back to the user.
   The 1.25 gate applies after PR 3.
3. **The hint goes on the op (S4)**, not the word test in the row.
4. **Baseline gets neither arm nor fill (S5).** Not measured on baseline-heavy programs.
5. **The two unexplained costs of the generic define are not filed as an issue**: both
   vanish with the arm; the text stays in section 11.

## Appendix A. Measurements (2026-12-15)

### A.1 Method

Engine build `/home/user/nm-engine/build-p1b`, pointed at this worktree and rebuilt; the
rebuilt `js-inproc` has the same hash as the 1b head build (`19972d9de68313d8`). Variants
are scratch edits, never committed (`scratch-variants.diff`), each built to its own shell
under `/home/user/nm-logs/slice2/variants/`. The build directory was restored to a clean
build of the worktree head afterwards (same three hashes).

Harness: `timeS.sh` and `analyzeS.py` in `/home/user/nm-logs/slice2/`, modelled on 1b's
`time4.sh`: a fresh process per cell, variant and program order rotating per pass,
identities recorded at start and end, a log rejected unless every cell is present once with
status 0. Constructor programs: the 1b set (`1b-step0/r4/progs`) plus `K0`, `Kpub{1,2,4}`,
`Kpriv{1,2,4}` (n fields, then `this.a = a; this.b = b`). Loop programs time a method's
inner loop on one object (5M iterations). Numbers are the median over passes of each pass's
best of 7, in ns.

Limits. Matrices a, b and c ran at the same time, each pinned to its own core, 3 or 4
passes. The control `headchk2` (scratch sources with every variant off) differs from head
by at most 7 ns on the public programs and 21 ns on the private ones (medians of paired
differences; single passes by up to 75). The host is about 1.6x slower than the one the 1b
plan's tables came from; the ratios agree with 1b's head run (3.71x here, 3.80x there).

| Variant | What it changes | Sound? |
|---|---|---|
| `chk` | the check helper returns "absent" at once for `ThrowHas` | no (stub) |
| `c1` | the compiler emits no call for a `ThrowHas` check (constant false) | no (stub) |
| `hop2`, `lkp`, `v2id` | `HasOwnProperty`, the vouch's `lookupPure`, `JS_ValueToId` called twice | yes |
| `pure` | the check helper uses `lookupPure` on a plain object instead of `HasOwnProperty` | prototype |
| `def` | option B: `night_runtime_init_elem` replays a cached (old shape, symbol) -> (new shape, slot) transition through `NightTryInitAddTransition`, vouched | prototype |
| `defapc` | `def` with one more `NightAddPropCheck` call per replay | yes |
| `l1` | option B2: `def`, and the lowering of the hidden `js.rt.initelem` replays the site's row inline (shape, symbol and whole class word compared; slot, shape and word stored) | prototype |
| `c2`, `rd` | no call for a `ThrowHasNot` check (stub); a (shape, symbol) -> slot cache in `get_elem_pure` | stub; prototype |

The prototypes pass the 167 local night tests in the AOT lane (`night-l1all.log`), and the
exit census of Priv, PrivSum, W3priv, P2 and Lpriv reads 0 exits taken on `def` and `l1`.
That is a sanity check of a prototype, not a gate. The census was seen to fail once for the
right reason: the first `def` build replayed without the vouch, lost TYPES (word `80060003`
against `80070003`) and exited at `guard.ctor` on every construction.

### A.2 Where the time goes

Matrix a (`timingS-a.log`, 240 cells), ns per construction:

| Program | head | chk | c1 | def | c1def | l1 | l1c1 |
|---|---|---|---|---|---|---|---|
| K0 (no fields) | 154.6 | 151.9 | 152.1 | 154.0 | 152.0 | 154.1 | 150.3 |
| Kpub2 | 159.7 | 162.3 | 162.2 | 165.2 | 162.7 | 170.7 | 169.6 |
| Kpriv1 | 429.1 | 402.0 | 385.6 | 271.9 | 230.1 | 190.4 | 157.6 |
| Kpriv2 | 623.7 | 541.7 | 540.5 | 346.2 | 284.8 | 225.5 | 169.8 |
| Kpriv4 | 965.4 | 850.4 | 804.3 | 522.6 | 386.9 | 298.7 | 172.0 |
| Pub | 165.1 | 161.0 | 163.0 | 170.3 | 173.1 | 165.1 | 161.1 |
| Priv | 602.2 | 558.6 | 529.1 | 350.7 | 284.0 | 227.5 | 166.5 |
| W3pub | 156.5 | 150.8 | 162.8 | 150.9 | 153.6 | 152.3 | 149.3 |
| W3priv | 611.4 | 532.3 | 511.0 | 321.7 | 245.7 | 227.5 | 154.8 |
| P2 (word 0) | 408.3 | 351.8 | 333.0 | 252.9 | 190.4 | 197.4 | 139.0 |

Per private field, from the paired differences (range over Priv, Kpriv4 and W3priv; P2
apart). All measured; the last column says how firmly.

| Part | ns per field | How obtained | Reliability |
|---|---|---|---|
| Whole gap to the public twin | 203 to 227 (P2: 131) | Priv - Pub, W3priv - W3pub, Kpriv4 - K0 | measured |
| Presence check, call and body | 38 to 44 (P2: 42) | head - `c1` | measured; stub |
| of it, the helper's body | 25 to 38 | head - `chk`; cross-check `hop2` - head, 8 to 18 for one more `HasOwnProperty` | measured, noisy |
| of it, the call | 0 to 13 | `chk` - `c1` | difference of two noisy numbers |
| Generic define, over a cached replay in the same helper | 111 to 143 (P2: 79) | head - `def` | measured; prototype |
| of it, `JS_ValueToId` | under 5 | `v2id` - head, inside the noise | measured |
| of it, the vouch's `lookupPure` | 6 to 11 | `lkp` - head | measured, noisy |
| of it, `JS_DefinePropertyById` minus the raw slot and shape write | about 100 to 125 | remainder | **not split** |
| Define helper call with the replay inside | 48 to 60 (P2: 29) | `def` - `l1` | measured; prototype |
| of it, the add hook `NightAddPropCheck` | 12 to 20 | `defapc` - `def` | measured |
| Environment reads of the name, `guard.ctor` after the defines, the inline arm | under 5 per construction, all together | `l1c1` - public twin | measured as a remainder |

- The parts add up: 40 + 127 + 55 is about 222, against a gap of 203 to 227 (stubs are not
  strictly additive).
- The `guard.ctor` re-guard is not a cost: with the define inline and the check stubbed,
  Priv is within 6 ns of Pub and W3priv within 6 ns of W3pub, guard included.
- A "pure" check helper gains nothing measurable: `l1pure` - `l1` is -11 to +5 ns per
  construction.

### A.3 The 1b programs

Matrix c (`timingS-c.log`, 270 cells); ratios are medians of per-pass ratios:

| Variant | Priv | Pub | Priv/Pub | PrivSum/PubSum | W3priv/W3pub | P2/Q |
|---|---|---|---|---|---|---|
| head | 625.2 | 163.6 | 3.71 (3.41 to 3.99) | 4.51 | 3.76 | 2.83 |
| `def` (option B) | 346.5 | 166.5 | 2.08 (1.93 to 2.12) | 2.84 | 2.05 | 1.72 |
| `l1` (option B2) | 224.8 | 162.8 | **1.37** (1.34 to 1.49) | 2.02 | 1.49 | 1.26 |
| `l1c1` (B2, no check call) | 170.8 | 162.5 | **1.05** (1.04 to 1.10) | 1.71 | 1.00 | 0.92 |

- PR 2, per field: 168 to 200 ns of the 203 to 227 (`l1` is a working prototype, so this is
  an expected value and not only a bound).
- PR 3, per field: 27 to 37 ns more as an upper bound (`l1` - `l1c1`; the stub removes the
  check entirely).
- Both: the public twin. Priv 166.5 against Pub 161 to 165 in matrix a; Kpriv4 172 against
  K0 152.

### A.4 Reads, writes, calls (for the follow-up)

Matrix r (`timingS-r.log`, 234 cells, ran mostly alone), ns per loop iteration:

| Program | head | pure | c2 | rd | c2rd |
|---|---|---|---|---|---|
| RdNone (empty loop) | 0.9 | 0.8 | 0.9 | 0.9 | 0.9 |
| RdPub (`this.x`) | 1.3 | 1.4 | 1.5 | 1.4 | 1.5 |
| RdPriv (`this.#x`) | 43.7 | 37.7 | 25.8 | 29.9 | 12.6 |
| CallPub (`this.g()` reading `x`) | 91.1 | 89.3 | 92.4 | 87.8 | 89.0 |
| CallPriv (`this.g()` reading `#x`) | 134.0 | 128.9 | 115.5 | 119.0 | 101.0 |
| WrPub (`this.x = i`) | 0.8 | 0.9 | 0.9 | 0.9 | 0.9 |
| WrPriv (`this.#x = i`) | 87.6 | 83.4 | 88.1 | 88.9 | 88.1 |
| MPub (`this.m(i)`) | 90.9 | 92.8 | 87.9 | 88.0 | 87.6 |
| MPriv (`this.#m(i)`) | 45.6 | 40.5 | 45.1 | 47.0 | 45.7 |
| InPub (`'x' in this`) | 20.6 | 20.2 | 19.9 | 19.9 | 20.5 |
| InPriv (`#x in this`) | 18.3 | 12.1 | 18.8 | 18.9 | 19.1 |

- A private method call is cheaper than a public one here (46 against 91 ns); why the
  public call costs 91 ns was not looked at and is not a private-name cost.
- `#x in o` is at parity with `'x' in o`.
- In PrivSum the two private reads are about 130 ns of 760 on head (PrivSum - Priv against
  PubSum - Pub, matrix c), about 65 ns each in that context.

## Appendix B. Evidence

`/home/user/nm-logs/slice2/`: `timingS-{a,b,c,r}.log` and `analysisS-*.log`; `variants/`
(one shell per variant) and `build-*.log`; `scratch-variants.diff` (the prototype);
`census-{def,l1}-*.log`; `night-l1all.log`; `K0.head.mir`, `Kpub1.head.mir`,
`Kpriv1.head.mir`, `PrivSum.head.mir`; `gen.sh`, `progs/`, `timeS.sh`, `analyzeS.py`,
`buildv.sh`, `buildc.sh`, `buildl.sh`; `aborted-timingS-m1.partial.log` (a first serial
run, stopped for time, unused).

Read for this revision and run on the clean build, not kept as evidence: the shell has
`gc`, `minorgc`, `startgc` and `gcslice` and no `gczeal`; two evaluations of one class
through one constructor site end with the same class word (`000b0001`).
