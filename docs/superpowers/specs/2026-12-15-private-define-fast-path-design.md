# Fast private-field define on the constructor path: slices 2 and 3 of #53

Date: 2026-12-15. Issue: YurtOS/nightmonkey#53. Status: **design, revision 4**. Revision 1
was approved by the user at Gate 1 (`09cbfcb`, answers recorded at `d5f30af`). It has since
had three review rounds: round 1 on `d5f30af`, answered by revision 2 (`b024486`); round 2
on `b024486`, answered by revision 3 (`8f303bf`, `af991a2`); round 3 on `af991a2` (one
approval with nits, two requests for changes), answered here. The "Review log" at the end lists every
finding. Nothing is implemented. Nothing in this revision waits for the user: the open
points of revision 2 were decided on 2026-12-15 (section 12). **The user approved
revision 4 at `6748e27`** (Gate 1 again, after review). Two decisions made after that
approval, on 2026-12-15 and 2026-12-16, are recorded in section 12 (items 12 and 13) and
in the sections they touch (3, 5.6, 6.2, 8.2, 9, 11); "After the approval" at the end of
the review log lists the edits. Item 14 of section 12 is not a decision of the user's but
a default of the coordinating session, reported to the user (section 9, PR 3 task 2). Two
more decisions of the user, made on 2026-12-16 after PR 2's first measurement, are items 15
and 16 of section 12; each edit for them (5.2, 5.5, 5.9, 8.4) is marked "Amended after
approval (2026-12-16, user decision)". The work is now **three
PRs**: a small census-tooling PR, then PR 2, then PR 3. Base: `yurt` at `3a3e6b6` (steps H,
K, T, 1a, 1b and the #83 fix); every `file:line` is to that tree, paths relative to the
repository root.

Two engine sources are cited:

- `engine:<path>`: the headers of the pinned release `engine-v161.0-5`
  (`engine/ENGINE_RELEASE`).
- `ff:<path>`: the Firefox 161.0 engine source, `js/src` unless the path starts with
  `js/public`, in the checkout the release is built from (the release's base commit
  `9c70d5d48c` plus the patch queue, at `9a5d515908`). That checkout is at least one patch
  behind release `-5` (its `ExternalCompilerHooks.h` lacks the newest hook), so a `ff:`
  line number is to that checkout; the headers cited here (`vm/JSContext.h`, `vm/Runtime.h`,
  `gc/Cell.h`, `gc/GCRuntime.h`, `js/public/Context.h`) are byte-identical to the pinned
  ones. No `.cpp` file can be compared with the release's binary: **read, not run**.

Parent spec: `2026-12-08-private-name-ctor-layouts-design.md` (its "Slice 2 outline" and
"Slice 3 outline", `:1274-1308`, and its gate, open question 1, `:1373-1374`). This document
replaces both outlines. It also answers the 1b plan's follow-up 7 (profile before sizing
slice 2; `plans/2026-12-12-private-name-ctor-layouts-1b.md:2730-2736`).

Every factual statement is one of: **measured** (a timing or census run of 2026-12-15,
Appendix A), **read** (from the code or the engine sources above, not run), **guessed**.
A number about PR 2 or PR 3 as designed here is a **projection** from a prototype that
differs from the design (section 11 lists how); only the prototypes were measured.

## 1. Summary

- A private field costs 203 to 227 ns more than a public one per construction on the
  measurement host (measured). About 125 ns is the engine's generic define, about 55 ns the
  rest of the define helper call, about 40 ns the presence check. Nothing else is above 5 ns.
- **PR 2 (slice 2, decided: option B2).** The lowering of the existing `js.rt.initelem`
  private define first tries the site's own cache row inline: old shape, the actual key
  symbol and a class-word rule are compared, then slot, shape and word are written. On a
  miss it calls today's helper, which fills the row. No new MIR opcode, no fail edge, no
  resume rule. A prototype of this shape measured Priv/Pub 3.71x to **1.37x**. About 240 to
  320 production lines (guessed), seven tasks (section 9).
- **A tooling PR first (decided).** The census checker, the test runner and the slow-call
  record gain what is needed to assert, in a committed test, that one given site took the
  inline arm (section 8.1). About 10 compiler lines and about 170 lines of tooling and
  its tests, two tasks.
- **PR 3 (slice 3, decided: stacked on PR 2, no `guard.private_absent` op).** The
  `CheckPrivateField ThrowHas` before a private define is answered `false` from the define's
  row: a hit on (shape, key) proves the key absent. With the check removed entirely (an
  unsound stub, as a bound) Priv/Pub measured **1.05x**. About 70 to 100 production lines
  (guessed), 4 tasks. Its rule for the engine's `canAddPrivateElement` host hook is
  **decided again** (section 6.2): the rule approved at Gate 1 could never take the fast
  path, because the engine installs a default hook.
- **What the reviews changed.** The site rows are emptied at the start of every
  collection's marking, from a hook the engine cannot skip, and a row is filled only across
  an idle collector (section 5.7; this closes memory-safety holes of revisions 1 and 2 and
  costs nothing on a hit). The ABI version is bumped in PR 2 and in PR 3. The helper's
  signature is split from a sibling's. The hint on the op is validated against the module's layout. A
  committed test mechanism now asserts that the arm ran. Several fixtures whose mutants
  could not be killed are replaced.
- The parent's gate, Priv within 1.25x of Pub, is a **target pending measurement**: it is
  expected from PR 2 and PR 3 together, not from PR 2 alone, and no build of this design
  has been timed.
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
   consumer learns which private name an object has, or lacks, from its layout;
4. the garbage collector's invariants hold: compiled code stores no pointer the engine
   would have put behind a barrier while a barrier is required, and compares or stores no
   address of a cell the collector may have freed or moved (section 5.7).

JavaScript semantics follow ECMAScript and the pinned engine (`AGENTS.md`); there is no
Linux interface here. Consumers: guest programs with private fields in base classes whose
constructors have the supported shape of the parent spec (section 1 there).

**Severity.** Minor: a speed defect on a supported shape, no wrong result. It is the
remainder of #53's goal ("about public-field speed").

**Target.** The parent's gate (`:1373-1374`): **Priv <= 1.25 x Pub in the same run**, after
PR 3, on the harness of section 8. It is a target pending measurement. What supports it: the
prototype of PR 2 measured 1.37x (range 1.34 to 1.49 over passes) and the stub that removes
the check measured 1.05x; a real check arm keeps three compares and three loads, so 1.05 to
1.12 after PR 3 is a guess. PR 2 alone is expected to miss 1.25x and is held to its
correctness gates, its census and a **stop at 1.50** (decided, section 12).

## 3. Decisions

"Decided" is the user's decision; the date is 2026-12-15 unless noted.

| # | Decision | Status |
|---|---|---|
| U1 | Slice 2 is option B2: an inline arm in the lowering of the existing op, keyed by the site's own row; the helper fills the row through a dedicated populate. No new MIR opcode, no fail or resume edge. Options A and B are rejected (section 9). | decided |
| U2 | Slice 3 is a second PR stacked on slice 2: the paired `CheckPrivateField ThrowHas` is answered from the define's row. No `guard.private_absent` op. | decided |
| U3 | Read-side work (private reads and writes) is out of scope; follow-up with numbers. | decided |
| S1 | The key lives in the site row, at the word the named rows use for prototype pointer 0. | decided with the Gate 1 approval |
| S2 | The arm compares the **actual key symbol**. The layout contributes only which word bit to set (case 2). | decided with the Gate 1 approval |
| S3 | Two class-word cases are inline; every other word goes to the helper (section 5.4). | decided with the Gate 1 approval |
| S4 | **The hint stays on the op** (decided at Gate 1, and again on 2026-12-15 after both review rounds raised the two-owner question of section 7). The op carries an optional `(K, i)`. The **receiver** part is a prediction, checked at run time on the object. The **layout** part (entry `i` of K is opaque) is a fact the lowering checks against the module's layout and refuses to lower without (5.2). | decided twice; the check is new in revision 2 |
| S5 | The helper learns the site through a new `cacheIdx` argument, as `night_runtime_init_prop` does. Baseline passes "none": it gets neither the arm nor the fill. | decided (Gate 1, question 4) |
| S6 | The check's arm finds the define's row through the one row allocator of 5.1; the pairing is a lookup aid and carries no proof (section 6.1). | decided with the Gate 1 approval; the allocator is new in revision 2 |
| S7 | Host hook rule: the fast path runs only while the engine's hook word holds the engine's own default callback; any other value goes to the helper, which runs the hook. No baked engine offset. | **decided again** after review round 1 (section 6.2); replaces the Gate 1 answer |
| G1 | The site rows are emptied at the start of marking from the runtime's existing root-tracing hook, and a row is filled only when no collection was in progress before the define, none is after it, and the generation is unchanged (section 5.7). The arm itself tests nothing about the collector. | proposed in revision 2, changed in revision 3 as the coordinating session directed (an invalidation point that cannot be skipped, at the purge's owner); moved from a new root tracer to the existing hook in revision 4 |
| V1 | `NightAotAbiVersion` is bumped in PR 2 (a new region-shape constant) and in PR 3 (two words in the host-constant block that compiled code reads, and the blocks that move behind them; 6.2). | required by the repository's rule (`runtime/NightRegionShape.h:34`, `AGENTS.md`); revision 3 |
| T1 | The census tooling is a small PR of its own ahead of PR 2: three PRs. | decided (2026-12-15) |
| T2 | ~~If no JavaScript route can force a collection inside the fill, a one-shot switch in the helper, compiled only under the test-hooks build flag, is allowed.~~ **Replaced on 2026-12-16 (section 12, item 13): no test-only switch and no second runtime library.** The fill rule is tested by the predicate's truth-table unit test only (8.2). | decided (2026-12-15), replaced (2026-12-16) |
| P1 | B2 is about 3.5x the smallest sound option B, over the 3x rule, for the reason in section 9. | **reported to the user**, no objection so far; not recorded as approved |

## 4. Common ground (read)

- **The pair.** Bytecode: `CheckPrivateField ThrowHas; Pop; <value>; InitHiddenElem`. MIR
  today, from the dump of `class Kpriv1 { #x = 0; constructor(a, b) {...} }`
  (`/home/user/nm-logs/slice2/Kpriv1.head.mir:82-88`):

      js.rt.checkprivatefield v1, v19 0, 3 -> ok_clean b6(v20), ok_dirty b6(v20), err b7
      b6(v20: val{boolean}):
        ...
        js.rt.initelem v1, v19, v24 1 -> ok_clean b8, ok_dirty b8, err b9

  The first immediate of the check is its throw condition: 0 is `ThrowHas` (throw if the
  key is present: an initialization), 1 is `ThrowHasNot` (a read or write), 2 is
  `OnlyCheckRhs` (`#x in o`) (`ff:vm/ThrowMsgKind.h:32`). All three print with the same
  mnemonic. Builder: `compiler/src/wasm/mir/build/op_misc.rs:85-97` (check),
  `build/op_objects.rs:91-110` (define, then `ctor_note_private_add`,
  `build/ctors.rs:244-276`). Lowering: `compiler/src/wasm/mir/lower/inst_runtime.rs:56-76`
  and `:304-307`, both ending in the generic `js_call` (`:314`, `lower/calls.rs:150-166`),
  whose success edge is chosen by the stamp epoch (`lower/rooting.rs:474-489`). After the
  defines the next constructor store re-guards the hinted receiver with `guard.unbox.obj` +
  `guard.ctor` (`build/ctors.rs:316-335`, lowering `lower/inst_construct.rs:199-224`).
- **Two ways the engine emits a field sequence.** Which one a class gets decides what a
  test can observe, so both are described.
  - *The inlined sequence.* The fields are emitted directly in the constructor, before its
    body, when all of these hold: the pref `experimental.inline_simple_field_initializers`
    is on; the class has no base class, no private methods and no instance decorators; its
    constructor is compiled with the class, not lazily; **every** instance field has a
    plain or private name (not computed, not index-like) and a number literal as its
    initializer; and there are at most **eight** instance fields
    (`ff:frontend/Parser.cpp:8052-8068`, `:8781-8805`; `ff:vm/SharedStencil.h:807`;
    `ff:frontend/BytecodeEmitter.cpp:11099-11129`). For a private field the check comes
    first, then the literal, then the define. No JavaScript runs between two fields, and
    one field that fails the conditions, a ninth field, or a base class moves the **whole**
    sequence to the other form. The dump above is this form, and the constructor-path hint of 5.2
    was only ever observed on it.
  - *The initializer function.* Otherwise the fields run in a separate function that the
    constructor calls. There a private field evaluates its **initializer expression first**,
    then makes the check, then the define (`ff:frontend/BytecodeEmitter.cpp:4692-4704`,
    `:4746-4751`; `ff:frontend/PrivateOpEmitter.cpp:196-241`). So with `#x = f()`, `f` runs
    before a double initialization is detected, in the interpreter as well.

  In both forms, and in the third place the engine emits a `ThrowHas` check (the brand of a
  class with private methods, `ff:frontend/BytecodeEmitter.cpp:11076-11090`), the check is
  followed by its define with nothing but stack moves or a constant between them
  (`ff:frontend/PrivateOpEmitter.cpp:40-62` is the only other emitter of `ThrowHas`, and it
  is the one `:224` calls). Bytecode from this engine therefore has no `ThrowHas` check
  without its define.
- **Helpers.** `night_runtime_init_elem` (`runtime/NightRuntime.cpp:4686-4742`): the define
  runs under `AutoVouchedStore` when the key is a private name and the receiver is a
  **plain object**, extensible, without the key (`:4737-4741`); "vouched" below means this
  predicate held. `night_runtime_check_private_field` (`:6622-6662`): the host hook first
  (`:6638-6645`), then `HasOwnProperty`, then the throw.
- **Site rows.** Each property site owns `INLINE_IC_STRIDE` = **128 bytes** of linear
  memory: four 20-byte inline ways for reads and writes, then a 48-byte add-transition row
  (`runtime/NightRegionShape.h:50-53`, `compiler/src/wasm/mir/abi.rs:387-389`; the region is
  sized as sites times the stride, `compiler/src/wasm/mod.rs:2391`). The transition row
  holds old shape, new shape, slot byte offset, absolute slot and four (prototype pointer,
  prototype shape) pairs (`abi.rs:377-380`, `:401-407`). Site indices come from one
  module-wide counter, `next_prop_cache()` (`compiler/src/wasm/translate.rs:910-912`). The
  runtime reaches a row only through its index (`InlineTransRow`,
  `NightRuntime.cpp:802-807`). A hidden-define site has no row today.
- **Who empties rows.** Two owners, neither interprets a word.
  `NightPurgeMovableCaches` (`NightRuntime.cpp:3825-3836`) zeroes the whole region and
  adds one to the generation word that `InlineGen(cx)` reads (`:808-810`, `:3827-3829`); it
  runs from the garbage collector's slice callback at the begin and the end of every
  collection and at the end of each slice of a shrinking one (`:3952-3958`), and from
  `NightClearCaches` (`:3915-3916`). Separately, the minor-collection callback zeroes every
  transition row when one of them held a nursery prototype pointer (`:4004-4012`); it does
  not change the generation. A zeroed row matches no live shape (`abi.rs:363-364`). The
  slice callback can be skipped by the engine and replaced by an embedder; section 5.7
  adds a third purge point for the site rows that cannot.
- **The add hook and the store mask.** The engine calls `propertyAdded` only for an object
  whose class word is nonzero (`engine:include/js/ExternalCompilerHooks.h:100-103`); it is
  `NightAddPropCheck` (`runtime/NightHooks.cpp:98-102`, `NightRuntime.cpp:7796-7897`). That
  function clears CLOSED on a stamped word (`:7799`, `runtime/NightObjectWord.h:118-125`)
  and returns at once without SLOTS (`:7801-7803`); with SLOTS, a private key at an opaque
  entry of the receiver's own row keeps SLOTS and, under the sentinel (the word of an
  object still under construction), sets the entry's bit (rule D6 of the parent spec,
  `:7847-7850`, `:7887-7892`). Under the vouch every engine-path store clears RANGES and
  nothing else (`AutoVouchedStore`, `NightRuntime.cpp:2354-2376`; masks at
  `NightObjectWord.h:92-93` and `engine:include/js/ExternalCompilerHooks.h:94-99`).
- **Slot placement.** `NightShapeForAdd` returns without placing anything unless the flags
  are the default data-property flags (`NightRuntime.cpp:7700-7703`); a hidden define is not
  enumerable, so the engine appends it at the slot span.
- **Symbols.** `JS::Symbol` is a tenured cell (`engine:include-private/vm/SymbolType.h:69`)
  whose alloc kind is neither nursery-allocable nor compacted
  (`engine:include-private/gc/AllocKind.h:100`). PR 2 pins it with a `static_assert`.
- **The host hook.** `cx->runtime()->canAddPrivateElement`
  (`engine:include-private/vm/Runtime.h:477`) is **never null by default**: the runtime's
  constructor sets it to the engine's own `DefaultHostEnsureCanAddPrivateElementCallback`
  (`ff:vm/Runtime.cpp:77-78`, `:101`), which returns true for anything that is not a proxy
  and throws for a proxy whose handler asks for it (`ff:proxy/Proxy.cpp:1042-1057`; the
  header says the same, `engine:include/js/Context.h:92-96`). An embedder may replace it at
  any time through `JS::SetHostEnsureCanAddPrivateElementHook`
  (`engine:include/js/Context.h:99-100`, `ff:jsapi.cpp:2049-2052`). The interpreter calls
  whatever is installed, for `ThrowHas` only, before the presence test
  (`ff:vm/Interpreter-inl.h:549-556`). Nothing in `runtime/`, `shell/`, `compiler/`,
  `nightmonkey/`, `guest/` or `wasm-jit-runner/` installs one (grep), so today the word
  holds the default.
- **Precedent for an inline add that skips the add hook.** `init_prop_inline` sends a
  receiver whose word holds SLOTS or CLOSED to the helper, because the add hook "does
  nothing while the receiver's word holds neither" (`lower/construct.rs:457-490`).
  `init_field` replays a named add inline under a proven constructing type and writes the
  word itself (`lower/props.rs:651-738`).

## 5. PR 2: the inline define

### 5.1 The row, and who allocates it (S1)

A hidden-define site owns one site index. Its 48-byte transition row has a layout of its
own; the four ways of the stride are unused (80 bytes per site, accepted: the alternative
is a second region with its own purge).

| Offset | Word | Constant |
|---|---|---|
| +0 | old shape (written last; 0 = empty) | `IC_TRANS_OLDSHAPE` |
| +4 | new shape | `IC_TRANS_NEWSHAPE` |
| +8 | fixed-slot byte offset of the new property | `IC_TRANS_SLOTOFF` |
| +12 | absolute slot | `IC_TRANS_ABSSLOT` |
| +16 | **the key: the private-name symbol's cell address** | new, shared by `abi.rs` and the runtime through the region-shape header; **bumps `NightAotAbiVersion`** (5.5) |
| +20..+47 | zero | |

The row holds no class word and no layout id.

**Allocation has one owner.** The word at +16 is a symbol here and a prototype pointer in a
named row, so a row shared across kinds would be a memory-safety defect, not a missed
optimization. One lowering function, `private_define_row(define_inst)`, returns the site
index of a hidden `InitElem` instruction: it looks the instruction up in a map kept for the
function being lowered and, on first request, takes a fresh index from `next_prop_cache()`.
Rules:

- the key of the map is the lowered instruction, so the result does not depend on whether
  the define or its check (PR 3) asks first, nor on how often either asks;
- an instruction that inlining or any other pass copied is a different instruction and gets
  its own index;
- no other lowering calls this function, and this function is the only source of an index
  for a hidden define: a named add, an element site or another hidden define can never
  receive the same index.

Test (Rust, lowering level): one module with two hidden defines, a named add site and an
inlined copy of one of the defines has four distinct indices; asking twice, and in either
order, returns the same index.

### 5.2 The op and its hint (S4)

`RtOp::InitElem(attrs, ranges)` (`compiler/src/mir/ops.rs:265-269`) gains a third field, an
optional `(LayoutKey, i)`. Signature, effects (`mir/ops/effects.rs:196`), the three edges
and the exits are unchanged. The field is printed and parsed (round-trip test); a site
without it prints as today, so only private-define sites with a row change their dump text.

The field says two different things, and they are treated differently.

1. **A prediction about the receiver**: "when this define runs, the object is under
   construction for row K and has exactly the first `i` fields". Nothing may assume it. The
   lowering uses it only to choose which word test to emit (case 2 of 5.4), and that test
   is made on the object's actual word and the row's actual slot.
2. **A fact about the module**: "row K exists, has an early key, and its entry `i` is
   opaque (a private name's slot), with `i` below 16". No run-time compare can establish
   this: an object whose word names K and whose new slot is `i` looks the same whether
   entry `i` is opaque or a named field, and for a named entry the add hook would clear
   SLOTS where case 2 keeps it. So the **lowering checks it** before emitting case 2, on
   `self.mm.layouts` (the module's layout table, the one `init_field` reads at
   `lower/props.rs:667-673` and the runtime's table is installed from): K is in the table,
   `early_key(K)` is `Some` (`compiler/src/wasm/mir/stamp.rs:17-19`), `is_opaque(i)` holds
   (`compiler/src/mir/module.rs:81-83`) and `i < FieldSet::WORD_BITS`. A hint that fails
   any of the four is a compiler bug: the lowering returns an error, as it does for a
   `guard.ctor` of a layout with no early key (`lower/inst_construct.rs:200-201`), and the
   body is compiled by baseline. This holds for MIR from the builder, from the parser and
   after any pass. Negative test (Rust): parsed MIR whose hint names a real K with a
   **named** entry at `i` is rejected by the lowering; so is a hint with an unknown K and
   one with `i = 16`.

The prediction has one owner. The body of `ctor_note_private_add` up to its final test
(`build/ctors.rs:252-273`) becomes one function, "the entry of K this site's define adds",
used twice: for the op's field, on the receiver as it stands before the op, and, as today,
for the hint advance after the op's fence. Before the op the receiver is in one of two
forms, and the function accepts both, as `ctor_set` does (`build/ctors.rs:294-300`): a typed
object under construction (`Ty::Ctor(key, n, _)`), or a boxed value with a recorded hint
(`Ty::Val` with `ctor_hint`), which is the only form `ctor_note_private_add` sees today
because it runs after the op's fence (`:256-258`). The field is set only when the site's
`private_inits` id is entry `i` of K as ids, the module layout holds entry `i` opaque, the
receiver is predicted with exactly the first `i` fields, and `early_key(K)` exists.

**Amended after approval (2026-12-16, user decision; section 12 item 16): the typed form
(`Ty::Ctor`) of the function above produces no hint with today's builder, and stays.** Paths
are under `compiler/src/wasm/mir/`, lines at PR 2's head. The arm is
`build/ctors.rs:260`; the hint is taken from the function on the receiver as it stands
before the op (`build/op_objects.rs:108-112`). Read:

- A class constructor is never inlined, at a `new` or at a call
  (`build/calls/inline.rs:484-485`), so a constructor's own field sequence is always built
  in a standalone body (`inline_depth == 0`).
- In a standalone body the check that precedes every define keeps typed facts across its
  call only if the frame holds a published typed object (`Ty::Obj`); otherwise it keeps
  nothing (`js_keep`, `build/calls/emit.rs:162-169`) and the op is a fence. A constructor's
  `this` is never such an object: it is typed at entry only as what an inlining `new` or
  call passed (`build/entry.rs:349-374`; the formals and locals that follow, `:375-411`,
  start as plain values), and in a constructor it is left unguarded
  (`build/guards.rs:198-206`).
- A fence demotes a `Ty::Ctor` receiver to a boxed value with a recorded hint, the
  `Ty::Val` form (`demote`, `build/exits.rs:9-25`).

So the define of a private field that is an entry of a row always sees its receiver in the
`Ty::Val` form. The `Ty::Ctor` form does reach the function, through an initializer
function inlined into its constructor (`inline_depth > 0`, so the check keeps), but there
the site's private is no entry of the receiver's row and the function returns `None` with
or without the arm. Observed, not proved: seven fixture attempts
(`/home/user/nm-logs/slice2/pr2/task6/ctor-form/NOTES.txt`, c1 to c7), none of which
reaches a hinted define in that form. The mutant "the prediction ignores the `Ty::Ctor`
form" therefore survives every test. **The user decided to keep the arm and record why**:
it is the same two-form contract as `ctor_set`, it costs one match arm, and a builder that
later inlines class constructors, or keeps across the check in a standalone body, would
reach it with a row entry; dropping it then would lose the hint silently (a slow call, not
a wrong word). It is listed in the PR as a mutant survivor, covered by review.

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

**No store precedes the last compare**: steps 1 to 4 only load and compare, so a miss
leaves the object untouched and the helper sees exactly what it sees today.

Steps 5 and 6 are `init_field`'s (`lower/props.rs:705-725`) without the prototype hops and
without the hole fill: the populate admits no skip transition. The arm makes **no call that
can collect or throw**. Its one possible call is the post-write barrier's slow path
(`post_barrier`, `lower/props.rs:338-365`), taken for a tenured receiver and a nursery
value: a leaf helper that records a store-buffer edge, with no rooting and no error
handshake (`NightRuntime.cpp:1028-1042`). The arm tests nothing about the collector; why
that is sound is section 5.7.

On `miss` the lowering counts a slow call when the census is on (`slow_census`,
`lower/props.rs:148-170`; section 8 gives the record its text), then calls the helper
exactly as today, with the site's index as a new last argument.

### 5.4 The class-word rule (S3)

`w` is the receiver's word. Two cases are inline; every other word is a `miss`.

**Case 1: `w & (SLOTS | CLOSED | RANGES) == 0`: `w' = w`.** The helper path would change
nothing: for word 0 the engine calls neither hook; for a nonzero word `NightAddPropCheck`
clears CLOSED only on a stamped word that has it and returns without SLOTS, and the vouched
store clears only RANGES. Bit 19 is CLOSED on a stamped word and an early-key bit under the
sentinel; testing it in both readings sends some constructing words without SLOTS to the
helper, which is correct and costs nothing that matters (such an object is off the layout
path already). CLOSED is set only together with SLOTS (`NightObjectWord.h:105-107`), so on
every reachable **stamped** word the CLOSED bit of this mask is implied by the SLOTS bit; it
stays in the mask so that the rule does not rest on that invariant. Under the sentinel the
bit is not redundant in the same sense: there it is a key bit, and dropping it from the mask
would let some keyed words without SLOTS hit instead of miss. The resulting word is the same
either way (`w' = w` is what the helper leaves), so only the number of slow calls differs. Word-0 objects, in particular
instances of privates-only classes, take this case.

**Case 2: the op has a validated `(K, i)` and `w & (SENTINEL | KEY_FIELD | SLOTS) ==
SENTINEL | early_key(K) << 18 | SLOTS` and `row.slot_off == FIXED_SLOTS_BASE + 8 * i`:
`w' = (w & ~RANGES) | 1 << i`.** This is what the engine path computes for this add, from
two owners:

- the add hook's rule D6 keeps SLOTS and sets bit `i`. Its inputs here: the word names row
  K and has SLOTS (compared); slot `i` is below K's own length, hence below the extension
  bound; the key is a private name (step 3 matched a key that only the private populate
  writes); entry `i` of K is opaque (checked by the lowering, 5.2); the slot is fixed (the
  populate caches fixed slots only). So the hook sets `pos = i`, keeps SLOTS and sets bit
  `i` (`NightRuntime.cpp:7847-7850`, `:7887-7892`);
- the vouched store's mask clears RANGES and nothing else (`NightRuntime.cpp:2354-2376`).

It is also exactly the word `init_field` writes (`lower/props.rs:714-723`).

Emitted without a hint, the arm has case 1 only.

**Why a rule and not a cached word.** The prototype cached the word before and after and
compared the whole word. That form rests on the add check being a function of the word
alone; the rule rests on the two engine-path owners named above and is a few instructions
different. Its speed is guessed equal, not measured (section 11). Section 7 says what ties
the rule to its two owners, and why a single owner was not chosen.

### 5.5 The helper, its signature and the populate

**Signature.** `night_runtime_init_elem` gains a last argument `cacheIdx` (`UINT32_MAX` =
none), mirroring `night_runtime_init_prop` (`NightRuntime.cpp:4620-4622`). Everything that
names the helper changes in the same commit:

| Where | Today | After |
|---|---|---|
| C++ definition and declaration | `NightRuntime.cpp:4686-4687`, `runtime/NightRuntime.h:756-757` | one more `uint32_t` |
| Wasm signature in the stub module | `init_elem_sig`, `compiler/src/wasm/translate.rs:3614-3625`, **shared with `night_runtime_init_elem_getset`** (`:3626-3632`) | two signatures: `init_elem_sig` with the new `i32`; `init_elem_getset_sig` with today's six parameters. The getter/setter helper, its C++ and its callers (`baseline/codegen/op_objects.rs:100-107`, `mir/lower/inst_runtime.rs:291-294`) do not change |
| Baseline callers | three: `InitElem`/`InitHiddenElem`/`InitLockedElem` (`op_objects.rs:57`), `InitElemArray` (`:65`), `InitElemInc` (`:72`) | each passes `u32::MAX` |
| MIR caller | one, for every attrs value: `inst_runtime.rs:75` | the site's index for hidden attrs, `u32::MAX` otherwise |
| Helper doc | `translate.rs:389-391` | updated |

**The ABI version is bumped in PR 2.** The key's offset is a new constant in the
region-shape header, and that header's rule is "a change here is an ABI change: bump
`NightAotAbiVersion`" (`runtime/NightRegionShape.h:12-34`; `AGENTS.md`, "Keep layout
constants, engine assertions, snapshot ABI checks and the C ABI synchronized"). The version
is one literal, 14 today (`runtime/NightRegistration.h:33`); the compiler's and the snapshot
reader's copies are generated from that header at build time (`compiler/build.rs:50`,
`snapshot/build.rs:36-49`), so each PR makes one edit, to that literal. Revision 2 said
no bump was needed and argued that an image from an older runtime would be refused when
the merged module is validated; that was the wrong owner. With the bump a mismatched pair
is refused where the repository refuses every such pair: by the snapshot reader
(`snapshot/src/registration.rs:84-85`) and by the runtime at install
(`runtime/NightLayoutTable.h:596-601`), before any code is emitted or run. This also covers
the helper's new parameter for this change. That the snapshot tool resolves helpers by
export name without comparing function types (`compiler/src/wasm/mod.rs:54-62`, `:841`) is
a general gap, filed as **#103**; this spec does not add a check for two helpers only.

**The fill.** When `cacheIdx` names a site and the define is vouched, the helper:

1. reads the generation `g0 = InlineGen(cx)`, whether a collection is in progress
   (`busy0`), the receiver's shape address and its shared slot span;
2. runs the engine define as today;
3. on success, calls the dedicated populate `NightPopulatePrivateDefine` (proposed name;
   beside the others in `runtime/NightInlineCaches.cpp`) with the rooted receiver, the
   rooted key, `g0`, `busy0` and the two values of step 1.

**Amended after approval (2026-12-16, user decision; section 12 item 15): a step 0, the
pre-check.** Before step 1 the helper asks whether the site's row already holds this
define: `row.old == shape(receiver)` and `row.key ==` the key's cell address, the arm's two
compares (5.3 steps 2 and 3). If it does, the helper **takes no sample and does not call
the populate**; step 2 runs as before. The predicate is a pure function,
`NightPrivateDefineRowHolds` (`runtime/NightSiteRows.h`, beside the fill rule, with a
truth-table unit case); `NightPrivateDefineRowHeld`, beside the populate in
`runtime/NightInlineCaches.cpp`, reads the two row words for it, so what identifies a
row's content stays with the row's owner. Soundness, as corrected in code review round 1
(2026-12-16): **a refusal writes nothing, and any permitted refill for this shape and key
would reproduce the held transition.** The skip is a refusal: it changes no row. The
populate it skips is not always a fill (if a collection starts during the define, the hook
empties the row and the populate would have refused), and a fill it would have made stores
the words the row has, because the same old shape and key give the same add (5.8) and the
populate writes nothing that does not follow from them (the new shape; the slot, which is
the old shape's span; zeroes). The fill rule, what a row may hold, the arm and the word
rule are unchanged. The reason is the failure mode "a
row that fills and never hits" of 5.9.

The populate writes the row only if **all** of the following hold; anything else leaves the
row as it was.

- *Collector rule (5.7).* `busy0` is false, `InlineGen(cx) == g0`,
  `JS::IsIncrementalGCInProgress(cx)` is false now, and the environment has a generation
  word at all. Between these tests and the
  last store to the row the populate makes no call that can collect.
- *Exact fixed-slot append.* The object is native with a shared (non-dictionary) shape
  before and after; new span = old span + 1; the new shape's last property is this key: a
  data property with a slot equal to the old span and **below the fixed-slot count**,
  writable, configurable, **not enumerable**.
- *No add side effect.* No `addProperty` class hook; not watched for property adds
  (`ff:vm/Watchtower.h:66-70`). No condition is needed for the engine's
  dictionary-conversion heuristic: the two conditions above exclude it (5.8). The populate
  neither tests nor asserts it; a comment at the append test states the fixed-slot
  argument (`runtime/NightInlineCaches.cpp:197-202`): a shared map holds one property per
  slot of the span, plus at most the slotless custom data properties of an array or
  arguments object, and the new slot is a fixed slot, so the span is below 16 and the map
  is far short of the 32 previous maps (256 properties) at which the engine first
  considers a conversion. (Amended in PR 2's code review, round 2: this item asked for a
  debug assertion on the old map's previous-map count. Round 1 deleted the one that was
  written: it named a member of the wrong class, and no build of this repository defines
  `DEBUG`, so it was never compiled.)

The shapes and the key are read from the rooted receiver and id after the define; the old
shape's address is the one read in step 1, which the collector rule proves is still that
shape's address. The row is written old-shape-last, as `FillTransRow` does
(`NightRuntime.cpp:911-926`). The populate does not walk prototypes (a define consults
none) and admits neither a fill nor a skip transition; `NightPopulateAddTransition` does
both and refuses non-enumerable properties (`NightInlineCaches.cpp:118-143`), which is why
it is not reused. The populate has no word condition: the row holds shape facts only.

The `static_assert` on `!IsNurseryAllocable(AllocKind::SYMBOL) &&
!IsCompactingKind(AllocKind::SYMBOL)` sits at the populate.

### 5.6 Tiers and lanes

| Path | PR 2 | PR 3 |
|---|---|---|
| MIR lowering (default, `--pipeline mir`, `--mir-stress`) | arm, then the helper with the site's index | check arm, then the helper |
| Baseline tier (`compiler/src/wasm/baseline/codegen/op_objects.rs:47-72`, `:115-123`) | the helper with `cacheIdx` none: **no arm, no fill**, today's behaviour | unchanged |
| Runtime helpers | `init_elem` fills the row on request; nothing else changes | `check_private_field` unchanged; the host-constant block gains the two hook words and the ABI version moves again (6.2) |
| Interpreter lane (`NIGHT_INPROCESS_OFF=1`) | no compiled code: unchanged | unchanged |
| Snapshot tool lane (`nightmonkey`) | same lowering; rows are not serialized | same |

Baseline gets nothing because the measured cost is in the optimized constructor, a baseline
arm would be a second implementation of the word rule, and option B's helper-side table
(which would serve baseline) is rejected. Not measured: what a baseline-heavy program pays.

Rows and snapshots: the tool claims the site region past the image's memory end when it
merges the compiled code into an existing image and records its address and length for the
runtime (`nightmonkey/src/main.rs:260-262`, `:698-699`), so no row has been written when an
image is made. The claimed range reads as zero: the tool places its serialized tables after
the cell regions and grows the image to cover them (`nightmonkey/src/main.rs:603-618`), and
growing an image fills the new bytes with zero (`nightmonkey/src/image.rs:48-55`); nothing
is written into the site region. Should an image ever be taken with warm rows, the
last collection before a snapshot is a shrinking one
(`runtime/NightSnapshotExtras.cpp:497-498`), which zeroes them.

### 5.7 The garbage collector: when a row may be filled, and why the arm needs no barrier

Revision 1 had two holes here, both real (read in the code; neither was ever observed):

1. *A stale address.* The helper read the old shape's address before the define and wrote
   it into the row after. The define can allocate and so can run a collection, including a
   compacting one that moves the shape; the purge that collection triggers runs **before**
   the helper publishes, so the row would name an address that may later belong to another
   shape. A receiver of that other shape would then hit the row and get a wrong shape and a
   store into the wrong slot.
2. *An unbarriered shape store on a weak row.* The arm overwrites the object's shape word
   directly. The engine's own setter runs a pre-write barrier on the old shape first
   (`engine:include-private/vm/JSObject.h:200-203`,
   `engine:include-private/gc/Cell.h:889-894`). During incremental marking that barrier is
   what keeps the collector's snapshot complete; and the row's shapes and symbol are raw
   addresses that keep nothing alive. Revision 1 argued that everything in a row was
   written after the collection's begin purge and is therefore marked. That fails: a
   collection does not start marking in its first step. It can return to the program in
   its *prepare* phase, before barriers are on (`ff:gc/GC.cpp:4481-4499`); a row filled in
   that window holds a shape no read barrier marked, the object that had it can die, and
   the arm would then store a shape the collector is about to free into a live object.

Revision 2 closed both with a fill rule that relied on the collector's *slice callback*
(`GC_CYCLE_BEGIN`, `GC_CYCLE_END`) for the purge. Review round 2 showed that this is not
enough: when the engine cannot record a slice in its statistics (out of memory in
`ff:gc/Statistics.cpp:1233-1238`) it sets a flag, skips the begin callbacks, **and skips
both end callbacks too** (`:1290-1306`), while the collection itself runs normally
(`ff:gc/GC.cpp:5145`). This is not a remote case: the record that must be appended is too
large for the slice list's inline storage (the list asks for eight inline entries,
`engine:include-private/gc/Statistics.h:258-281`, but the vector caps inline storage below
1024 bytes, `engine:include/mozilla/Vector.h:362-378`), and each collection frees the list
first (`ff:gc/Statistics.cpp:981-982`), so the **first** slice of every collection
allocates and can fail. A whole collection can then pass with no purge and no change of the
generation: warm rows would survive it, and a one-slice collection inside a define would
leave the fill rule satisfied with a moved address. So revision 3 moves the invalidation of
the site rows to a point the engine cannot skip.

**The two rules (G1).**

- **Purge at the start of marking, from the runtime's existing root-tracing hook.** The
  engine calls the external compiler's `traceRoots` hook from the context's own trace
  (`ff:vm/JSContext.cpp:1536-1548`), which every root trace of the runtime makes
  (`ff:gc/RootMarking.cpp:347-348`). The runtime's hook is `TraceRoots`
  (`runtime/NightHooks.cpp:174-182`): it looks the context's state up and does nothing
  without it. Inside that test it gains one step: when the state has its runtime part and
  the heap is in a major collection (`JS::RuntimeHeapIsMajorCollecting()`,
  `engine:include/js/HeapAPI.h:460-462`), call one new function,
  `NightInvalidateSiteRows`: add one to the generation word and zero the site region.
  Those are the first two steps of `NightPurgeMovableCaches`
  (`NightRuntime.cpp:3827-3836`), which now calls the same function for them, so the
  generation and the site region keep one owner; like those steps it does nothing until
  the region's addresses are recorded. The heap-state test is needed because the hook also
  runs in minor collections and when a heap is only being traced
  (`ff:gc/RootMarking.cpp:265-279`, `:299-306`). The new step writes linear memory only: it
  allocates nothing, reads no engine object and runs no barrier, so it is safe while the
  heap is busy. No tracer is registered and nothing has to be unregistered.

  *Lifetime.* Revision 3 registered a new root tracer for this. Review round 3 showed that
  such a tracer outlives the state it reads: the engine destroys the external compiler's
  state first (`ff:vm/JSContext.cpp:222-224`; `runtime/NightHooks.cpp:54-68` frees it,
  `ff:vm/ExternalCompilerHooks.cpp:44-50` clears the pointer), and only then finishes a
  pending incremental collection, before it removes root tracers
  (`ff:vm/Runtime.cpp:213-245`); a collection waiting in its prepare phase would have
  reached the start of marking and called the tracer on freed state
  (`NightRuntime.cpp:8192-8195`). The existing hook has no such window: after the state is
  destroyed its lookup finds nothing and it returns, and a context without state runs no
  compiled code (`runtime/NightHooks.cpp:50-51`), so nothing reads a row afterwards. The
  same holds when an embedder replaces the hooks on a live runtime: the engine destroys
  the state as part of the replacement (`ff:vm/ExternalCompilerHooks.cpp:23-41`). An
  activation can fail after the region addresses are recorded (they are stored at
  `runtime/NightRuntime.cpp:1640-1654`, and the install can still return false at
  `:1766-1783`; the caller keeps the descriptor, `runtime/NightInproc.cpp:328-334`). The
  step may then zero the site region and move the generation on a later collection. That
  is harmless: the regions were bounds-checked before the install began
  (`runtime/NightRegistration.cpp:423-431`), the site region is still empty, and no
  compiled code reads it. A state with no runtime part is skipped.
- **Fill only across an idle collector.** The helper reads the generation and whether a
  collection is in progress (`JS::IsIncrementalGCInProgress(cx)`,
  `engine:include/js/GCAPI.h:1022`) **before** the engine define. The populate writes the
  row only if (a) no collection was in progress before the define, (b) the generation is
  unchanged after it, and (c) no collection is in progress after it.

The arm is unchanged: it tests neither the generation nor the collector. The generation was
chosen over holding the old shape in a root because it is the existing owner of "the site
rows were emptied", the tables beside the rows already use it, and a root would keep the
address correct but would not say whether a collection passed.

**What this gives: a row is non-empty only while the collector is idle or in its prepare
phase; everything it names was live when it was filled and cannot have been freed, moved or
put behind a barrier since.** Call the collector *idle* when its state is `NotActive`. The
proof, with its sources; nothing in it depends on the statistics or on the slice callback.

1. *Every collection empties the rows when marking starts, before the program runs again.*
   The collector's state machine is entered only from `gcCycle` (`ff:gc/GC.cpp:5145`; the
   definition is at `:4434`) and holds the heap in the major-collecting state for the whole
   slice (`:4440`). From the prepare phase it reaches marking only through
   `beginMarkPhase` (`:4501-4510`). That function turns the zones' barriers on
   (`:3392-3393`) and then, in the same call, traces the roots (`:3439`), which traces the
   context and so calls the hook (`ff:gc/RootMarking.cpp:314-348`;
   `ff:vm/JSContext.cpp:1536-1548`). None of this consults the statistics. The exceptions
   are a runtime that is being destroyed (`ff:gc/GC.cpp:3430-3432`) and a context whose
   state is gone, after either of which no compiled code runs. So at the first
   moment the program can run with barriers on, every site row is empty and the generation
   has moved.
2. *No row is filled from then until the collector is idle again.* Rule (c): the predicate
   is the engine's own state test (`ff:gc/GCAPI.cpp:441-443`,
   `engine:include-private/gc/GCRuntime.h:493-495`), and the state stays non-idle from the
   first slice to the end of the collection (`ff:gc/GC.cpp:4648-4650`), across every return
   to the program. With 1: **rows are empty from the start of marking to the end of every
   collection.** A row can be non-empty only while the collector is idle, or in the prepare
   phase of a collection whose begin callback was skipped (when it is delivered, the
   existing purge empties the rows there as well).
3. *Nothing is freed, moved or marked while the collector is idle or preparing.* Sweeping,
   including its background part, is finished before the state returns to idle
   (`ff:gc/GC.cpp:3857-3858`, asserted again at the next start, `:5073-5079`). Compaction
   is a later phase of a collection, and it traces the roots again when it updates
   pointers (`ff:gc/Compacting.cpp:829`). The prepare phase selects zones, moves their
   arenas to the collecting lists and clears mark bits (`ff:gc/GC.cpp:3116-3147`,
   `:2930-2932`); it frees and moves no cell, and a zone in it needs no barrier, because
   the barrier flag follows the zone's marking states only (`ff:gc/Zone.cpp:231-249`,
   `ff:js/public/shadow/Zone.h:113-117`). Shapes and symbols are tenured, and a minor
   collection touches only the nursery.
4. *A fill names only cells that are live and at their current address.* If (a), (b) and
   (c) hold, no collection reached the start of marking between the helper's read of the
   old shape and the populate: the collector was idle at the read (a); a collection that
   started afterwards and got as far as marking moved the generation (1), which (b)
   excludes; one that started and is still preparing fails (c). A collection that started
   and was abandoned while preparing may have passed, and it freed and moved nothing (3).
   So the old shape's address read before the define is still that shape, and the new
   shape and the symbol, read after it from the rooted receiver and id, are live. The rule
   needs neither `GC_CYCLE_BEGIN` nor `GC_CYCLE_END`.
5. *Nothing a row names is freed or moved while the row is non-empty.* By 2 and 3. The
   symbol and both shapes may become unreachable while the row still names them; they then
   stay allocated until a collection sweeps, which is after its start of marking, where the
   row was emptied. **An address in a row is therefore never reused while the row names
   it.**
6. *The arm stores no shape while a barrier is required.* The arm stores only on a row hit;
   rows are non-empty only while the collector is idle or preparing (2), and no zone needs
   a barrier then (3). The engine's pre-write barrier does nothing when the flag is clear
   (`ff:gc/Cell.h:549-583`). So on every hit the engine's own `setShape` would have run no
   barrier either: the raw store is the same operation. A shape stored during the prepare
   phase is reachable from its object when marking takes its snapshot, like any other.

**The fresh slot is a separate argument.** The arm also writes the value without a
pre-write barrier. That needs no collector state at all: the slot is the one the transition
adds, it held no value the program could reach, and the engine's own add initializes it
without a pre-barrier too (`ff:vm/NativeObject-inl.h:606-620`). The post-write barrier, for
a nursery value in a tenured receiver, is `init_field`'s (by `row.abs_slot`, skipped for a
value that is statically a number).

**What would invalidate the proof.**

- *An engine that reaches marking, sweeping or compaction without tracing roots in a major
  collection first*, or that traces them before it turns barriers on and then returns to
  the program in between. Re-read items 1 and 3 at every engine bump.
- *The hook is replaced.* Replacing the external compiler hooks destroys the runtime's
  state with them (above), so no compiled code is left to read a row.
- *A build with the barrier verifier* (`JS_GC_ZEAL`): it turns barriers on outside a
  collection and changes the predicate of rules (a) and (c)
  (`engine:include-private/gc/GCRuntime.h:493-495`, `:664-669`). The pinned release is
  built without it (`engine:include/js-config.h:48`).
- No longer conditions, for the site rows: the slice callback being replaced or skipped,
  and a chained slice callback that runs compiled code at `GC_CYCLE_BEGIN` (a row it fills
  there is emptied at the start of marking).
- *Objects of another zone.* The rules do not look at zones, so they do not depend on the
  receiver being in the context's zone.

**Alternatives considered.**

- *A barrier test in the arm* (miss while `cx -> zone -> needsIncrementalBarrier` is set,
  as the named-property stores do before overwriting a slot, `lower/props.rs:320-322`,
  `abi.rs:268-270`, `runtime/NightInlineHeap.cpp:259-273`): two loads and a branch on every
  construction, and it covers marking only, not a row that outlives the sweep.
- *The engine's collection number checked on every hit* (it is incremented on every slice
  whatever the statistics do, `ff:gc/GC.cpp:5141`): sound for warm rows without a new
  purge point, but it costs a load of an engine field at a baked offset plus a row word
  and a compare on both kinds of hit, and one more baked engine offset. Not needed once
  the purge cannot be skipped.
- *The engine's begin/end collection callback* (`JS_SetGCCallback`): one slot, which the
  shell's testing functions and embedders replace (`NightRuntime.cpp:3941-3945`).

**What this does for the caches that exist today.** Every site row (the read and write ways
and the named add-transition rows) and every table that compares the generation now loses
its content at the start of marking whether or not the slice callback runs. That closes,
for those, the "callback skipped or replaced" part of **#102**. It does not close the rest
of #102: the other caches `NightPurgeMovableCaches` empties (the megamorphic tables, call
cells, allocation cells and the rest, `NightRuntime.cpp:3837-3906`) still depend on the
slice callback, because their purge also re-arms cells from rooted values and that was not
shown safe while the heap is busy; and the named rows are still **filled** without rules
(a) to (c) and replayed during the prepare window's aftermath as described in #102
(`NightRuntime.cpp:3445`, `:3479`, `:3483-3485`; `:4654`, `:4668-4671`, `:4676`; seeds at
`:3382`, `:4646`). This spec changes none of those paths.

**Cost: about 10 to 15 production lines, and nothing on a hit.** The new step runs once per
start of marking and once per compaction update. The remaining cost is that every private
define executed between the start of a collection and its end takes the helper, as on head,
and that the first define after each collection refills. How much of a run is spent inside
collections on the timed programs is **to be measured** in PR 2: the slow-call count of the
hidden defines of each timed program, against its executions (section 8.4). **Stop
condition:** if on any timed private program more than 1% of the hidden defines are slow
calls, or Priv/Pub is above 1.50, the work stops and returns to the user with the numbers.

### 5.8 Soundness, by the constraints of the parent outline

- **(old shape, slot, key).** Shape and key are compared on every hit. The slot comes from
  the row and is compared in case 2, the only place a slot fact is used (the word bit); in
  case 1 the word needs no slot fact.
- **Exact fixed-slot append only.** The populate, 5.5. A replay on another object of the
  old shape then writes one fixed slot and one shape word, which is all the engine's add
  does for that transition.
- **The same old shape and key give the same add.** Read in the engine's `addProperty`
  (`ff:vm/Shape.cpp:337-441`), in its order: the watch test reads object flags, which are
  in the shape (`ff:vm/Watchtower.h:66-70`, excluded by the populate); the dictionary
  conversion reads the shape's property map and can depend on mutable history only from 32
  previous maps on, each holding 8 properties (`ff:vm/PropMap-inl.h:188-209`,
  `engine:include-private/vm/PropMap.h:423`, `:634`). A row's old shape cannot be there:
  every property of a plain object has a slot (only the custom data properties of arrays
  and arguments objects have none, `engine:include-private/vm/PropertyInfo.h:138`), and the
  populate requires the new slot to be the old span and a fixed slot, so the object has
  fewer than 16 properties and at most two maps; the external
  placement hook declines hidden flags (`NightRuntime.cpp:7700-7703`); the new shape is then looked up or built from the old
  shape's base, fixed-slot count, map and flags and the key; the object gets the shape and
  one initialized slot (`ff:vm/NativeObject-inl.h:606-620`); the add hook runs for a nonzero
  word (5.4 replays it). Two calls can return different shape *objects* for the same
  transition only if the first was collected in between, and a row does not live across a
  collection (5.7).
- **What the old shape pins.** Class (plain object: no proxy trap, no resolve or
  `addProperty` hook), fixed-slot count, object flags (extensible, not watched) and the
  property list, so the key's absence. These are the vouch's three conditions, so a hit is
  a define the helper would have vouched: it runs no JS and keeps TYPES.
- **Lifetime of the row's addresses.** 5.7.
- **Slow path, exceptions, relocated receiver.** The miss path is today's call with today's
  rooting and reload of live values; the op's signature is unchanged, so no out-slot
  convention is added. The arm makes no call that can collect or throw. The helper adds no
  root: the old shape's address is used only under the collector rule.
- **Resume at the pc on `fail`.** There is no fail edge. A miss is the generic define at the
  same op, with the op's existing exits.
- **Occupancy is not identity.** The arm compares the actual symbol; the layout says only
  which bit a hinted transition sets. A foreign private arriving under class C's key (the
  1b plan's misprediction case, "What a key proves" point 1, `:1420-1433`) comes from
  another site, whose hint is absent or names another row: case 2's key test fails, case 1
  fails on SLOTS, and the helper path gives the 1b result (SLOTS kept, bit set, by
  occupancy). A class evaluated twice reaches case 2 at one site with a second symbol; its
  row is refilled for that symbol and bit `i` is set for it too, by occupancy, exactly as
  the add hook does for any private name at an opaque entry. The arm adds no reader of an
  opaque slot (1b follow-up 10).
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
  more than the populate and the failed compares. **Amended after approval (2026-12-16):
  the guess "under 10 ns; not measured" was wrong.** Measured at `da1062e` against the base,
  6 passes, noisy: a define that misses the arm and whose populate is refused or stores
  what the row already holds costs about 35 to 45 ns more than the base's define (P5priv,
  about 38 to 44 ns slower than the base with every one of its defines such a call; the
  probe with a dynamic slot the same;
  `/home/user/nm-logs/slice2/pr2/p5priv-investigation/timing-t1.log`,
  `/home/user/nm-logs/slice2/pr2/task7/analysisS-pr2-da1062e.log`). A thrashing site pays
  that on every construction; the pre-check of 5.5 does not help it, since its row holds
  the other key each time. Option B's table behind the arm would cap
  the miss at about 60 ns over a hit; it is left out until a program needs it.
- **A row that fills and never hits. Added after approval (2026-12-16, user decision;
  section 12 item 15).** Not foreseen by revision 4, and measured in P5priv: a class with
  only private fields of its own whose constructor sets its public state through a method
  (`this.init()`). The class has a slot count and no layout row, so its objects are
  allocated with the keyless construct-time word `c0030000` (SENTINEL, RANGES, SLOTS and
  TYPES, no key; `compiler/src/wasm/mir/stamp.rs:93-98`, where the TYPES bit is named
  `CLASS_WORD_SHALLOW`) and its define gets no hint. Case 1
  declines that word (SLOTS and RANGES are set) and case 2 is not emitted, so **every**
  define calls the helper, although the site's row holds its shape and key from the first
  call on. Before the amendment each call also sampled the collector and ran the populate,
  which stored the same row again: the 35 to 45 ns above. With the pre-check of 5.5 such a
  call pays the arm's failed compares and two word compares in the helper, and nothing
  else; the figure at the head is in the PR's measurement. The define stays a slow call in
  PR 2 (8.4). No new word case was added for it (the user's decision: skip the refill,
  nothing else). A populate that is *refused* (a dynamic slot, for example) writes
  nothing: the row stays as it was, empty or as a fixed-slot receiver of another shape
  left it. After a dynamic-slot refusal it never holds the refused shape (no populate
  accepts a transition from it: its next slot is dynamic whatever the key), so the
  pre-check does not apply and that define still pays the samples and the populate's tests each time. That is a fact about
  that refusal, not about every one: a refusal for the collector's state (5.7) can leave
  a row that holds the refused define's old shape with another key (the row held
  `(S, K1)` and the define `(S, K2)` was refused in the collector's prepare phase, before
  marking empties the row). The general invariant is the one of 5.5: a refusal writes
  nothing, and a permitted refill for a shape and key the row holds reproduces the held
  transition.
- **A program that is always collecting.** While a collection is in progress every private
  define takes the helper (5.7): head's speed plus the failed compares. To be measured.
- **A site that never hits.** A computed-key method (`[k]() {}`) is also an
  `InitHiddenElem`; its key is never a private name, so its row stays empty and the site
  pays three loads and compares before the call, and one unused stride. Cold code.
- **Dynamic slots.** A private field past the fixed slots is never cached (populate) and
  takes the helper, as today.
- **A wrong receiver prediction.** It fails a compare and takes the helper. It cannot
  produce a wrong word: case 2's run-time inputs are all read from the object and the row,
  and its one static input is checked by the lowering (5.2).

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

**Pairing.** A `ThrowHas` check is paired with a define when both of the check's success
edges lead to one block whose terminator is an `InitElem` with hidden attrs on the same
receiver and key values. Both of the engine's field forms and the brand initialization
emit the check and its define next to each other (section 4), so every `ThrowHas` check is
expected to be paired; section 4's dump shows it for the inlined form, and the fixtures of
8.3, which use the initializer-function form, fail on their bounds if that form is not. The paired check obtains the row by calling `private_define_row` (5.1)
with that define instruction; the define calls the same function for itself. Neither needs
to be lowered first. An unpaired check has no arm; since the engine emits none, it can only
come from a later MIR pass or from MIR text, and is tested at that level (8.3).

**Amended in PR 3 (2026-12-17; plan D21).** "The same receiver and key values" means the
values, not their ids. Where the receiver is typed (the inlined field form after a public
field: section 4's dump, read again), the builder gives the check and the define each a
`box` and `weaken` copy of it, and a pairing that compared ids left that check without an
arm: W3priv's first check site and Lpriv's only one read all slow in the census of 8.4.
`paired_define` follows each operand through `box` and `weaken` to the value it is a copy
of. The fixtures of 8.3 could not see this (their receiver is an untyped `this`), so a
sixth, in the inlined form, was added.

The pairing carries **no proof**. A hit is sound on any private-define row (6.3), and 5.1
guarantees that the index is a private-define row and nothing else; pairing only decides
which one to look at, so a pairing mistake costs a miss. If a later MIR pass breaks the
pattern, the slow-call bound of section 8 fails, not a program: **every** `ThrowHas`
lowering counts its helper call under the census, paired or not, so a check that lost its
pairing shows up as slow calls.

### 6.2 The host hook: decided (S7)

The engine runs the installed `canAddPrivateElement` before the presence test, for
`ThrowHas` only, and the hook may throw. An arm that answers from the row skips that call.

**What was approved at Gate 1, and why it failed.** Revision 1 proposed, and the user
approved, "H3": the arm loads `cx -> runtime -> canAddPrivateElement` and takes the helper
when the word is nonzero, with both offsets pinned by `static_assert`. Review round 1 found
two faults (both read in the sources, section 4):

- the word is never zero by default: the engine installs its own default callback, so the
  arm would take the helper on every check, PR 3 would gain nothing and its census would
  stay red;
- `JSContext::offsetOfRuntime()` is not `constexpr`
  (`engine:include-private/vm/JSContext.h:484-487`), so the approved `static_assert` cannot
  be written as worded. (The second offset can: `ProtectedData::offsetOfValue()` is
  `constexpr`, `engine:include-private/threading/ProtectedData.h:160`.)

The approval said the choice returns to the user if the offsets cannot be pinned; it did.

**The rule (decided by the user, 2026-12-15, after review round 1; relayed by the
coordinating session).** *The fast path runs only while the engine's hook word holds the
engine's default callback. Any other value, null included, goes to the helper, which runs
whatever is installed before the presence test, in the interpreter's order. No engine
offset is baked into compiled code.*

Mechanism:

- **Where the two words live (decided by the user, section 12 item 12): the host-constant
  block**, the words the runtime writes at environment install and compiled code loads at
  absolute addresses off the generation word's base (`runtime/NightRegionShape.h:79-94`;
  written from `runtime/NightRuntime.cpp:1797`; the compiler's base is `prop_ic_gen_base`,
  `compiler/src/wasm/mod.rs:1177`, `:1196-1211`). Revision 4 put them in the per-context
  state "that compiled code already reaches through its context". That premise was false:
  no compiled code loads from `NightContextState` today (the compiler has no offset for the
  state pointer, and the property-cache base is a patched absolute address,
  `compiler/src/wasm/mir/lower/props.rs:6-16`; the comment at `runtime/NightContext.h:51-54`
  is stale), so that placement would have added an engine offset to compiled code, against
  the rule above.
  - *The offsets.* The block is packed up to the builtin cells: every word from +0 to +63
    is named except +4, and +12 is the second function class
    (`runtime/NightRuntime.cpp:1799-1801`). So two words are reserved **at +64 and +68**,
    and `hostBuiltinCellsOff` moves **from 64 to 72** (still 8-aligned, as its 8-byte cells
    need). Everything behind the cells moves by 8 with it and by derivation, not by a
    second literal: the typed-array class block, the arguments block and the string block
    on the C++ side (`NightTaClassBase`, `NightArgsClassBase`, `NightStrLitBase`,
    `runtime/NightRegionShape.h:246-255`) and `ta_class_base`, `args_class_base`,
    `strlit_slot` and `this_cells_base` on the Rust side
    (`compiler/src/wasm/mod.rs:1229-1241`).
  - *What is written.* At +64 the **address of the hook word**, computed in C++ as the
    address of the value inside `cx->runtime()->canAddPrivateElement` (the wrapper exposes
    it, `engine:include-private/threading/ProtectedData.h:157-160`); at +68 the **value of
    the default callback**. Both are written with the block's other words at environment
    install, before any compiled code runs.
  - *Offset assertions, on both sides.* The two offsets are constants of the region-shape
    header. C++ `static_assert`s and Rust constant assertions state the relations between
    the offsets, and only those: each word is 4-aligned; the second follows the first;
    the first starts at or after the end of the last word before it
    (`hostArrayClassOff + 4`); the second ends at or before `hostBuiltinCellsOff`; the
    cells' offset is a multiple of 8.
  - *Derived arithmetic, not asserted.* The block bases behind the cells are computed
    from the cells' offset and the block sizes, in C++ by `NightTaClassBase`,
    `NightArgsClassBase` and `NightStrLitBase` (`runtime/NightRegionShape.h:246-255`) and
    in Rust as locals from a run-time base (`compiler/src/wasm/mod.rs:1229-1241`). No
    assertion restates them: a C++ assertion on `NightTaClassBase` would repeat the
    function's own body and could not fail, and the Rust bases are not constants.
  - *An independent layout test.* The derived value is checked against a literal by a
    unit case of the engine-free layout test (`tests/runtime/layout_table_test.cpp`): the
    cells start at 72, every pre-existing named word before them ends at or before 64, and the first
    derived base is `72 + 8 * 30`. It fails if a base is derived from another constant.
    (Corrected 2026-12-16 after the plan's review round 2: this item, the one above and
    the offset assertions were one sentence that put the derived bases under the
    assertions of both sides, which the plan does not do.)
  - **This bumps `NightAotAbiVersion` in PR 3**, in the commit that moves the cells: PR 3
    changes no helper signature, so without the bump a PR 3 compiler paired with a PR 2
    runtime would be accepted, would read the first builtin cell as the hook address and
    the default, and would address every block behind the cells 8 bytes off.
  - *Lanes.* The block exists only where an environment is installed. The interpreter lane
    installs none (`shell/nightshell.cpp:272-277`), so a test of what was published runs in
    the compiled lane only; the behaviour of a refusing, a null and the default hook is
    tested in both lanes (8.3).
- The default callback is taken **by name**, not by reading the word at install: the
  runtime declares `extern bool DefaultHostEnsureCanAddPrivateElementCallback(JSContext*,
  JS::HandleValue);`, the same declaration the engine's own `Runtime.cpp` uses
  (`ff:vm/Runtime.cpp:77-78`). The symbol has external linkage in the pinned
  `libjs_static.a` (`nm`: defined `T`). Reading the word at install instead would record an
  embedder's hook as "the default" whenever the embedder installed it before the tier was
  set up, and the arm would then skip it. If a later engine makes the callback `static` or
  renames it, the runtime fails to link: a loud failure, and the rule returns to the user.
- The arm: load the hook word's address from the block, load the word, load the recorded
  default from the block, compare; unequal is a miss. Three loads and a branch per check
  (guessed 1 to 2 ns; not measured). No test for an unwritten block is added: the words
  are written at install, and a pair whose runtime does not write them is refused by the
  version.

**Why skipping the default is unobservable.** With the word equal to the default, the
helper would call the default on the receiver. The default returns true without any effect
for a value that is not a proxy (`ff:proxy/Proxy.cpp:1042-1057`); whether an object is a
proxy is a property of its shape (`ff:js/public/Proxy.h:403-405`). The arm answers only on
a row hit, and a row's old shape is the shape of a plain object (the vouch, 5.5). So on
every path where the arm answers, the hook the interpreter would have called is the default
and it would have returned true and done nothing.

**What holds when.** Always: the word is loaded on every check, so a hook installed at any
time, before or after sites are warm, is seen by the next check and run by the helper
before the presence test. There is no embedding rule and no copy that can go stale. The
recorded default is a function address in the engine and does not change.

**Options not chosen.**

| Option | Why not |
|---|---|
| H3 as approved (helper when the word is nonzero) | never takes the fast path (above) |
| The same with baked offsets and an install-time release assert ("H3b") | adds two engine offsets to the baked-layout contract to save one load; the offset of the runtime pointer cannot be a compile-time assert in this engine |
| H1: an embedding rule ("do not install a hook"), asserted at activation and in the helper | sound for today's embeddings only; a hook installed after sites are warm is skipped until the helper next runs. Corrected for the default callback it would assert "the word equals the default", which is the chosen rule's test without the per-check load |
| H2: a runtime-owned mirror of the hook's presence | the engine has no notification for the setter, so the copy can be stale; more lines than the chosen rule |

**PR 2 does not depend on this rule**: it does not touch the check.

**Testing the rule** needs a hook, which no shell can install today: a test-only function in
`js-inproc` (under `NIGHT_TEST_HOOKS`, as PR T's functions) that installs a refusing hook,
one that installs null and one that restores the default; about 20 lines of test
infrastructure in `shell/`. The fixture is in section 8.

### 6.3 Soundness

- **A hit proves absence.** A private-define row `(S, k)` is written only by the populate,
  for a vouched define that saw a plain object of shared shape S gain `k` as a new last
  property. So `k` is not in S's property list, and S is a plain-object shape. Any object
  whose shape pointer is S is a plain object without own `k`, for which the helper's
  `HasOwnProperty` returns false and runs nothing. The arm's answer is the helper's. This
  needs the row to be live and its addresses unreused, which is 5.7, and the row to be a
  private-define row, which is 5.1.
- **Occupancy is not identity.** The arm compares the actual key with the row's key and
  uses no layout fact, no class word and no slot.
- **Brand semantics.** A second initialization finds a shape that has the key, which is
  never `row.old` for that key: miss, helper, `TypeError` at the check's pc. `#x in o` is a
  different op.
- **Order with the hook.** 6.2.
- **Between check and define.** The answer is computed at the check's pc, as the helper's
  is. The define re-checks its own row; nothing is carried from the check to the define.
- **The collector.** The arm reads two row words and writes nothing; 5.7 items 1 to 4
  apply.
- **D9, `NightSlotsHoldRow`, TYPES, epoch.** The arm writes nothing: unaffected.

## 7. Owners and entry paths

| Invariant or policy | Owner | Entry paths that delegate |
|---|---|---|
| Which transition a private-define row may hold, and when it may be written (exact fixed-slot append, vouched, collector idle, generation unchanged) | `NightPopulatePrivateDefine`, called only from `night_runtime_init_elem` | MIR miss path (the only caller with a site); baseline and the interpreter never fill |
| Which site index a hidden define has | `private_define_row` (5.1), on top of `next_prop_cache()` | the define's arm; the paired check's arm |
| When an inline define may replace the helper | one lowering function for the hidden `InitElem` arm (5.3, 5.4) | every MIR lowering of the op; no other tier has an arm |
| That entry `i` of K is opaque, for case 2 | the module's layout table, checked by the lowering (5.2) | builder-made, parsed and transformed MIR alike |
| What the class word becomes on a private add | **two engine-path owners**: `NightAddPropCheck` (D6) for SLOTS and the entry's bit; the vouched store mask (`AutoVouchedStore`) for RANGES. The arm's case 2 is an inline restatement of both for one transition | helper path: engine hook and store mask; arm: 5.4 |
| "This site's define is entry `i` of K" (prediction) | the function split out of `ctor_note_private_add` | the op's hint field; the hint advance |
| TYPES across a private define | the vouch predicate in `night_runtime_init_elem` (unchanged); the arm inherits it through the populate's "vouched only" rule | helper; arm |
| Who may stamp an opaque-bearing row | D9: `NightRowStampAllowed`, `own_key_only` (unchanged) | all stamp writers of the parent's table, plus the new row for the arm |
| Presence of a private name, and its error | the engine op in `night_runtime_check_private_field`; the check arm is a cache of its `false` answer, valid by 6.3 | MIR: arm then helper; baseline: helper; interpreter: engine |
| Order of the host hook and the presence test | `night_runtime_check_private_field` (`:6638-6645`); the arm answers only while the hook is the engine's default, whose call it proves to be a no-op (6.2) | as above |
| Which define a check is paired with | one lowering function (6.1); no soundness role | MIR lowering only |
| Row layout | the shared region-shape constants (`abi.rs`, runtime header) | arm, check arm, populate |
| Emptying the site rows and moving the generation | `NightInvalidateSiteRows` (new; the first two steps of `NightPurgeMovableCaches`, split out) | the `TraceRoots` hook at the start of marking and at a compaction update (a new step in an existing hook); `NightPurgeMovableCaches` from the slice callback and `NightClearCaches` (as today) |
| Emptying rows that hold nursery prototypes | the minor-collection callback (`NightRuntime.cpp:4004-4012`, unchanged); a private row holds two shapes and a symbol, all tenured, sets no nursery flag and is not harmed by being zeroed | minor collections |

**The class-word rule has two sites: an explicit exception to the single-owner rule.** Case
2 restates in emitted code what the add hook and the store mask do in C++. org.md asks for
one authoritative owner of every policy. **The user decided on 2026-12-15 to keep two
sites** ("keep the hint": tied by the lowering's validation and by tests that compare the
helper's word with the arm's), after seeing the single-owner alternative below; this is
recorded as the user's exception to that rule for this one transition (section 12), not as
a reading of the rule under which two sites would be fine. For the record, one authoritative
definition was looked for:

- *Shared constants.* The masks and bit positions are already the shared class-word
  constants; nothing new can be shared, because what differs between the two sites is
  logic (a table lookup in C++, a compare against a constant in emitted code), not data.
- *The populate certifies the transition into the row, in place of the hint.* The helper
  could record, with the shapes, the masked word the add hook accepted and the bit it set;
  the arm would compare the object's word with the row's instead of with a constant from
  the hint. The add hook would then be the only owner, the hint and its validation would go
  (about 40 lines fewer), and no MIR text would change. This is the design the user
  declined at Gate 1 (question 3, "the hint goes on the op") and again after round 1.
- *The hint stays, and the populate certifies as well* (proposed in review round 2;
  **reported here, not adopted**). The hint remains what the lowering uses to decide that a
  site gets a second word case at all. The populate, which sees the real transition, writes
  two more words into the row's unused bytes (the row has 28 after the key): the masked
  word the define started from and the word bits the engine path changed. Case 2 then
  compares `w & mask` with the row's word instead of with a constant built from `(K, i)`,
  and applies the row's change. The C++ owners become the only definition of the resulting
  word; a change to either is followed without touching the arm; the lowering's validation
  of the hint is no longer needed for soundness, only to avoid emitting a useless case.
  Cost, guessed: 10 to 15 more lines in the populate (it must sample the word before the
  define and refuse a transition whose change is not "clear RANGES, set one bit"), about 5
  in the arm; two more loads per case-2 hit from the row's own 48 bytes, expected under 1 ns
  and not measured. It rests, like the previous bullet, on the add hook's verdict being a
  function of the masked word, the key being private, the slot and the shape: read as true
  (`NightRuntime.cpp:7796-7897`), not tested. It is not adopted because the user has twice
  chosen the rule in emitted code; it is the option to take if the tie below proves weaker
  in practice than it reads.

**What ties the two sites under the decided design.**

1. The lowering's check of the hint against the module layout (5.2), which removes the one
   input the arm does not compare.
2. A differential fixture that must go red when **either** side changes alone (8.2, first
   row). It uses only classes the engine keeps in the inlined form, because any other form
   loses the hint (section 4), and probes the word while the row is still incomplete, so
   that no stamp has replaced the construction bits (8.2); the file asserts the
   hint (`mir-has`) and that the site took the arm (`--site`), so it cannot pass by
   comparing the helper with itself. In one file it obtains the word of an object the arm
   built and the word of an object the helper built at the same site (the helper is forced
   by `gc()`, which empties the row), and requires them equal. Mutants that must turn it
   red, none run yet:
   - C++ side, add hook: the D6 branch does not set the bit, or clears SLOTS, for a private
     key at an opaque entry (`NightRuntime.cpp:7887-7892`): the helper-built word changes,
     the arm-built one does not.
   - C++ side, store mask (`NightRuntime.cpp:2354-2376`): the vouch also clears TYPES, so
     the helper-built word loses TYPES and the arm-built one does not; or the vouch clears
     nothing, so the helper-built word keeps RANGES. The first has a witness in the tree:
     a typed `[P, a]` constructor's word has TYPES when the private define runs
     (`compiler/src/wasm/mir/stamp.rs:142-152` seeds it for a layout that predicts field
     types; `tests/jit-test/night/private-vouch.js:21-39` asserts it after the define of
     `#p`). The second needs RANGES on the incoming word, which only a layout with a range
     claim and a leading private gives (8.2).
   - Arm side: case 2 sets no bit, another bit, keeps RANGES, or clears TYPES.
3. Rust tests on the lowered body of parsed MIR, for what JavaScript cannot reach while
   keeping the hint (8.2): a define that is not the last field, and a slot that disagrees
   with the hint.
4. A comment at `NightAddPropCheck`'s D6 branch, at `AutoVouchedStore` and at the arm, each
   naming the other two.

This is a tie by test, not by construction, and is listed as a risk (section 11). The
revision-2 form of (2) could not fail: it probed the word between two fields with a
non-literal initializer, which moves the class out of the inlined form and drops the hint.

Asynchronous and teardown paths: the site rows are emptied from the `TraceRoots` hook, by
the slice callback's purge and by `NightClearCaches`; all three go through
`NightInvalidateSiteRows`, zero whole rows and move the generation. A fill in progress when
any of them runs is discarded by the generation test. At teardown the state is destroyed
first (which clears the caches, `runtime/NightHooks.cpp:59-63`); any collection the engine
finishes or runs after that finds no state in the hook (5.7). The existing slice callback is
not guarded this way: it stays installed and reads the state on every later collection
(`NightRuntime.cpp:1790`, `:3952-3964`, `:8192-8199`), including the ones the engine runs
while destroying the runtime (`ff:vm/Runtime.cpp:213-251`). That is read, not reproduced,
is not changed here, and is **an issue to be filed** (section 10).

## 8. Test strategy

Red first: each PR's first test commit is its failing tests, shown failing for the stated
reason. Every night test runs in both lanes and in the four tiers the 1b plan used
(default, `--pipeline baseline`, `--pipeline mir`, `--mir-stress 3`). Baseline and the
interpreter lane supply the semantic oracle; assertions about the arm and the hint apply to
the MIR configurations of the AOT lane only. Word assertions are AOT-lane only, behind
`nightTestLane()`.

### 8.1 A committed mechanism that asserts the arm ran (the tooling PR)

Revision 1 had none: `tools/census-check.py` is run by hand (only
`scripts/tests/test_census_check.py` calls it), the timed programs live outside the
repository, and the night-test runner knows four directives, none about counts
(`scripts/run-night-tests.sh:61-87`). PR 2's only committed red test would have been dump
text. The user decided (section 12) that this tooling is a small PR of its own, merged
before PR 2. It has five pieces:

1. **The slow-call record names its block and its kind.** `slow_census` prints one static
   line per site, `night: mir slowcall <id> sid#<s> <mnemonic><name>`
   (`lower/props.rs:148-170`). It gains the MIR block of the op, in the form the block
   census already prints (`night: mir block <id> sid#<s> <block> ...`,
   `lower/flow.rs:67-77`), so that a site's slow calls can be joined with how often its
   block ran. And the record for two ops gains a suffix, because the mnemonic alone cannot
   tell a hidden define from an array-literal store, nor a `ThrowHas` check from a
   `ThrowHasNot` one: `js.rt.initelem:hidden`; `js.rt.checkprivatefield:throwhas`. (The
   tooling PR adds the format; the hidden define and the check start calling `slow_census`
   in PR 2 and PR 3. PR 3 counts **every** `ThrowHas` lowering's helper call, paired or
   not; `ThrowHasNot` and `OnlyCheckRhs` checks have no arm, are not counted, and never
   appear under this record.)
2. **`tools/census-check.py` gains `--slow RECORD=MIN..MAX`** (repeatable): the sum of the
   slow-call counts of all sites with that record. It fails when no site has the record,
   when the sum is below MIN or above MAX. A site that can never fill (a computed-key
   method, a dynamic-slot field) counts against the bound like any other. This is the rule
   for the timed programs (8.4).
3. **It also gains `--site RECORD=EXEC:MIN..MAX`** (repeatable): a statement about **one
   lowered site**. The sites with that record whose block ran at least once must match the
   `--site` arguments for the record one to one: each such site's block ran EXEC times and
   its slow calls are within MIN..MAX, and there are exactly as many executing sites as
   arguments. A sum cannot do this: two lowered copies of a define, each seeing one key,
   give the same totals as one site seeing both, and a fixture that means to show "one
   site, two keys" would then pass with the key compare deleted. The checker fails closed
   when a slow-call line names a block that has no static block line or that two lines
   share. The rule passes when **some** one-to-one assignment of executing sites to
   arguments exists. It therefore says which site is which only when the file has one
   executing site for the record or the arguments differ in EXEC; two sites with the same
   EXEC and exchanged miss counts pass, and the checker's tests include that case so that
   the limit is on record. Fixtures that need a field's identity have one executing site
   per file (8.2).
4. **The runner gains one directive**, `// |night-test| census=<arguments>`: in the AOT
   lane the file is run once more under `NIGHT_OPTIONS="--mir-exit-census --block-census"`
   and the output is given to `tools/census-check.py` with those arguments, verbatim
   (`--op`, `--count`, `--slow`, `--site`, and `--allow-exit` where a fixture needs one); a
   non-zero status fails the file. The checker stays the only owner of the rules.
   The census run **keeps the lane's configuration**: the two options are appended to the
   `NIGHT_OPTIONS` the runner was started with (unlike the `--dump-mir` run, which replaces
   them, `scripts/run-night-tests.sh:96`), so a bound is checked in the tier that is being
   tested. Under `--pipeline baseline` nothing is lowered through MIR; there the census run
   is not made, and the runner prints how many files it census-checked so that a run that
   checked none is visible. Whether `--mir-stress 3` changes any count is not known; a
   fixture whose bound cannot hold there says so in the PR.
5. **`--op` and `--count` stop being mandatory** (`tools/census-check.py:123-124`) when a
   `--slow` or `--site` rule is given; at least one rule is. A mnemonic count cannot stand
   for "the hidden defines ran": the block lines list bare mnemonics
   (`lower/flow.rs:71-80`), and every census log inspected has seven `js.rt.initelem`
   executions that are ordinary element stores of the harness. Wherever this document
   counts hidden defines or `ThrowHas` checks, the count is that of the blocks named by
   the suffixed slow-call records, through `--site`.

`scripts/tests/test_census_check.py` gains the cases that prove each rule can fail, as it
has for the existing rules: no site with the record; a sum one below MIN and one above MAX;
a `--site` whose execution count is off by one; one executing site too many and one too
few; a slow-call count that names no static line; the same site counted twice.
`scripts/tests/test_run_night_tests.py` gains a file whose bound is violated and must fail.

**This is the red test.** The first task of PR 2 commits the fixtures with their
directives; before the arm exists the hidden define makes no slow-call record at all, so
every one of them fails with "no site has record `js.rt.initelem:hidden`". For PR 3 the
same with `js.rt.checkprivatefield:throwhas`.

**Rules for every fixture here.**

- *Warm in a group, then mismatch on purpose.* The arm replaces the helper only after a row
  fill, so a scenario run once tests the helper. Each fixture first runs one (shape, key)
  several times in a row at the site, which establishes a hit, and only then presents the
  receiver or key that must miss; it never alternates from the start.
- *Know which field form the class has* (section 4). A fixture that needs the hint uses
  at most eight number-literal fields with plain or private names and no base class, turns
  the pref on with `// |night-test| setpref=experimental.inline_simple_field_initializers=true`
  (as `tests/jit-test/night/private-ctor-path.js:1` does), and asserts the hint with
  `mir-has`. A fixture
  that uses a base class (every return-override fixture does) or a non-literal initializer
  is in the initializer-function form: its sites have case 1 only unless its dump shows
  otherwise, the initializer expression runs before the check, and nothing runs between
  two fields in either form except in that function.
- *Expected throws are exits.* A helper error leaves compiled code through an `exit.throw`,
  which the census counts as a taken exit (`lower/exits.rs:104-116`, `:331`; section 4's
  dump, block `b7`), and the checker fails on any taken exit without an allowance and on any
  allowance not used. A fixture that expects a `TypeError` lists one `--allow-exit SID:PC`
  per throwing site, read from its red run; a fixture that expects none lists none.
- *The bound comes from the fixture's own sequence.* A site has one row. It misses whenever
  the row is empty or holds another (shape, key) than the one arriving: a run of the same
  pair misses once, but a site alternating A, B, A, B misses every time (5.9). Each fixture
  states the sequence it runs and derives MIN and MAX from it; MIN at least 1 proves the
  cold miss was seen.
- *Minor collections.* A minor collection zeroes every transition row, private ones
  included, when any named add site has cached a nursery-born prototype
  (`NightRuntime.cpp:4004-4012`; the flag is set at `:3470` from
  `NightInlineCaches.cpp:133-136`), and it does not move the generation. Whether that flag
  is set depends on unrelated code and on the tier. So a fixture is small enough that no
  minor collection happens by itself, and one that calls `minorgc()` allows one extra miss
  per call in its MAX and does not claim "none".

### 8.2 Night fixtures, one per rule (PR 2)

"Mutant" is the defect introduced to show the fixture can fail. Fixtures marked *not run*
were designed in review and have not been executed; a fixture that turns out unable to
kill its mutant is reported in the PR as a survivor with the reason, not dropped silently.

| Rule | Fixture | Killed mutant |
|---|---|---|
| Helper path and arm leave the same word (the tie of section 7) | inlined-form classes with the pref on, hint asserted with `mir-has`. Every class has a **public field stored in the constructor body after the probe**, so its row has a public field (a row of privates only does not exist, `compiler/src/likelier/emit.rs:326-350`) and is incomplete at the probe: `[P, a]`, `[P, P, a]`, `[a, P, b]`, **one file per layout** (the runner's `mir-has` needs one class and one constructor per file), with `nightClassWord(this)` as the body's first statement and the store of the last field after it; the fields are int32 so that the layout predicts types, as in `tests/jit-test/night/private-vouch.js:21-23`. A published word has the layout id in place of the construction bits (`lower/stamps.rs:87-93`), which would hide a missing field bit. **The proof that the probe saw the construction word is on the probed word itself**: the fixture asserts the sentinel, the row's early key, the bit of each private entry and TYPES. The dump may well contain a `ctor.publish` before the probe: an ordinary call makes the builder emit one without looking at how complete the row is (`build/op_calls.rs:83`, `build/ctors.rs:40-63`; the unconditional stamp of a complete row is `publish_ctor`, `:344`, `:371`, `:380`), and the lowered op declines an object whose slot span is short of the row (`lower/stamps.rs:51-60`). Such a conditional publish is accepted; no directive forbids it. Sequence: a group of constructions (the last is arm-built), `gc()`, one construction (helper-built, the row is empty), again arm-built; the three probed words are equal. `--site` per define with slow calls 2 | add hook sets no bit or clears SLOTS; arm sets no bit or another bit. **TYPES**: the incoming word of a typed `[P, a]` has it (`compiler/src/wasm/mir/stamp.rs:142-152`; the existing test above; Appendix A.1's words differ in that bit), and the three probed words must all have it: "the vouch also clears TYPES" changes the helper-built word, "the arm clears TYPES" the arm-built ones, and either turns the file red. **RANGES**: the construct-time word has it only for a layout with range claims (`compiler/src/wasm/mir/stamp.rs:46-54`, `:78-83`) and an earlier public field store clears it (`lower/props.rs:712-723`), so the two RANGES mutants (vouch mask keeps it; arm keeps it) need `[P, a]` with a range claim on `a` and the private first; the incoming bit is then the construct-time word's, shown by a Rust test of that word, not by the probe. If no such layout can be written, both RANGES mutants are recorded survivors, with that evidence (*none run*) |
| Case 2 on a field that is not last | **Rust, on the lowered body** of parsed MIR with a hinted define `(K, 1)` of a three-entry row: the arm's word compare uses `SENTINEL \| early_key(K) << 18 \| SLOTS` under the mask of 5.4, and its update is `& ~RANGES \| 1 << 1`. JavaScript cannot read the word between two inlined fields. This checks emitted constants, not behaviour; the behaviour is the final-word row above | wrong mask, key or bit in the emitted case |
| Shape compare | **one site, one key, two receiver shapes**: `class S extends B { #s = 0 }` over a returned `{}` and a returned `{a: 1}`: a run of the first, then a run of the second, then one more of the first; assert `o.a`, `Object.keys(o)` and the private on all. `--site` with slow calls 3 (one per change of shape) | shape compare dropped: the `{a: 1}` receiver gets the other shape and loses `a` |
| Key compare | **one lowered site, two keys, one receiver shape**: a function returning `class extends B { #x = 0; static has(o) { return #x in o } }` called twice (A, B); a run of `new A(o)` over fresh `{}` (a hit is established), then `new B(o2)`; assert `B.has(o2) && !A.has(o2)`. `--site js.rt.initelem:hidden=N:2..2` proves that **one** site ran all N defines and missed exactly twice | key compare dropped: `o2` gets the shape that holds A's key |
| Case 1's mask: SLOTS | a receiver whose word has SLOTS and has **neither CLOSED nor RANGES**, asserted with `nightClassWord` just before the define (a stamped object after one earlier named add, which clears CLOSED, `NightRuntime.cpp:7799`), at a warmed site: result as the helper's (the 1b row "private past the own row of a stamped word": advance-ineligible). On a word that still has CLOSED this mutant would survive | SLOTS dropped from the mask |
| Case 1's mask: RANGES | a word with RANGES and with neither SLOTS nor CLOSED, asserted the same way, at a warmed site: RANGES cleared, as on the helper path (*not run*; if no such word is reachable, a survivor) | RANGES dropped from the mask |
| Case 1's mask: CLOSED | none by result: **recorded as a mutant no result can kill.** On a stamped word CLOSED is set only with SLOTS (5.4), so a mask without CLOSED still misses on SLOTS. Under the sentinel the bit is a key bit and the mutant turns some misses into hits, but with the same word (`w' = w`), so only a slow-call count could show it; the 1b row "foreign private on a stamped `[P, a]`" stays as a behaviour test | (equivalent in results) |
| Case 2 needs the word's key | a **hinted** site reached with a receiver that is under construction for another row: the callee's dump shows its `(K, i)` (`mir-has`) and `nightClassWord` shows the receiver carries another early key; words as on the helper path (*not run*; the 1b misprediction class G has no row and so no hint, and cannot test this). If no inlined-form class reaches it, the Rust test of the previous row covers the emitted key compare and the mutant is recorded as not killed by behaviour | key test dropped or compared with the wrong K |
| Case 2 needs the slot | **Rust, on the lowered body**: a hinted define `(K, i)` lowers to an arm that compares the row's slot offset with `FIXED_SLOTS_BASE + 8 * i` before its store. No JavaScript reaches a mismatch with the hint kept: the route of revision 2 (`a = (this.b = 7, 1)` before the private) moves the class to the initializer function. Structural, like the row above | slot compare dropped |
| The hint's layout fact | the Rust negative tests of 5.2 | validation dropped |
| Fixed-slot only | **two files, one executing site each**, so that the site is identified (8.1). Both use `class F extends B { #p = 0 }` over a return override (initializer-function form, case 1). File 1: fresh receivers with a free fixed slot: slow calls 1. File 2: fresh same-shape receivers whose fixed slots are all in use (an object literal with as many properties as its allocation has fixed slots; the number is fixed in the red run): the field is readable and slow calls equal executions. Revision 3's single class with 18 fields could not say which fields missed, and with more than eight fields it is not in the inlined form anyway | populate admits a dynamic slot: file 2 drops to 1 |
| Vouched only | **non-extensible receivers.** A private field can be added to a non-extensible object (`ff:vm/NativeObject.cpp:1728-1733`; `tests/jit-test/night/private-semantics.js:110-111` asserts it for frozen and non-extensible ones), and the helper does not vouch for it (`NightRuntime.cpp:4737-4739`). One site over fresh, same-shape `Object.preventExtensions({a: 1})` receivers with a free fixed slot: the field is present on every one and `--site` shows **every** define slow. Non-plain receivers (array, function, proxy from a return override) stay as behaviour tests | populate without the vouch test: the slow calls drop to 1 |
| A major collection empties the row | a retained class and an unchanged shape: warm, `gc()`, construct, repeated k times; slow calls exactly `1 + k` (a refill is compulsory after every major collection). No `minorgc()` in this file | row not purged; or the bound is not checked (MIN too low) |
| A minor collection | the same with `minorgc()` in place of `gc()`: results correct; slow calls between 1 and `1 + k` (the row may or may not be zeroed, 8.1) | (none claimed: a behaviour test) |
| The fill predicate, all three conditions | **a C++ unit test.** The predicate is one small pure function of (collection in progress before, generation before, generation after, collection in progress after) in an engine-free runtime header; the populate calls it. Its truth table is tested in the runtime's existing unit-test program (`tests/runtime/layout_table_test.cpp`, built without the engine and run by `scripts/test-layout-table.py`; `CMakeLists.txt:386-392`): true only for (idle, equal, idle). That program is built only in the runner configuration | each condition dropped alone: one row of the table fails |
| No fill while a collection is in progress (behaviour) | *not run.* Warm; `startgc` with a budget that leaves the collection unfinished, **asserted with `gcstate()`**; n constructions with n small, `gcstate()` asserted still in progress; finish with `gcslice`; m constructions. Slow calls `1 + n + 1`. Each of the n defines starts and ends inside the collection, so this kills only the mutant that drops **both** in-progress tests; either one dropped alone survives here and is killed by the unit test above | both in-progress tests dropped (the sum drops to 3) |
| A collection inside the fill | **No fixture (decided by the user, section 12 item 13).** The witness would be a whole one-slice collection between the helper's first read and the populate, starting and ending idle, after which the next construction must miss again. It is recorded as **not buildable from JavaScript in this shell**: lowering the heap limit with `gcparam("maxBytes", gcparam("gcBytes"))` made 0 collections in 12 first-time defines in both lanes, and over many defines ended in `out of memory` instead of a collection (run 2026-12-15 on a build of `3a3e6b6`; `/home/user/nm-logs/slice2/plan-step0/gc3.js`, `gc4.js`, `gc5.js`); and even a route that collected once per construction would not show that the collection fell between the two reads. The switch that revision 4 allowed as the fallback is not built: the test-hooks flag reaches the test shell only (`CMakeLists.txt:381-383`), so it needed a second runtime library. The generation comparison is covered by the unit test of the row above and by review | generation test dropped: **a recorded survivor at the JavaScript level** (the unit test kills it as a pure function). "Idle before" dropped alone is a survivor at this level too, for the reason revision 4 gave: a collection in progress before the define that finishes inside it also moves the generation |
| Teardown with a collection pending | *not run.* The file's last statements are `startgc` with a budget that leaves the collection in its prepare phase, asserted with `gcstate()`; the shell then destroys the context, which finishes the collection after the runtime's state is gone (5.7). Pass: the expected output and exit status 0. A weak test: in the wasm32 build a read through a cleared state pointer need not trap, and the existing slice callback runs on the same path (section 7); the guarantee is the state test in the hook, which review covers | (none claimed) |
| A dropped class | a class and its symbol dropped and collected, then the site reused by a new evaluation: correct results. A behaviour test only: it cannot show a stale key unless an address is reused, and the rows above are what test the purge | (none claimed) |
| Value barrier | the receiver is **tenured**: a return override over an object made old by `minorgc()`; the stored value is a fresh nursery object whose **only** reference is the private slot; `minorgc()`; read the value's contents back through the private. A `census=` bound that allows the `minorgc()` proves the stores were row hits | post barrier dropped |
| Hint text | `mir-has` on the hinted op for one class, one constructor per file (the runner's limits, parent `:770-775`) | hint not emitted |

The start-of-marking purge itself (5.7) cannot be told apart from the slice callback's
purge by a fixture on a healthy engine, since both run. Its mutant, "the hook does not call
`NightInvalidateSiteRows`", is a recorded survivor covered by review; no switch that
suppresses the other purge is added for it.

Existing private fixtures (`tests/jit-test/night/private-*.js`, 18 files) keep every
assertion they have; none is weakened or removed. Those that assert words are **extended**
with a warmed loop, so that the same assertion is also made on an object the arm built; a
file changed this way is listed in the PR.

### 8.3 PR 3 fixtures

- **Key compare, with the other key present, on one lowered check** (*not run*): A and B
  from one class-returning function, both with `#x` over a return override.
  `new A(o1); new A(o2)`; then `new B(o1)`, which caches (the shape holding A's key, B's
  key) on the site; then `new A(o2)` must throw `TypeError`. `--site
  js.rt.checkprivatefield:throwhas=4:3..3` proves one paired check ran all four. Mutant, key
  compare dropped: the check hits B's row, answers "absent", and the define redefines A's
  field without an error.
- **Shape compare, on a paired check.** `class S extends B { #x = 0; static set(o) { o.#x =
  5 } }` over a return override (initializer-function form; the literal has no side
  effect): a group of constructions over fresh objects, then construct over `o`, set 5,
  construct over `o` again. Assert the `TypeError` **and** that `#x` is still 5, with the
  one `--allow-exit` for the throw. Mutant, shape compare dropped: the check answers
  "absent" and the define resets the field to 0 without an error.
  (`private-semantics.js`'s double-initialization cases, warmed, stay as well.) No claim
  about the throwing pc is credited unless a fixture observes it.
- **Execution stops at the failed check** (replaces revision 2's "`f` does not run", which
  was wrong: in the initializer function `f` runs before the check, section 4). `class T
  extends B { #x = f(); y = g() }` with `f` and `g` appending to a log: on a second
  construction over the same object, `f` **has** run, the `TypeError` is thrown, and `g`
  has **not**; the same in the interpreter lane. Its `ThrowHas` site is paired like any
  other, and its bound says so.
- **An unpaired check has no arm** (Rust, on the lowered body): parsed MIR in which a
  `ThrowHas` check's success block does not end in a hidden define lowers to the helper
  call with its census record and no row load. The engine emits no such check (section 4),
  so no JavaScript fixture can; a JavaScript file would only show a paired check. If a
  pass that separates the two is ever added, the slow-call bounds of the files above fail.
- **`#x in o`** unchanged.
- **The hook**: on a warm site, install the refusing hook *after* a demonstrated hit
  (`census=` bound) and construct a class whose later field logs: the hook's own error is
  thrown and the later field has not run (an initializer expression of the refused field
  itself runs first in the initializer-function form, as in the interpreter); restore the
  default: hits resume; install null: results as the interpreter,
  every check a slow call. Mutant, hook rule dropped: the refusing hook is skipped.
- Mutants: shape compare dropped; key compare dropped; hook rule dropped; pairing returns
  another define's row (must still be correct: only the slow-call bound changes).

**As built (2026-12-17; plan D18, D19, D21).** Each throwing fixture lists two
`--allow-exit` values: the helper's throw is an exit of the initializer function and again
of the constructor that called it. The `-stop` and `-hook` files pass their callbacks and
classes as arguments, because a function that reads a global binding leaves compiled code
before its check. A sixth file, `private-check-typed.js`, has the inlined form with a typed
receiver (`class T { z = 0; #x = 4; #y = -1 }`, 40 constructions, `=40:1..1` for each of
its two check sites): it is the fixture for the pairing through copies (6.1). "Pairing
returns another define's row" (as "the first hidden define of the function") was killed at
`2eba6dc` by the Rust same-site case alone, and none of the five original fixtures' bounds
changed under it. Corrected in review round 1 (2026-12-17): the sixth file has two hidden
defines in one constructor, and at `ba4ca0b` the same mutant also fails it in tiers A and B
(its second check site reads 40 slow calls of 40).

### 8.4 The census of the timed programs (PR evidence, run by hand)

The timed programs are not in the repository; their census is run with the exact commands
recorded in the PR, as in 1b. Revision 1 required "one publish per construction" for every
program, which the prototype's own logs contradict. Per program, with N = 14,100,000
constructions in the current harness (counts read from `census-l1-*.log` and, for W3lead
and P5priv, from the 1b run `1b-step0/r4/census4/`, as the counts of the constructor's
blocks that hold the op; the PR re-reads them at its head, through `--site`, which unlike
those logs tells a hidden define from the harness's seven ordinary `js.rt.initelem`):

| Program | Stamp blocks that must each run N times | Hidden-define executions | `ThrowHas` executions |
|---|---|---|---|
| Priv | one `publish_layout` | 2N (+7 harness `js.rt.initelem`, not hidden) | 2N |
| PrivSum | one `publish_layout` | 2N | 2N (its other 2N `js.rt.checkprivatefield` are `ThrowHasNot` reads, a different record) |
| W3priv | one `ctor.publish` | 2N | 2N |
| W3lead | one `publish_layout` | 2N | 2N |
| Lpriv | **two** `ctor.publish` blocks, N each | N | N |
| P2 | **none**: the class has no row | 2N | 2N |
| P5priv | **none**: no row | N | N |

For every program: exits taken are zero with no `--allow-exit` (a private shape that exits
where the base does not is a failure whatever the timing says, the 1b rule); the stamp
blocks read as in the table; each hidden-define site is given as `--site
js.rt.initelem:hidden=N:1..B`, and after PR 3 each check as `--site
js.rt.checkprivatefield:throwhas=N:1..B`, which states the executions and the misses of
that site together, with **B = 1% of the site's executions** (141,000). MIN 1 requires the cold miss to be observed.
B is the stop condition of 5.7 expressed as a count: it allows for refills after major and
minor collections and for defines made while a collection is in progress, none of which is
known yet. A site that can never fill fails its own line; none is expected in these
programs. The PR reports the actual counts; a
count near B is reported to the user even though it passes.

**Amended after approval (2026-12-16, user decision; section 12 item 15).** "None is
expected in these programs" was false: **P5priv**'s one define site fails its line at
PR 2's head with N executions and N slow calls. Its row fills at the first call, but the
arm declines every receiver by its class word (5.9, "A row that fills and never hits"),
so the line can never pass. The user saw the counts and decided that PR 2 keeps this
behaviour. P5priv's line in PR 2 is therefore restated as **expected all slow**:
`--site js.rt.initelem:hidden=14100000:14100000..14100000`, with 0 exits taken and no stamp
block, as in the table; it is reported in the PR and is not a stop. The 1% bound B stays
the stop condition for the other six programs. Projection, not run: PR 3's check arm
(6.1) compares only the row's old shape and key, which this site's row holds, so P5priv's
N `ThrowHas` checks are expected to hit that row inline while its N defines stay slow
calls.

**Read at PR 3's head (2026-12-17).** The projection holds: P5priv's check site reads 2
slow calls of 14,100,000 and its define 14,100,000. Every check site of the other six
programs reads 1 or 2 slow calls, after the pairing fix of 6.1 (before it, two sites read
all slow, which is how the defect was found).

### 8.5 No-change gates

PR 2 changes no scanner fact: `tools/diff-facts.py --fail-on-diff` over the 1b manifest
shows no difference, pref on and off; MIR dumps differ only by the hint field on
private-define sites, and every difference is listed in the PR. PR 3 changes neither facts
nor MIR text: both diffs are empty.

**As built (PR 3; corrected in review round 1, 2026-12-17).** "Both diffs are empty" holds
for the scanner facts. The MIR text is equal only after one expected difference is checked
and masked: PR 3 moves the builtin cells 8 bytes, and a `method.load` prints its cell's
address. The gate pairs every such line of the two dumps and requires the address to have
moved by exactly 8 (29 pairs with the preference off, 31 in default mode) before it compares
the rest. With an expected shift of 0 the same gate fails 7 programs, which is its control.

### 8.6 Engine suites and the snapshot flow

jit-tests in both lanes. Scoped jstests in both lanes with counts:
`non262/PrivateName`, `test262/language/statements/class/elements`,
`test262/language/expressions/class/elements` (the parent's scope, `:767-768`, plus the
class-expression twin). Rust: fmt, check, test, clippy. Because a helper signature changes
and a sibling's is split from it, the shipping snapshot flow is run once per PR, with an
image and a tool from the same build, on a program that has private fields, an array
literal (`InitElemArray`, `InitElemInc`), a computed key and a computed-key getter and
setter, and compared with the interpreter (`AGENTS.md`, "Verification").

### 8.7 Timing (a measurement, reported apart from correctness)

The harness of Appendix A (`timeS.sh`, `analyzeS.py`; 1b's method), base and head built
from clean trees, same host, at least 6 passes, the matrix run alone.

**The ratio.** For each pass p, `r_p = best_p(Priv) / best_p(Pub)`, where `best_p` is that
pass's best-of-7 time; the reported ratio is the **median of `r_p` over the passes**, with
its range. `analyzeS.py` prints medians and paired differences today and does not compute
this; it is extended to print the per-pass ratios, their median and a verdict line, and to
exit non-zero when the median is above the threshold it is given.

- After PR 2: threshold **1.50** (the user's stop, section 12). Above it the work stops and
  returns to the user. The prototype's 1.37 is the expectation, not a gate.
- After PR 3: threshold **1.25**, the parent's gate, a target until this run exists.

Reported with it: the 15 programs, PrivSum/PubSum, and the census of 8.4.

## 9. Options, sizes, proportion

| Option | Production lines | Priv/Pub | With the check also removed (stub) |
|---|---|---|---|
| B: replay table inside the helper, runtime only | 70 to 90 (guessed from the 80-line scratch version) | 2.08 (measured) | 1.64 (measured: `c1def`, 284.0 / 173.1) |
| **B2: inline arm on the existing op (chosen)** | 240 to 320, plus about 10 in the tooling PR (guessed) | 1.37 (measured on the prototype, which lacks the hint, the word rule and the collector rule) | 1.05 (measured, same prototype with a stub) |
| A: the outline's `init_private(i)` opcode | 500 to 650 (the parent's estimate, not re-derived) | as B2 within noise (not built) | as B2 |

**Smallest viable fix and why it is not chosen.** B is the smallest sound change. It fails
the contract's target: 2.08x, and 1.64x even with the presence check gone, against 1.25x.
It leaves the helper call, 48 to 60 ns per field (measured). B2 is now about 3.5x B's size
(it was about 2.7x in revision 1), **over org.md's 3x**; the stated reason is that number:
B cannot reach the target at any size, because what it leaves is the call itself. This was
reported to the user on 2026-12-15; no objection so far, and it is not recorded as an
approval.

**Why not A.** A must prove everything B2 does and also a resume rule (`fail` resumes
baseline at the `InitHiddenElem` pc with `[obj, key, val]`), the alias region it writes, and
plumbing through ops, printer, parser, verifier, effects, inliner, rooting and liveness.
What it adds is a typed object across the define, which removes the `guard.ctor` after the
defines. That guard, together with everything else that is not the two calls, is under 5 ns
per construction (measured: with the define inline and the check stubbed, Priv is within
6 ns of Pub). About 2x B2 for no measured gain.

**Also considered.** The element-add table (`elem_add_arm`,
`compiler/src/wasm/mir/lower/elements.rs:108`) replays keyed adds inline, but its replay
does not set the constructing bit, so `guard.ctor` would fail on every construction, and
the table is shared with string-keyed adds. A cheaper check body (`pure`): no measurable
gain. Carrying the word test in the row instead of a hint on the op: declined by the user
at Gate 1; section 7 reports what review round 1 adds to that question.

**Growth since the approved revision, stated plainly.**

| | Approved (revision 1) | Revision 2 | Now |
|---|---|---|---|
| PRs | 2 | 2 | **3** (tooling, PR 2, PR 3) |
| Tooling PR: compiler lines / tooling and its tests | - | (inside PR 2) | about 10 / about 170 |
| Tooling PR tasks | - | - | 2 |
| PR 2 production lines (guessed) | 180 to 240 | 235 to 310 | 240 to 320 (about 1.33x the approved size) |
| PR 2 tasks | 6 | 8 | **7** |
| PR 3 production lines (guessed) | 60 to 95 | 65 to 100 | 70 to 100 |
| PR 3 tasks | 4 | 4 | 4 |
| All PRs, production | 240 to 335 | 300 to 410 | 320 to 430: 310 to 420 for PR 2 and PR 3, plus about 10 in the tooling PR (about 1.3x) |
| Night files | about 14 | about 19 | about 23 |

The growth is inside the 2x signal, and with the tooling in its own PR (the user's
decision) no PR has more than seven tasks. What revisions 3 and 4 added to PR 2: the split of the
purge and its call from the existing root-tracing hook (10 to 15 lines), the "idle before" test and the ABI bump (about
5), less the dictionary condition and the record text that moved to the tooling PR.

**Tasks.**

Tooling PR, two tasks (8.1); no behaviour of compiled code changes:

1. **The checker**: `--slow` and `--site`, with their failing cases in
   `scripts/tests/test_census_check.py`.
2. **The record and the runner**: the slow-call line's block and kind suffix; the `census=`
   directive, with its failing case in `scripts/tests/test_run_night_tests.py`.

PR 2, seven tasks:

1. **Red**: the fixtures of 8.2 with their directives, failing with "no site has record
   `js.rt.initelem:hidden`"; the allocator's Rust test of 5.1 failing. (The hint's Rust tests
   of 5.2 cannot be written before the hint has a syntax; their red step opens task 5.)
2. **Signature**: `cacheIdx` on the helper, the split of the shared signature, every caller
   of the table in 5.5; baseline passes none. Verified by "no behaviour change" (all night
   tests in both lanes; the snapshot flow of 8.6 with an array literal and an accessor).
3. **The row constant with its ABI bump, the row allocator and the arm with case 1**, the
   populate not yet called. Verified on its own: every hidden define has a record, its slow
   calls equal its executions (an empty row never hits), the allocator's Rust test passes,
   a version-mismatched pair is refused, results unchanged.
4. **The collector rules and the populate**: `NightInvalidateSiteRows`, its call from the
   `TraceRoots` hook, the fill predicate with its unit test (the pinned case count in
   `scripts/test-layout-table.py:12-13`, checked at `:44-45`, is raised with it), the
   populate. Verified on its own: the case-1 fixtures go green
   (slow calls drop to their bounds), and the collection fixtures pass and their mutants
   fail.
5. **The hint**: first the round-trip and negative tests of 5.2, failing; then the
   prediction function, the op's field, printer and parser, the
   lowering's validation, case 2. Verified by the round-trip and negative tests and the
   case-2 fixtures going green.
6. **Mutants and existing fixtures**: every mutant of 8.2 shown red for its reason or
   recorded as a survivor; existing word fixtures extended.
7. **Verification and measurement**: the gates of 8.5 and 8.6, the census of 8.4, the
   timing of 8.7 and the stop conditions.

PR 3, four tasks:

1. **Red**: the fixtures of 8.3 with their `js.rt.checkprivatefield:throwhas` bounds, and
   the test-only shell functions for the hook.
2. **The hook rule**: the two host-block words at +64 and +68, the builtin cells moved to
   +72, their constants and asserts on both sides, the ABI bump, the extern declaration
   (6.2). Verified on its own by the offset asserts and the layout test's unit case.
   **That the published address reads the default after install is shown one task later**,
   by the hook fixture of 8.3 once the arm reads the words (task 3), with no new runtime
   accessor: the published address can be observed only where an environment is
   installed, the compiled lane, and only through compiled code. Revision 4 as approved
   said here "and by a C++-level check that the published address reads the default after
   install". The change is **a coordinator default, not a user decision** (section 12
   item 14; the plan's point D10, which prices the alternative).
3. **Pairing and the check arm**; task 1 goes green.
4. **Mutants, verification, measurement** against the 1.25 target.

| PR | Production lines (guessed) | Tasks | Tests |
|---|---|---|---|
| Tooling | about 10 (the slow-call line) | 2 | about 170 lines: checker rules, runner directive, their tests |
| 2 | 240 to 320: lowering arm 60 to 80; row allocator 10 to 15; op field, print, parse 30 to 40; hint validation 10 to 15; builder 20 to 25; runtime populate, fill rules, constants, `cacheIdx` 80 to 105; purge split and its call from the root-tracing hook 10 to 15; signature split, call sites and ABI bump 20 to 25 | 7 | about 18 night files, 6 Rust tests, 1 C++ unit test |
| 3 | 70 to 100: check arm 25 to 35; pairing 15 to 25; hook rule (the two host-block words, the moved cells) and ABI bump 25 to 35; counting unpaired checks about 5 | 4 | about 5 night files, 1 Rust test, the shell test functions |
| All | **320 to 430** (310 to 420 for PR 2 and PR 3, plus about 10; about 1.3x the approved 240 to 335), against the parent's 700 to 910 for its two outlines | 13 | |

The components are chosen to add up to the headline ranges (in revision 2 they summed to
230 to 310 and 65 to 95 against headlines of 235 to 310 and 65 to 100).

The scratch prototype is 46 lowering + 40 helper + 27 populate lines without the hint, the
word rule, the collector rules, the allocator or the argument.

## 10. Out of scope, follow-ups

- **Private reads (follow-up, own design).** A read is two helper calls
  (`js.rt.checkprivatefield 1, 5`, then a keyed get): 43.7 ns against 1.3 for `this.x`
  (measured), of which 18 is the check, 14 the engine's by-value lookup over a cached slot
  and 12 the remaining call. With the prototype of PR 2, PrivSum/PubSum is 2.02x and the two
  reads are about 130 of the 180 ns left; the check stub takes it to 1.71x (measured);
  read-side work would go towards 1.3x (guessed). A helper-side cache with no check reaches
  12.6 ns (measured); an inline arm was not prototyped. The same (shape, symbol) row
  applies, and a hit also proves presence, which removes the `ThrowHasNot` check.
- **Private writes.** 87.6 ns against 0.8 (measured), and a private write drops TYPES
  (parent spec section 10).
- **Rows for privates-only classes** (1b open choice 3, plan `:2651-2656`). Unchanged here:
  they have word 0 and take case 1. Whether a row now pays is a separate measurement.
- **Baseline-tier arm**; a helper-side table behind the arm (5.9); two-phase classes with a
  private (1b follow-up 4); `static` privates, private methods and accessors; derived-class
  initialization as such (an initializer function's hidden defines get the arm, with case 1
  at least; whether such a site ever carries a hint was not established).
- **An issue to be filed** (by the coordinating session): the runtime's slice callback
  stays installed after the context's state is destroyed and reads that state on the
  collections the engine runs during teardown (section 7). Read, not reproduced.
- **Filed issues this spec leaves open.**
  - **#102**: named add-transition rows can be filled with a pre-collection shape address
    and are replayed without a barrier, and the engine can skip the slice callback that
    purges the caches. PR 2 closes one part of it (the site rows and the generation no
    longer depend on the slice callback, 5.7) and says so in its description; the fill
    rules for the named rows and the other caches' purge stay with the issue.
  - **#103**: the snapshot tool should compare each resolved helper's function type with
    the signature the compiler calls it with (5.5).
- **Unexplained costs inside the generic define** (section 11): not filed, by the user's
  decision (section 12, item 5).

## 11. Risks and what is not verified

Risks.

- **The design differs from the measured prototype** in four places: the word rule (5.4)
  instead of a cached whole word; the hint; the collector rules, which send defines made
  during a collection to the helper; and, in PR 3, a real arm with a hook test where the
  measurement had a stub. Every speed number for the design is a projection.
- **The class-word rule is tied to its two C++ owners by tests, not by construction**
  (section 7).
- **The collector proof rests on the engine tracing roots at the start of marking, in the
  same step that turns barriers on**, and on the conditions listed in 5.7. It was read in
  the 161.0 source, not run, and must be re-read at an engine bump.
- **The other caches are not improved**: outside the site rows and the generation, #102
  stands as filed.
- **Pairing by MIR shape** (6.1) can be broken by a later pass. It then costs speed, and
  the slow-call bound shows it.
- **The default hook is reached by an undeclared symbol** (6.2): a link error if the engine
  changes it.
- **Thrash** on twice-evaluated classes and megamorphic sites (5.9): bounded, not measured.

Not verified.

- **How often the collector is in progress** on the timed programs, and so what the
  collector rules cost. Measured in PR 2 with a stop condition (5.7).
- **The new step of the root-tracing hook under a real collection.** That zeroing the site
  region and moving the generation from inside root tracing is harmless was argued from
  what the function touches (linear memory only), not run. Whether the whole of
  `NightPurgeMovableCaches` could run there was not examined.
- **The fill predicate's unit test** runs only in the build configuration that has the
  runtime's unit-test program.
- **Holding the shell's collector mid-collection** (`startgc`, `gcslice`, `gcstate`) and
  `gcparam`: the engine has these testing functions (`ff:builtin/TestingFunctions.cpp:10704`,
  `:11079`); that this shell exposes them and that they behave deterministically here was
  not checked.
- **The block in the slow-call line** (8.1): that a (script, block) pair names one lowered
  site in every case (a function lowered twice, an inlined copy) was not traced; the
  checker fails closed if it does not.
- **`ff:` sources against the release.** The `.cpp` files cited are from the checkout the
  release is built from, at least one patch behind `-5`; they were not compared with the
  release's binary.
- **A collection inside the fill** (8.2): the route through `gcparam` was tried and does
  not work, and no test-only switch is built (section 12, item 13). So no test at the
  JavaScript level shows the generation comparison refusing a fill: "generation test
  dropped" is a recorded survivor there, killed only by the predicate's unit test.
- **Fixtures marked *not run*** in section 8: designed in review, not executed. In
  particular the hinted foreign callee for case 2's key and a layout with a range claim
  after a leading private may not exist; each then becomes a recorded survivor. Recorded
  survivors already known: each in-progress test dropped alone, "idle before" dropped and
  the generation test dropped at the JavaScript level (the unit test kills these), and the
  hook's call dropped.
- **Which values the populate samples, and when** (the generation and the collector's
  state before the engine define, both again after it): the unit test covers the predicate,
  not its arguments; a sample taken at the wrong moment is covered by review only (the
  one-slice collection fixture that would have shown one is not buildable, 8.2).
- **A word with RANGES and without SLOTS**: whether one is reachable at a private-define
  site was not established.
- **The two-site word rule is tied by tests** (section 7), by the user's decision. Two of
  the ties are checks of emitted constants, and the RANGES mutants need a layout
  that may not exist (8.2).
- **Which form a fixture's class takes** (section 4) was read in the engine's front end,
  not dumped for each fixture; that the initializer-function form lowers to a paired check
  is shown only by the bounds of 8.3 once they run.
- **Exit allowances** name a script id and a pc; they are read from the red run and change
  when a fixture file is edited.
- **The census under `--mir-stress 3`**: not known whether the counts hold.
- **The first private field of an object costs about 100 ns more** than later ones on head
  (Kpriv1 - K0 = 275; (Kpriv4 - Kpriv2) / 2 = 171). Inside the generic define; cause not
  found. Gone with the prototype's arm (36 and 37).
- **Objects with a class word pay about 50 ns more per generic define** than word-0 objects
  (P2). The add hook is 12 to 20 of it; the rest was not found. Gone with the arm.
- **No profile.** No `perf` on the host: every number is a difference between builds, and
  the inside of `JS_DefinePropertyById` (100 to 125 ns) is not split.
- **Timing conditions.** Three pinned streams at once on a shared host, 3 or 4 passes;
  differences under about 20 ns per construction on private programs are noise.
- **Prototype coverage.** The prototypes passed the 167 night tests in the AOT lane only;
  the interpreter lane, jit-tests and jstests were not run on them. The check arm, the
  pairing rule and the hook rule were not prototyped at all: PR 3's 1.05x is a stub's
  bound.
- **Non-plain receivers** miss by the vouch's plain-object test: read, not run.
- **Baseline-heavy programs**: what they pay is not measured.
- **Snapshots with warm rows**: no flow that takes one was found; not exhaustively traced.
- **Line counts** are guesses anchored on the scratch diff.
- **Lpriv and P5priv are faster than their public twins with the prototype's arm** (0.94 to
  0.97x): not investigated.
- **`docs/agents/org.md`** in this repository is still the stale copy (#101); this document
  followed yurtos-rules.

## 12. The user's decisions

Dated 2026-12-15 unless an item says otherwise. Those after Gate 1 were relayed by the
coordinating session; items 11 to 13 were answered by the user directly to it. Item 14
is not the user's decision and says so.

**Gate 1 (at `09cbfcb`).** The user approved revision 1 with the proposed answers:

1. **The host hook rule: H3** (helper when the engine's hook word is nonzero; offsets
   pinned by `static_assert`; if they cannot be, the choice goes back to the user).
   **Reopened by review round 1 and decided again, item 6.** The record of what was
   approved and why it failed is in 6.2.
2. **PR 2 on its own** is held to its correctness gates and its census, with Priv/Pub
   reported; if the head measures above 1.50 the work stops and comes back to the user.
   The 1.25 gate applies after PR 3.
3. **The hint goes on the op (S4)**, not the word test in the row. Confirmed again, item 8.
4. **Baseline gets neither arm nor fill (S5).** Not measured on baseline-heavy programs.
5. **The two unexplained costs of the generic define are not filed as an issue**: both
   vanish with the arm; the text stays in section 11.

**After review round 1.**

6. **The host hook rule is "fast path on the default hook"** (6.2): the runtime records the
   engine's default hook; the fast path runs only while the live hook word still equals it;
   any other value goes to the helper, which runs the hook. No baked engine offsets. The
   spec adds one detail to the rule as relayed: the default is taken by name, not by
   reading the word at install, for the reason given in 6.2.

**After revision 2 and review round 2.**

7. **T1: three PRs.** The census tooling moves into a small PR ahead of PR 2, which then
   has seven tasks.
8. **Keep the hint: an explicit exception to the single-owner rule.** The class-word rule
   stays in two places, the C++ owners and the arm, tied by the lowering's validation of
   the hint and by tests that compare the helper's word with the arm's (section 7). The in-row alternative was put to the user and
   declined.
9. **T2: a test-only switch is allowed.** If no JavaScript route can force a collection
   inside the fill, a one-shot switch in the helper, compiled only under the test-hooks
   build flag, may be used (8.2). **Replaced by item 13.**

**Reported to the user, not a decision.**

10. B2 is about 3.5x the smallest sound option B, over the 3x rule, because B cannot reach
    the target at any size (section 9). No objection so far.

**After review round 4 and the plan's review round 1 (2026-12-15 and 2026-12-16).**

11. **The spec is approved at `6748e27`** (revision 4): Gate 1 again, after review.
12. **The two hook words live in the host-constant block, not in the per-context state**
    (6.2; the plan's point D1). Compiled code reaches no context state today, so the
    placement of revision 4 would have put an engine offset into compiled code. The words
    are at +64 and +68 of the block and the builtin cells move to +72, with assertions on
    both sides; this is the ABI-visible change PR 3's version bump covers. What is
    published is tested in the compiled lane only: the interpreter lane installs no
    environment.
13. **No test-only switch and no second runtime library** (8.2; the plan's point D3). The
    fill rule is tested by the truth-table unit test of the pure predicate only. The
    fixture "a collection inside the fill" is recorded as not buildable from JavaScript
    (probes `/home/user/nm-logs/slice2/plan-step0/gc3.js`, `gc4.js`, `gc5.js`), and the
    generation-comparison mutant as a survivor at the JavaScript level (8.2, section 11),
    covered by the unit test and by review. This replaces item 9.

**A coordinator default, reported to the user; not a user decision.**

14. **Where "the published address reads the default after install" is verified** (section
    9, PR 3 task 2; the plan's point D10): one task later, by the hook fixture of 8.3
    once the arm reads the words, and by no check of its own in task 2; no new runtime
    accessor. Coordinator default, reported to the user 2026-12-16, no objection
    received; the user's Gate 2 approval of the plan covers it. The user was asked twice
    and did not pick; the coordinating session told the user that it proceeds with the
    recommended default unless they object. The alternative not taken is an
    always-compiled runtime accessor and a `"state"` mode of the test-only shell function
    (the plan's D10 has its size).

**After PR 2's first measurement (2026-12-16).** PR 2 at `da1062e` measured Priv/Pub at
1.418 and found P5priv all slow and about 38 to 44 ns slower than the base
(`/home/user/nm-logs/slice2/pr2/p5priv-investigation/`). The user was asked and chose, in
each case, the recommended option.

15. **"Skip the refill."** The helper, before it samples, tests whether the site's row
    already holds (the receiver's shape, the key) and then neither samples nor calls the
    populate (5.5, step 0). Nothing else changes: no new word case, no layout change, the
    fill rule G1 and what a row may hold are as approved. P5priv's define stays a slow
    call in PR 2 and its census line is expected all slow (8.4, 5.9).
16. **"Keep, record why."** The `Ty::Ctor` arm of `ctor_private_entry` stays, as a recorded
    mutant survivor (5.2).

**Proposed here and not yet put to the user.** None needs a decision before planning. One
alternative is reported for the user to see: keeping the hint and also letting the populate
certify the word change into the row (section 7), which would make the C++ owners the only
definition at a guessed 15 to 20 lines and two loads per case-2 hit. The
collector rules of 5.7 (G1) and the two ABI bumps (V1) follow the coordinating session's
direction and the repository's rule.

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

- PR 2, per field: 168 to 200 ns of the 203 to 227 (`l1` is a working prototype of the arm,
  without the hint, the word rule and the collector rule of this revision, so this is a
  projection for PR 2 and not only a bound).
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

Read for revision 1 and run on the clean build, not kept as evidence: the shell has
`gc`, `minorgc`, `startgc` and `gcslice` and no `gczeal`; two evaluations of one class
through one constructor site end with the same class word (`000b0001`).

## Review log

### Round 1, at `d5f30af`: Codex, Astra, Claude; all "changes required"

Every finding was checked against the code before it was acted on. "Resolved" names the
section that now holds the answer.

| Finding | Disposition |
|---|---|
| Codex C1, Astra 1, Claude I1: the populate can publish an old-shape address read before a define that collects | **Resolved**, 5.5 and 5.7: generation sampled before the define, fill skipped if it moved; a fixture for a collection inside the fill (8.2), whose route is not yet verified. The same pattern on head is out of scope, issue to be filed (5.7, section 10). Detail differing from the reviews: of the three named fills, `:3479` and `:4676` publish a pre-call address directly; `:4646` (and `:3382`) inherit it through the generation-tagged tables |
| Codex C2, Astra 2, Claude I2: unbarriered inline shape store and weak row lifetime left "not verified" | **Resolved**, 5.7: rule G1 (fill only while the collector is idle and the generation is unchanged) with a proof from the engine source and its invalidation conditions. Claude's prepare-phase window was confirmed (`ff:gc/GC.cpp:4481-4499`). The barrier test in the arm (Codex's and Claude's suggestion) was evaluated and rejected: it costs on every hit and does not cover the sweep phase. Astra's variant is what was adopted, with the engine's own predicate instead of a flag kept by the callback |
| Codex I1, Claude I5, Astra 8: the approved hook rule never takes the fast path (the engine installs a default hook); `offsetOfRuntime()` is not `constexpr` | **Resolved**, 6.2 and section 12: confirmed in the source; the rule was returned to the user and decided again ("fast path on the default hook", no baked offsets; the hook word's address is published in the context state, as Claude preferred). The default is taken by name (verified `T` in the pinned library) |
| Codex I2 (six fixtures), Astra 6, Claude I4, M1, M2, M3: mutants that their fixtures cannot kill | **Resolved**, 8.2 and 8.3: shape compare by two receiver shapes at one site; key compare at one lowered site; PR 3 key compare with the other key present; CLOSED mask recorded as redundant; case 2's key by a hinted foreign callee; purge by a compulsory refill; value barrier with a tenured receiver and a nursery-only reference; "vouched only" recorded as probably equivalent; case 2's slot gets Claude's candidate route before a survivor is recorded. Several of these are marked *not run* |
| Claude I3: nothing committed asserts the arm ran | **Resolved**, 8.1: the `census=` runner directive, the `--slow` rule and the record suffix; it is the red test of both PRs |
| Codex I3, Astra 7, Claude I6: the census gate has wrong expectations and no defined bound | **Resolved**, 8.1 and 8.4: per-program stamp expectations (P2 and P5priv have no row; Lpriv has two `ctor.publish` blocks; verified in the logs), `ThrowHas` counted under its own record, unpaired checks counted, a numeric bound with a minimum of 1, and the checker's failing cases |
| Codex I4, Astra 5, Claude "also noted": the signature change misses two baseline callers and silently changes `init_elem_getset`'s shared signature | **Resolved**, 5.5: all callers enumerated, the signature split |
| Codex I4, last part: a pre-made image with the old helper type passes the registration version | **Rebutted in part, deferred in part**, 5.5. True that helpers are resolved by name with no type check (`compiler/src/wasm/mod.rs:54-62`, `:841`). But the result is a call with seven operands to a six-parameter function, which fails WebAssembly validation at load: not a silent ABI change, and no different from any earlier helper change. A general type check is its own change, filed as #103. **Superseded in round 2**: the version is bumped after all (Claude I1 below) |
| Codex I5, Astra 3 (first half), Claude M5: the hint's layout fact is trusted, and the receiver's two forms | **Resolved**, 5.2: the lowering validates `(K, i)` against the module layout as a hard precondition, for parsed MIR too, with negative tests; the prediction function accepts both receiver forms |
| Codex I5, Astra 3 (second half), Claude M4: case 2 duplicates D6; two owners, and the store mask is a third party | **Resolved as a stated limit, with an alternative deferred to the user**, section 7: both C++ owners are listed; a single owner is possible only with the in-row form the user declined at Gate 1, which is reported, not adopted; the tie under the decided design is the validation plus differential fixtures |
| Codex I6, Astra 4: row identity and pairing need an allocation contract | **Resolved**, 5.1 and 6.1: one get-or-allocate function keyed by the lowered define instruction, order-independent, with its test |
| Codex M1, Astra 4, Claude nit: a site costs a 128-byte stride; the nursery sweep is its own owner | **Resolved**, sections 4, 5.1, 7 |
| Astra 4: document the reserved range and its zero initialization for snapshots | **Resolved in part**, 5.6: the citation is corrected; that the claimed range reads as zero was not traced and is listed in section 11 |
| Codex M2, Astra 9: "the arm makes no call" is wrong (post-barrier leaf helper) | **Resolved**, 5.3 and 5.8 |
| Codex M3: close the shape-determinism question from the engine source | **Resolved**, 5.8, with one new populate condition (the dictionary-conversion bound) that the reading produced |
| Codex M4, Astra 9: measured results against projected gates; the ratio's calculation | **Resolved**, header, sections 1, 2, 8.7, 9, 11 |
| Astra 9: PR 2's populate task is not independently observable | **Resolved**, section 9: the arm lands first with empty rows (slow calls equal executions), the populate second (slow calls drop) |
| Codex nits, Astra 9, Claude M6: stale status text | **Resolved** throughout (header, summary, section 2, decision table, 6.2, 9, 12) |
| Codex nit, section 8: "existing fixtures unchanged" against added warm loops | **Resolved**, 8.2: assertions kept, files extended and listed |
| Codex nit, section 4: the inference from "nobody calls the setter" | **Resolved**, section 4 |
| Codex nit, section 11: the stale policy copy | No change needed: already recorded (#101) |
| Claude nit: no store before the last compare | **Resolved**, 5.3 |
| Claude nit: a twice-evaluated class sets bit `i` by occupancy | **Resolved**, 5.8 |

**Consequences for size**, reported to the user: PR 2 grew from 6 to 8 tasks and from
180-240 to 235-310 production lines (guessed); B2 is now about 3.4x the smallest sound
option, over the 3x rule, for the reason in section 9.

### Round 2, at `b024486`: Claude, Astra; both "changes required" (Codex's run failed and is being repeated)

| Finding | Disposition |
|---|---|
| Astra critical 1, Claude M1: when the engine cannot record a slice it skips the begin callbacks **and both end callbacks**; a collection can pass with no purge and an unchanged generation, so the fill rule accepts a moved address and warm rows survive | **Resolved**, 5.7: confirmed (`ff:gc/Statistics.cpp:1233-1238`, `:1290-1306`). The site rows are now emptied and the generation moved from a root tracer at the start of marking, which runs in the same call that turns barriers on and does not consult the statistics; the fill rule also requires an idle collector before the define. The proof no longer uses the slice callback. A per-hit check of the engine's collection number was costed and not needed |
| Claude I1: "registration version not bumped" contradicts the region-shape header's rule; PR 3 changes no signature, so a PR 3 compiler on a PR 2 runtime would read past the old context state | **Resolved**, 5.1, 5.5, 6.2: `NightAotAbiVersion` is bumped in PR 2 and in PR 3; the "refused at validation" argument of revision 2 is withdrawn; #103 is cited for the tool's missing type check. This replaces round 1's disposition of Codex I4's last part |
| Astra 2: sums cannot prove that one lowered site saw both keys, nor which fields of the fixed-slot fixture missed | **Resolved**, 8.1: the slow-call line names its block, and the checker gains `--site RECORD=EXEC:MIN..MAX`, matched one to one with the executing sites; used in the two-key fixtures of both PRs, the shape fixture, the fixed-slot fixture and the non-extensible fixture |
| Astra 3: "vouched only" has a reachable witness (a private field can be added to a non-extensible plain object, and the helper does not vouch for it) | **Resolved**, 8.2: confirmed (`ff:vm/NativeObject.cpp:1728-1733`, `tests/jit-test/night/private-semantics.js:110-111`, `NightRuntime.cpp:4737-4739`); the fixture requires the field present and every define slow. Revision 2's "probably equivalent" is withdrawn |
| Astra 4, Claude nit: the dictionary guard dereferences a null map for a first field; the bound is implied by the fixed-slot condition | **Resolved**, 5.5 and 5.8: the condition is removed as implied (every property of a plain object has a slot, so fewer than 16 properties), with the reason; a debug assertion keeps the engine's null-safe form |
| Astra 5, Claude M2: a minor collection can zero private rows when an unrelated named site set the nursery flag, without moving the generation; an alternating one-row site misses every time; so "once per (shape, key)" and "minorgc adds none" are wrong | **Resolved**, 8.1 and 8.2: confirmed (`NightRuntime.cpp:4004-4012`, `:3470`, `NightInlineCaches.cpp:133-136`); each fixture derives its bound from its own sequence, the major-collection fixture has no `minorgc()`, and the minor-collection row allows either outcome |
| Claude M3: the "case 1 mask: SLOTS" mutant survives on a word that still has CLOSED | **Resolved**, 8.2: the receiver's word must have SLOTS and neither CLOSED nor RANGES, asserted before the define; the RANGES row gets the matching requirement |
| Claude M4: the two-owner word rule must be an explicit user decision | **Resolved**, sections 3, 7, 12: the user decided "keep the hint" on 2026-12-15 |
| Claude M5: the "no fill during a collection" count assumes the engine starts no slice of its own | **Resolved as far as it can be without running it**, 8.2: small n, `gcstate()` asserted before and after, marked *not run*, with the survivor fallback |
| Astra 6: the error-order witness with `#x = f()` exercises an unpaired check | **Resolved**, 8.3 (as corrected after Codex's round-2 review: that fixture is paired too, and the unpaired check is tested on parsed MIR); the paired shape-compare mutant gets a simple initializer with a distinguishable earlier value |
| Claude nit: a chained slice callback must not run compiled code at `GC_CYCLE_BEGIN` | **No longer a condition** for the site rows (5.7): a row filled there is emptied at the start of marking. Listed as such |
| Claude nit: place the two context words directly after the property-cache base | **Resolved**, 6.2: offsets 4 and 8 |
| Claude nit: `--slow` sums over sites that never fill | **Resolved**, 8.1 and 8.4 |
| Claude nit: the directive passes `--allow-exit` through | **Resolved**, 8.1 |
| T1 (eight tasks), the test-only switch, B2's size | Decided or reported by the user, section 12 items 7, 9, 10 |

**Consequences for size**: three PRs; PR 2 has seven tasks and 245 to 325 production lines
(guessed), about 1.35x the approved size; section 9 has the table.

### Round 2, continued: Codex, at `b024486`, "changes required" (handled on top of `8f303bf`)

| Finding | Disposition |
|---|---|
| Codex C1: the fill rule and the row lifetime do not survive a skipped slice callback; the first slice of any collection can hit it; an incremental collection whose first callback is skipped leaves the arm active during marking | **Already resolved** in revision 3 (5.7), and the evidence is now cited there: the slice record does not fit the list's inline storage and the list is freed per collection. Both cases are covered: a one-slice collection still passes through the start of marking, where the tracer empties the rows and moves the generation whatever the statistics did; and during an incremental collection the rows stay empty, because fills are refused while a collection is in progress by the engine's own state, not by a callback. The engine collection counter Codex suggests was costed in 5.7 and not needed |
| Codex C2: a PR 2 image passes a PR 3 compiler | **Already resolved** (5.5, 6.2): version bump in both PRs |
| Codex I1: the non-literal initializer path evaluates the initializer before the check; one such field, or a base class, moves the whole sequence out of the inlined form and loses the hint | **Resolved**: confirmed in the front end. Section 4 describes both forms; 6.1 says every engine-emitted `ThrowHas` is next to its define; 8.1 has a rule per form; 8.3 replaces "`f` does not run" with a later field's side effect, and tests the unpaired check on lowered MIR; the intermediate-word and slot-mismatch fixtures of 8.2 are Rust tests on the lowered body. Every fixture of 8.2 and 8.3 was re-read against the two forms: the return-override fixtures are in the initializer-function form and need case 1 only; the hint and word fixtures use number-literal fields only |
| Codex I2, remaining parts: bare mnemonics and seven ordinary `js.rt.initelem`; expected throws are counted exits; the census run drops the lane's configuration; alternating fixtures; the two missing table entries | **Resolved**, 8.1 and 8.4: counts of hidden defines go through `--site` on the suffixed record, and `--op` is no longer mandatory; one `--allow-exit` per expected throw; the census options are appended to the lane's; "warm in a group, then mismatch" is a rule; W3lead is 2N and 2N, P5priv N and N (read from the logs: the constructor's blocks, 14,100,000 each) |
| Codex I3: the word rule still has two implementations; the tying fixtures could not fail; the user's hint decision does not settle it; evaluate "hint plus certificate" | **Decided by the user, tie rebuilt, alternative reported** (section 7, section 12 item 8): recorded as the user's explicit exception to the single-owner rule. Codex is right that the revision-2 fixtures could not fail; the tie is now a differential on inlined-form classes with stated mutants on the C++ side and on the arm side, plus Rust tests where JavaScript cannot reach. The combination is evaluated in section 7 and not adopted |
| Codex M1, M2 | **Already resolved** (8.2; 5.5) |
| Codex M3: the snapshot zero-initialization can be closed | **Resolved**, 5.6: `nightmonkey/src/main.rs:603-618`, `nightmonkey/src/image.rs:48-55`; the item is removed from section 11 |
| Codex nit: pre-barrier citation | **Resolved**, 5.7: `ff:gc/Cell.h:549-583` |
| Codex nit: CLOSED is redundant on stamped words only | **Resolved**, 5.4 and 8.2 |
| Codex nit: component sums against headlines | **Resolved**, section 9: the components add up to the ranges |

**Consequences for size**: no production line moves. Tests: PR 2 has 5 Rust tests (was 3),
PR 3 has 1, the tooling PR about 160 lines (was 150). Tasks unchanged: 2, 7, 4.

### Round 3, at `af991a2`: Claude approved with nits; Codex and Astra "changes required"

| Finding | Disposition |
|---|---|
| Codex I1, Astra 1: a root tracer registered by the runtime outlives the state it reads; a collection pending in its prepare phase at teardown, or a hook replacement, calls it on freed state | **Resolved**, 5.7 and 7: confirmed (`ff:vm/JSContext.cpp:222-224`, `ff:vm/Runtime.cpp:213-245`, `runtime/NightHooks.cpp:54-68`). No tracer is registered any more: the invalidation is one step inside the existing, state-guarded `TraceRoots` hook, which the engine calls from the same root trace at the start of marking. Proof step 1 and the invalidation list are redone; a teardown fixture is added and marked weak. The slice callback's own lifetime is an issue to be filed |
| Codex I2, Astra 2, Claude N1: `[P]` and `[P, P]` have no row; a private-last probe can come after a publish that hides the field bit; RANGES on the result says nothing about RANGES before | **Resolved**, 7 and 8.2: confirmed (`compiler/src/likelier/emit.rs:326-350`, `build/ctors.rs:33-38`, `lower/stamps.rs:87-93`, `stamp.rs:46-54`). The differential uses rows left incomplete at the probe by a later public store, asserts the sentinel, key and field bits on the probed word, and shows from the dump that no stamp precedes the probe. The RANGES mutants need a range-claimed layout with a leading private, else survivors. (This entry first called the TYPES mutant a survivor and required that no stamp precede the probe; both were wrong and are corrected in round 4) |
| Codex I3, Astra 3, Claude N2: the collection fixtures cannot isolate the three fill conditions | **Resolved**, 8.2: the predicate is a pure function with a truth-table unit test in the runtime's existing C++ test program; the one-slice collection inside a define stays as the witness for the generation comparison; the single-condition mutants are recorded survivors at the JavaScript level, with the reason. No purge-suppression switch is added |
| Codex M2, Astra 4, Claude N3: `--site` matches a distribution, not a field | **Resolved**, 8.1 and 8.2: the assignment rule is stated with its limit and a checker test for exchanged counts; the fixed-slot fixture is two files with one executing site each |
| Codex M1, Astra 6: the inlined form has more conditions (pref, eager constructor, names, decorators, at most eight fields) | **Resolved**, 4 and 8.1: full predicate; hinted fixtures set the pref; the 18-field class is gone |
| Codex M3, Astra 5: PR 3's components sum to 70 to 100; tooling 150 against 160 | **Resolved**, section 9: 70 to 100; all numbers recomputed with the smaller hook change |
| Nits: the ABI constant is one literal with generated copies; Astra 6's round-2 wording; a stale section 11 reference; PR 2 task 1 and the 5.2 tests; the header status | **Resolved**, 5.5, this log, 11, 9, header |

**Consequences for size**: PR 2 is 240 to 320 production lines (was 245 to 325), PR 3 70 to
100, all three PRs 310 to 420 plus about 10 in the tooling PR. Tests: PR 2 gains one Rust
test, one C++ unit test and two night files; the tooling PR's tests grow by about 10 lines.
Tasks unchanged: 2, 7, 4.

### Round 4, at `6b95c05`: Claude approved; Codex and Astra "changes required", no design finding

| Finding | Disposition |
|---|---|
| Both: the TYPES mutant is not a survivor; a keyed construct-time word carries TYPES for a layout that predicts field types | **Resolved**, 7, 8.2, 11: confirmed (`compiler/src/wasm/mir/stamp.rs:142-152`; `tests/jit-test/night/private-vouch.js:21-39`). The differential uses typed `[P, a]`-style layouts, asserts TYPES on all three probed words, and names the mutant on the helper side and on the arm side |
| Both, Claude N2: the differential must not require that no `ctor.publish` precede the probe | **Resolved**, 8.2: confirmed (`build/op_calls.rs:83`, `build/ctors.rs:40-63`, `lower/stamps.rs:51-60`). The proof is the sentinel, key, private bits and TYPES on the probed word; a conditional publish that declines is accepted; the citation is corrected |
| Codex M1, Claude N1: an install can fail after the regions are recorded | **Resolved**, 5.7: the step may then run on a validated, empty region, which is harmless |
| Numbers: total of the three PRs; night files | **Resolved**, section 9: 320 to 430 in both tables; about 23 files |
| Claude nits: the populate's sampling points; the unit-test program's pinned case count; one file per layout | **Resolved**, 11, 9 (task 4), 8.2 |

### After the approval: decisions 12 and 13 (2026-12-16)

No review round. The plan's review round 1 (on `2368623`) confirmed two points the plan
had raised against this document, and the user decided both (section 12).

| Point | Edit |
|---|---|
| The hook words' home (plan D1): revision 4's "context state that compiled code already reaches" does not exist | 6.2 mechanism rewritten for the host-constant block, with the offsets (+64, +68; builtin cells to +72), the assertions and the lane; sections 3 (V1), 5.6 and 9 (PR 3 task 2 and its line of the size table) follow. **Corrected 2026-12-16 (the plan's review round 2, M3):** one part of the section 9 edit does not follow from decision 12, namely where "the published address reads the default" is verified; it was marked there as pending the user's answer to plan D10. **Settled 2026-12-16 without a user decision:** no answer came, and it is recorded as a coordinator default (section 12 item 14); section 9 is edited to match |
| Codex's nit in the plan's round 2 (at `40dd55c`): 6.2 listed the derived block bases under the assertions of both sides | 6.2: the offset assertions, the derived arithmetic and the independent layout test are three separate items, as in the plan (PR 3 Task 2) |
| The test-only switch (plan D3): the flag does not reach the runtime, and the JavaScript route does not exist | 8.2 row "A collection inside the fill" replaced by the record of the probes and the survivor; sections 3 (T2), 11 and 12 item 9 follow |

Nothing else in the design changed. Sizes and task counts are unchanged: 2, 7, 4.

### After PR 2's first measurement: decisions 15 and 16 (2026-12-16)

No review round on this document; the edits are reviewed with PR 2. Each is marked
"Amended after approval (2026-12-16, user decision)" where it stands.

| Point | Edit |
|---|---|
| P5priv is all slow and slower than the base: its row fills and never hits, and every call repeated the populate | 5.5: step 0, the pre-check, with its soundness; 5.9: the measured cost (about 35 to 45 ns) replaces "under 10 ns; not measured", and the failure mode "a row that fills and never hits" is added; 8.4: "none is expected" withdrawn, P5priv's line restated as expected all slow, PR 3's check arm projected to hit that row; section 12 item 15 |
| The mutant "the prediction ignores the `Ty::Ctor` form" survives every test | 5.2: why no hint can come from that form today, with the lines read, and the user's decision to keep the arm; section 12 item 16 |

PR 2 grows by one task (the plan's Task 8: about 20 production lines, one unit case, one
fixture extended by 12 lines added and 8 removed); PR T and PR 3 are unchanged, except
that PR 3's unit-case count starts one higher.

### PR 2 code review, round 1, at `f3090ae` (2026-12-16)

| Point | Edit |
|---|---|
| Astra 5: the pre-check's soundness and "a refused populate leaves the row empty" overstate the refusal case | 5.5 and 5.9: a refusal writes nothing (a row warmed by another receiver stays), and any permitted refill for this shape and key would reproduce the held transition; the skipped populate may itself have been a refusal (a collection started during the define) |
| Codex 5: "one fixture line" | the size line above: 12 lines added, 8 removed |

### PR 2 code review, round 2, at `6ea7b55` (2026-12-16)

Claude approved; Codex and Astra "changes required". No production finding.

| Point | Edit |
|---|---|
| Codex (medium): 5.5 still required the debug assertion on the previous-map count that round 1 deleted (`ad50af7`) | 5.5, "No add side effect": the requirement is replaced by the fixed-slot argument the code states in a comment (`runtime/NightInlineCaches.cpp:197-202`), with a note of the amendment. The entry for Astra 4 in round 2 of this document's own review (above) is history and stays as written |
| Codex (low): 5.9's "It never holds the refused shape" is true of a dynamic-slot refusal only (a row holding `(S, K1)` stays when a define `(S, K2)` is refused in the collector's prepare phase) | 5.9: the sentence is scoped to dynamic-slot refusals; the general invariant (a refusal writes nothing; a permitted refill reproduces the held transition) is restated beside it |

### PR 3 as built (2026-12-17)

No review round on this document yet; the amendments are reviewed with PR 3.

| Point | Edit |
|---|---|
| The pairing compared value ids, and a typed receiver's check was left without an arm (found by the census of 8.4: two sites all slow) | 6.1, "Amended in PR 3"; 8.3, the sixth fixture |
| Two `--allow-exit` values per throwing fixture; callbacks passed as arguments | 8.3, "As built" |
| The projection for P5priv's check | 8.4, "Read at PR 3's head": it holds |
| 8.7's target | Measured: median Priv/Pub 0.995 over six passes at PR 3's head, against 1.25 (the plan's log has the table's summary) |
