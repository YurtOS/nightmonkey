# Private-name field defines on the constructor-layout path

Date: 2026-12-08. Issue: YurtOS/nightmonkey#53 (remaining part). Status: design, revision 16
(after review rounds 1 to 14; see the review log at the end). Base: `origin/yurt` at `330ea26`; all
`file:line` references are to that tree. Paths are relative to the repository root.

Approval scope: **steps H, K, T and slice 1 (PRs 1a and 1b) are designed to approval depth.
Slices 2 and 3 are outlines with their known constraints listed; each needs its own design pass
before implementation** (section 9). The part up for approval is about 2.3x to 2.5x the size
first estimated for it; the user decided to continue when it was about 2.2x, and the steps
since (two test-diagnostic additions to PR T) are reported each round (section 9).

## 1. Problem

With `experimental.inline_simple_field_initializers` on, Firefox 161 puts simple field
initializers in a base-class constructor. Public fields (`x = 0`) are `InitProp` and ride the
constructor-layout path since #79 (`compiler/src/wasm/mir/build/op_objects.rs:72`). A private
field (`#x = 0`) is

    GetLocal 0 (this); GetAliasedVar "#x"; CheckPrivateField ThrowHas; Pop; <value>; InitHiddenElem; Pop

and `InitHiddenElem` is a generic `JsRt(RtOp::InitElem)` (`op_objects.rs:91-107`). Three things
go wrong:

1. The scanner records no layout event: `CheckPrivateField` and `InitHiddenElem` take the generic
   path (`compiler/src/likelier/scan.rs:1307-1314`), which replaces the operands with immediates.
2. At run time the add is unpredicted: `NightAddPropCheck`
   (`runtime/NightRuntime.cpp:7767-7857`) finds no row entry for the symbol and clears SLOTS.
3. The define goes through the engine's store choke unvouched, which drops TYPES
   (`runtime/NightObjectWord.h:84-93`).

The constructor's later `this.z = a` then fails `guard.ctor` and every construction finishes in
baseline. Measured (AOT, 2M constructions, 2 fields + 2 constructor stores): public 0.37-0.45 s,
private 2.2-2.3 s, inlining off 1.5-2.0 s.

**Goal.** A base class with private-name simple fields constructs at about public-field speed,
**when its constructor has the supported shape** (section 4): no **recorded** `.call`/`.apply`
delegate event on `this` in it (in practice: no such call; the one exception, a call the
scanner did not record because the event budget was full, is described there), and no
`this.m(...)` call before its last private define. The benchmark class and plain field-plus-store constructors have it. A constructor
outside the shape keeps today's behaviour for its privates (correct, on the generic path, and
exiting to baseline at a late store as measured above); that fallback is named in section 4 and
has its own fixture. The acceptance gate (open question 1) is measured on the supported shape
only.

**Contract.** No guest-observable change: property order, the `TypeError` on a second
initialization, initializer side effects, and every exit path behave exactly as the interpreter.

The shipped engine keeps the pref **off** (yurt-firefox patch 0017). This design needs **no
engine change**; tests set the pref per file, as `tests/jit-test/night/mir-ctor-init-prop.js`
does. Turning the default on is a yurt-firefox change and a new release (open question 2).

## 2. Decisions

| # | Decision |
|---|---|
| D1 | A private field is an **opaque row entry**: "this slot holds a property keyed by some private-name symbol". Occupancy, never identity. |
| D2 | Compile-time identity: a `NameId` in a separate private namespace of `Names`, keyed by the class-scope binding `(scope, slot)`. |
| D3 | In MIR: a slot with no `FieldDef`, marked in a new `Layout.opaque` set. No by-name op can reach it. |
| D4 | On the wire: `0x8000_0000 \| k`, `k` a dense per-module index of the private `NameId`. **Distinct bindings have distinct wire values**, so row equality in the runtime is `NameId` equality in the compiler. This is a **consistency rule**: it keeps the runtime's recomputed prefix relation and bounds equal to the compiler's. With D6 and D9 in place it has no effect of its own on any class word, so it is tested in the Rust wire tests, not by a jit fixture. |
| D5 | The prefix relation has one owner: one compiler function over `NameId` rows, used by all three compiler consumers; the wire preserves it (D4); install recomputes the bound as an independent check. |
| D6 | `NightAddPropCheck` accepts a private-name symbol add at slot `s` **only if entry `s` of the receiver's own row is opaque**. An opaque add never matches through a row that extends the receiver's. |
| D7 | `CheckPrivateField` is not touched in slice 1: it stays the generic op at its own pc. |
| D8 | The layout blob is checked for internal consistency once, before any write, into a copy install owns; the two writes H controls may not land on what install still reads (step H, section 6.2). Each wire change bumps the ABI version. |
| D9 | A row with an opaque entry is stamped **only from a constructing word that carries that row's own early key**, and only if that key is representable (D10). One predicate for first stamps and restamps. Never from a keyless, prefix-keyed or already stamped word, never by the snapshot tool. |
| D10 | One function converts a layout id to its early key and fails for an id whose key does not fit 12 bits. No constructing hint, `guard.ctor`, constructing type or keyed stamp is produced for such an id. |

### The invariant (both reviewers asked for it to be explicit)

> SLOTS on an object whose row has an opaque entry at `i` proves that slot `i` holds a property
> keyed by a private-name symbol. **No consumer may treat occupancy as identity**: nothing may
> conclude that an object has or lacks a particular private name from its layout, and an opaque
> entry may never certify a row's *extension*. Three rules enforce it. Opaque entries of
> different bindings are different values in every row comparison (D4). A private add is matched
> against the receiver's own row only (D6). And SLOTS is never published for an opaque-bearing
> row unless every add to the object was checked against that same row (D9): otherwise a public
> property that borrowed another row's prediction could sit in the opaque slot.

## 3. Identity (question 1)

**Options.** (a) A namespaced name text plus a symbol guard: rejected. Every UTF-16 string is a
legal public property name (`this["#x"] = 1` is `SetProp "#x"`), so a text namespace is
guest-forgeable, and `ctor_set` resolves fields by atom (`ctors.rs:264`): a public store resolving
to the private position would emit `StoreField` into the private slot. (b) Positional opaque slot:
chosen. (c) Leaving the private out of the row: impossible, it occupies a fixed slot.

**Cases.**

- *Class evaluated twice, factories, alternate `newTarget`.* One script, one layout, different
  symbols; each satisfies "a private-name key at slot i". Brand checks stay in the engine.
- *Foreign private stamped onto the object* (a derived class over a base that returns an arbitrary
  object). In an opaque position of the receiver's own row the row stays true by definition;
  anywhere else SLOTS is cleared, as for any mismatching add (section 6.4).
- *Derived classes.* The issue states that 161 inlines only into base-class constructors
  (unverified: engine source is not in this repository). A derived class's privates are added by
  its initializer function; see section 4 for what the scanner change does there.
- *`static` privates, private methods, accessors.* Not inlined; untouched. No claim is made
  about a future inlined brand define.
- *Caps.* A row is **truncated** at `LAY_CAP` = 16, not discarded
  (`compiler/src/likelier/emit.rs:101-110`). A private field past the cut has no row entry: its
  add lands at or past the extension bound, which the add check skips
  (`NightRuntime.cpp:7805-7808`), so the 16-entry prefix stays covered, the builder does not
  advance (section 5), and the constructor's return stamp can still stamp the prefix without
  CLOSED (`NightRuntime.cpp:5681-5701`). This is what a 17th public field does today; the tests
  pin the retained prefix and the unoptimized tail.
- *Duplicates.* One class cannot declare a private name twice; two classes' `#x` are two
  bindings, two ids, two wire values.
- *CLOSED.* "No own property outside the row" (`NightObjectWord.h:71-76`); the private property
  is in the row. Named-absence reasoning (`method_pred`, `emit.rs:2745`) concerns string names.

**D2.** `Names` (`compiler/src/ids.rs:428-470`) gains a side map
`private: HashMap<(u32, u32), NameId>` behind `intern_private(scope, slot) -> NameId` and
`is_private(NameId)`. The id is allocated in the shared `vals` vector (unique across both
namespaces) and is **not** entered in `by_val`. Its text (`#<scope>.<slot>`) is for dumps only:
it is never interned as an atom and never used to resolve a row entry. `AtomTable::intern`
(`compiler/src/wasm/translate.rs:878`) asserts `!names.is_private(name)`.

An opaque entry carries **no type, numeric or range claim** at any level: `ClassFieldFacts`
`prims`, `typed_prims`, `range`, `types` (`compiler/src/facts.rs:152-183`) are all none, enforced
in `emit_class_rows` (`compiler/src/likelier/emit.rs:2868-2929`), the one place that builds
`ClassFieldFacts`: it derives `types` from the class view and `typed_prims` from read positions
independently of the write mask, so each of the four is forced to none there for a private id
(not only by writing a zero claim word).

## 4. Scanner (question 2)

In `compiler/src/likelier/scan.rs`:

1. `CheckPrivateField` (`[obj, key] -> [obj, key, bool]`) becomes a special op: it leaves both
   entries and pushes one immediate boolean.
2. `InitHiddenElem` (`[obj, key, val] -> [obj]`) is handled in `init_hidden_elem` (hook exists:
   `compiler/src/bytecode.rs:394,947`): pop three, push the **same** `obj` entry. If
   `obj.val == Val::Key(CKey::This)` and the key entry is `CKey::Aliased { scope, slot }`
   (`scan.rs:1719-1733`): `n = names.intern_private(scope, slot)`; record the event
   `TEvent::WritePrivate(n)`; `tables.private_inits.insert(Site, n)`.
3. No type constraint is produced for the value.

The scanner does not verify that the binding holds a private name; the fact is a prediction and
the run-time side checks the actual key.

**A new event variant, not `Write` (round 8).** The scanner cannot tell a constructor from a
field-initializer function, and with the pref off every initializer has this bytecode shape on
its own `this`. A private event recorded as an ordinary `Write` would then act on every
consumer of `this_events`. `TEvent::WritePrivate` makes each consumer state its treatment, and
the compiler's exhaustive `match` is the audit:

| Consumer | Treatment |
|---|---|
| event caps (`record_this_event`, `scan.rs:301-318`; `primary_events`, `:55-61`) | excluded from **both** legacy counts: `primary_events` filters it out as it filters `DelegM`, and the total that stops a `DelegM` (`events.len() >= TOTAL_EVENT_CAP`, `:311-312`) is taken over the non-private events. It has its own dedup arm (by id, beside the `Write` arm at `:303-310`) and its own cap of `LAY_CAP` per script. Recording one therefore never changes whether any existing event is recorded |
| row expansion (`CtorRowExpander`, `emit.rs:208-316`) | **kept only from the constructor's own events**, by `expand_ctor_row` below. Never spliced from a delegate, on either channel, in either pass |
| delegate walk for `ctor_publish` (`emit.rs:694-699`) | ignored, like `Write` |
| "completes the suffix" test for delegate restamps (`emit.rs:1263-1272`) | not a `Write`: a delegate's private never completes a suffix |
| shared-constructor candidates (`heap.rs:787-790`, "has any `Write`") | not a `Write`: candidates are unchanged |

**The constructor row is the public row with the privates inserted (rounds 9 and 10, H1).**
Two earlier forms failed. Revision 9 put the rule inside `collect`, but `expand_under` returns
`memo[f]` before `collect` runs (`emit.rs:259-272`), the memo is keyed by script alone and each
expander is reused across all constructed scripts. Revision 10 walked the top's events a
second time and spliced delegates from the memo, but by then the memo holds **completed**
rows, not what the first walk saw: in a delegation cycle, or behind a depth-capped edge
(`emit.rs:263-266`) whose target entered the memo later, the second walk splices names the
first did not, so the constructor row's public part differed from today's row.

**Invariant.** With the privates removed, `expand_ctor_row(top)` **equals** `expand(top)`, in
every visitation order, with cycles and depth caps; or is a prefix of it where `LAY_CAP` cuts
the row. Delegate rows, the memo, the cycle guard, the caps and the participant map are
today's.

**Mechanism: no second walk at all.** `expand_under` and `expand` are not edited. `collect`
gets one change, which is forced by the new variant: an explicit arm in its exhaustive `match`
(`emit.rs:298-307`) that ignores `WritePrivate`, like the `Deleg` arm. Its public-row behaviour
is unchanged. `expand_ctor_row(top)`, used only at the three constructor-row call
sites (`emit.rs:791`, `:801`, `:809`):

1. `pub = expand(top)`, exactly today's call and today's value in whatever state the expander
   is in.
2. If `top` has no `WritePrivate` event, return `pub`.
3. If `top`'s events do not have the **simple shape**, return `pub` (the privates are left out
   of the row). Simple shape: no `Deleg` event at all, and every `WritePrivate` comes before
   the first `DelegM`.
4. Otherwise build the row from two things only, `pub` and `top`'s **own** events: take the
   leading events of `top` up to its first `DelegM`, which in the simple shape are only
   `Write` and `WritePrivate`, and push their names in program order (deduplicated, as
   `LayoutRow::push` does, `emit.rs:93-110`); then push the remaining names of `pub` in
   `pub`'s order; truncate at `LAY_CAP`. The result is not stored.

Why the invariant holds: with no `Deleg` event nothing is hoisted, so `collect`'s second pass
(`emit.rs:297-315`) pushes the leading `Write` names first, in order; they are therefore the
first entries of `pub`, and step 4 reproduces them in the same order with privates between
them, then the rest of `pub` unchanged. Step 4 reads no memo entry, visits no delegate, calls
neither `note_participant` nor the cap counters, so nothing can differ by visitation order
except `pub` itself, which is today's value. The shared-constructor path keeps calling
`expand` (`emit.rs:1443`) and never sees a private.

What the simple shape costs, and why it is the right cut:

- An inlined initializer runs before the constructor body, so for a constructor whose body has
  no `.call`/`.apply` on `this` the shape holds.
- **Pref-on fallback 1: a recorded `Deleg` event disqualifies.** The scanner records `Deleg` for
  a `.call`/`.apply` whose first argument is `this`, before the target is resolved
  (`scan.rs:955-962`), and the shape test reads that event, not any resolution (`collect`, by
  contrast, reads the global `apply_targets` map, `emit.rs:284-288`). "Recorded" matters:
  `record_this_event` refuses the event once the script has `PRIMARY_EVENT_CAP` (64) primary
  events (`scan.rs:301-317`, `compiler/src/constants.rs:58`). A constructor with a private, 64
  public stores and then `helper.call(this)` therefore has a private, no `Deleg`, and **passes**
  the shape test. The rule is deliberately scoped to recorded events instead of adding a
  "saw a delegate call" flag beside the event list (round 12): the case is safe, because a row
  is a prediction that every add checks at run time, and it is consistent, because `collect`
  does not see that delegate either, so the public row and the private-bearing row are built
  from the same events. Its effect: the privates enter the row. Where the 64 stores are
  straight-line stores of distinct names that really create those properties, the helper's
  names come after them and are far past the 16-entry row, exactly as today; where they are
  not (stores under a branch that does not run, say), the helper's adds can land inside the
  row's span. The add check then has three outcomes besides acceptance
  (`NightRuntime.cpp:7808-7858`). A name of the receiver's own row is accepted only at the
  position the row gives it **and** only in a fixed slot (`clear = slot >= nfixed || slot !=
  pos`, `:7850`). (1) *Name or position conflict:* a row name at another slot, or a name that
  neither the own row nor an extending row predicts at exactly that slot, clears SLOTS.
  (2) *Dynamic slot:* a slot at or past the fixed slots clears SLOTS even when the name and
  position match the own row or an extension (`:7836`, `:7850`). (3) *Extension path,
  eligibility only:* for a name not in the own row, on an already **stamped** word, an add at
  or past the end of the own row that is unpredicted or dynamic keeps SLOTS and loses only
  advance eligibility (`:7837-7846`); while the constructing sentinel is up the same add
  clears SLOTS, and the helper's adds here run under the sentinel. Each is the ordinary
  outcome of a wrong prediction. So
  `class C { #p = 0; constructor() { helper.call(this); this.a = 1 } }` gets no private in its
  row even if `helper` resolves to nothing or adds nothing (`collect` itself skips an
  unresolved target, `emit.rs:286-288`). Its privates stay on the generic path, as today. This
  is a real limit on the goal, which is why the goal is scoped to the supported shape. For a
  resolved delegate there is also a reason beyond simplicity: `collect` hoists its row to the
  front wherever the call sits (`emit.rs:284-296`), while the fields are really initialized
  first, so that row's order is already a guess.
- **Pref-on fallback 2: a `DelegM` before a private define.** This is not necessarily a body
  call: a field's value expression is evaluated before its define, so `#q = this.f()` puts a
  `DelegM` ahead of the `WritePrivate` for `#q` (if the engine inlines such an initializer,
  which is unverified). The privates are left out; speed only.
- A two-phase constructor keeps working, **up to the row cap**: prefix and full rows get the
  same leading segment, so where no row reaches `LAY_CAP` the full row extends the prefix
  exactly when today's rows do (`class C { #p = 0; constructor() { this.a = 1; this.init() } }`:
  `[P, a]` and `[P, a, b]`). At the cap it can differ: one leading private, 15 distinct public
  writes (they may be constructor-body stores, so this does not need more than eight inlined
  fields) and a `DelegM` contributing a 16th name give, today, a 15-entry prefix and a 16-entry
  full row, two-phase. With the private inserted both rows are the same 16 entries, the
  delegate's name is cut, the constructor is no longer two-phase (`emit.rs:809-812`), it gets
  no `tp_delegs` entry (`:873-878`) and no delegate restamp is emitted. The lost suffix and
  restamp cost speed only; the object keeps the 16-entry stamp.
- A row with privates can hold **fewer public names** than `expand(top)`: the privates take
  places, and names cut at the cap by step 4 are not added to the `dropped` counter. Its
  public part is always a prefix of `expand(top)`.
- A constructor with **only** privates changes category: `class C { #p = 0; constructor() {} }`
  has an empty prefix today, which takes the "no rows, allocation size only" branch
  (`emit.rs:792-807`); with the pref on its prefix is now `[P]`, so a row of only opaque
  entries is minted, folded and stamped. That is intended (it is the privates-only family of
  section 8). With the pref off its events are empty and it stays on that branch.

**Why delegate privates stay out of rows (round 8, user decision on Fable P1).** Revision 8
let them in, and that slows classes that are fine today. With the pref off,
`class C { a = 0; b = 1; #p = 2; constructor(v) { this.a = v } }` has prefix `[a]` and full
row `[a, b]`; the private lands at slot 2, at the bound, where the add hook returns early
(`NightRuntime.cpp:7805-7808`), and the initializer's restamp advances the object to `[a, b]`.
With the private in the row the full row becomes `[a, b, P]`, the allocation word stays keyed
with the **prefix** row (`emit.rs:1222-1224`, `mod.rs:1326-1330`, `mir/stamp.rs:59-63`), the
private at slot 2 is inside the bound and not in the own row `[a]`, D6 clears SLOTS, D9
refuses the restamp, and `[a, b]` no longer exists as a row. No gate would have caught it.

With the rule above:

- **Pref off (the shipped setting): rows, restamps and allocation sizes are exactly today's.**
  An initializer's private events are never read by a splice and do not touch the caps, so the
  facts-diff gate is **strict** for pref-off programs, including programs with private fields
  (section 8 defines its manifest and tables). (The `ctor_nslots` change of revision 8 is
  withdrawn with it.) One thing the gate has to show rather than the design can promise: the
  two special ops also change how the scanner models the operand stack in an initializer
  function, and a site-level table could move for that reason; any such difference is a
  failure of the gate to be explained or removed, not waved through.
- **Pref on**: the inlined defines are the constructor's own events and enter its row when the
  constructor has the supported shape; otherwise the two fallbacks above apply.
- Every opaque entry of every row therefore comes from a constructor's own leading events and
  is in that constructor's **prefix** row. Full rows and fill rows extend that prefix by named
  entries only. That does **not** mean a restamp never introduces an opaque slot: a restamp
  target is admitted from **any** installed row that is a prefix of it, including rows shorter
  than the constructor's own prefix, and the restamp belongs to the delegate script, which
  other code can call (6.3a, round 10 H3).
- Codex round 8, item 1 (a resolved `Deleg` is expanded in both passes, so only a resolved
  `DelegM` attributed solely to one constructor gives a strict extension and a `tp_delegs`
  entry, `emit.rs:873-878`) is correct about the code and no longer decides anything for
  privates: they are dropped on both delegate channels. The Rust test below exercises both.

`private_inits: HashMap<Site, NameId>` travels `tables -> LikelyFacts -> ctx` like other
site-keyed facts.

- tests cover a derived class and a base class **with the pref off**, in both field orders
  (section 8);
- **facts-diff gate**: `tools/diff-facts.py` before/after on the benchmark corpora must show no
  change for any pref-off program, and every change in a pref-on program with private fields
  is listed in the PR.

## 5. MIR, slice 1 (question 3)

**Layout.** `mir::module::Layout` (`compiler/src/mir/module.rs:23-36`) gains `opaque: FieldSet`.
`fields[i] == None` alone keeps meaning "not described" (it is also the not-yet-set state in
`make_ctor_layout`, `ctors.rs:173-183`, and in the inliner's merge,
`compiler/src/wasm/mir/inline.rs:243-253`). An opaque position is `fields[i] == None` **and**
bit `i` of `opaque`. The rule "opaque and named at one position is a conflict; opaque and opaque
agree; named and named agree iff equal" lives in **one place**: two methods on `Layout`,
`define_field(slot, FieldDef) -> bool` and `define_opaque(slot) -> bool`. All three MIR writers
call them instead of matching on `fields[slot]` themselves: `make_ctor_layout`
(`ctors.rs:173-183`), the inliner's merge (`compiler/src/wasm/mir/inline.rs:234-256`) and the
typed-site writer (`compiler/src/wasm/mir/build/props.rs:790-812`, `None => Some(FieldDef)`
today). The inliner must merge `opaque` bits (through `define_opaque`) **before** its
`let Some(fd) = fd else { continue }` skip (`inline.rs:246-247`), which would otherwise drop
them. Text format: `priv` beside `hole`, in the printer and in the parser
(`compiler/src/mir/parse.rs:800-811`), with a round-trip test.

`make_ctor_layout` returns `Vec<(Option<AtomId>, MType)>`; a private id gives `(None, VAL_TOP)`
and never calls `intern_atom`. `ctor_get` (`ctors.rs:218`), `ctor_set` (`:264`) and
`ctor_prefill` (`:484-487`, so a named prefill stops at an opaque position) compare against
`Some(a)`. `guard.ctor` and `publish_layout` do not read field definitions
(`compiler/src/mir/ops/signature.rs:418-431`, `:1171-1199`).

**The op.** At an `InitHiddenElem` site the builder emits the same
`JsRt(RtOp::InitElem(INIT_ATTR_HIDDEN, r))` as today, then calls one new builder operation:

    ctor_note_private_add(site)

It runs **after** the op's terminator. `js_void -> term -> fence_params`
(`build/calls/emit.rs:296-304`, `build/core.rs:96-100`, `build/calls/emit.rs:20-55`) demotes every
live `Ty::Ctor` slot through `demote` (`build/exits.rs:9-21`), which may create a new boxed SSA
value, records `ctor_hint[boxed] = (K, n, t)`, renames all aliases and drops the pending exit.
So the operation never uses a value read before the op. It:

1. re-reads the receiver slot from the post-fence state (`self.top()`);
2. requires it to be `Ty::Val` with `ctor_hint == (K, n, t)`;
3. requires `private_inits[site]` (a `NameId`) to be at position `i` of `K`'s row **as
   `NameId`s**, i.e. in `StampCtorIn.fields` (`ctor_layout`'s result holds only atoms and `None`
   and cannot identify a private id), `opaque` bit `i` set, and `n.as_prefix() == Some(i)` (a
   generic define appends at the span; no out-of-order adds);
4. sets `ctor_hint[that value] = (K, n.with(i), t)`.

If any requirement fails it does nothing. This is the single owner of "a generic private define
advanced the predicted state". The hint is a prediction only: the next constructor store
re-establishes the state with `GuardUnbox` + `guard.ctor` (`ctors.rs:275-294`, lowering
`compiler/src/wasm/mir/lower/inst_construct.rs:199-226`), so the next use is always guarded; if
the run-time define did not land as predicted the guard fails and the constructor finishes in
baseline. A standalone constructor enters with a boxed hint (`build/guards.rs:169-185`), an
inlined one with `Ty::Ctor`; both reach step 1 as a hinted `Ty::Val`.

**Private-last and private-only rows.** No `publish_layout` is emitted (`ctors.rs:325-331`
publishes only from `init_field`). The constructor's return stamp does it: `ctor_stamp`
(`ctors.rs:9-25`) emits `ctor.stamp`, whose gates are the constructing word, the key and
`NightSlotsCovered` (`NightRuntime.cpp:5681-5701`).

## 6. Runtime, slice 1 (question 4)

No class-word bit changes. All in `runtime/NightRuntime.cpp` unless noted.

### 6.1 Wire (D4) and the prefix relation (D5)

The header stays `flags, rowCount` (`compiler/src/wasm/mod.rs:188-193`). Per entry,
`serialize_layout_table` writes an atom id, which must be `< 0x8000_0000`, or `0x8000_0000 | k`.
`k` is assigned densely per private `NameId` in first-use order within the blob, so the rule a
reader can check without a count word is: **reading entries in wire order, each opaque `k` is at
most the number of distinct `k` seen so far** (equal for a new one). A gap or a huge value is
malformed.

One compiler function, `row_is_prefix(a: &[NameId], b: &[NameId])`, **non-strict**
(`a.len() <= b.len() && b[..a.len()] == a`; a row is its own prefix; the empty row is a prefix of
every row). It replaces four inline comparisons. Three use it as is: the serialized bound
(`mod.rs:204-208`), the stamp bound (`ext_bound_of`, `mod.rs:1283-1293`) and the snapshot tool's
copy of the bound (`nightmonkey/src/main.rs:407-419`). The fourth, the prefix keys
(`mod.rs:1299-1309`), adds its own conditions at the call: a different row, non-empty, strictly
shorter.

One runtime function, `LayoutRowIsPrefix(a, b)` over wire values, with the same definition,
replaces the two `std::equal` sites (`NightRuntime.cpp:7821-7825` in the add hook,
`:7623-7627` in the slot-table builder) and is what step H's bound recomputation uses. Because
`NameId -> wire value` is injective the two functions are the same relation. Both atom lookups
in `NightAddPropCheck` (own row `:7808-7813`, extension `:7827`) go through `LayoutRowKey`.

### 6.2 Step H: check the layout table once, before any write

This closes a gap that exists today, independent of private fields: install accepts truncated
rows and claims, trusts `count` to index `layoutCellsPtr + 8*i`, and trusts the serialized bound
(`NightRuntime.cpp:1762-1797`); and `night_runtime_install_env` runs after the module is
mounted, when a failure can no longer be undone (`NightInproc.cpp:356-370`). The new encoding
makes it urgent (an opaque value used as an atom index is out of range), so H is **required
before slice 1**, as its own PR.

**Scope (round 7, decided by the user).** The table is written by the compiler (in-process) or
by the AOT tool (snapshot flow); whoever controls either controls the code that runs. H guards
against compiler and tool **bugs**. Over rounds 2 to 6 it grew towards a memory-isolation
design, which that threat model does not call for. It is cut back to two things, and no further
check is to be added to it:

1. the table is **internally consistent**;
2. the two writes H performs or controls do **not land on anything install still reads**.

**1. Internal consistency.** One function,
`NightParseLayoutTable(input, cellsPtr, cellsLen, atomCount) -> Maybe<NightLayoutTable>`,
pure. It accepts a table only if:

- the ranges H itself reads are readable **before a reader is built on them**. The layout
  input and the atom input (for the atom count below) are checked with widened arithmetic:
  in-process against the descriptor buffer (`off <= descLen && len <= descLen - off`, as the
  string table does at `NightInproc.cpp:335-338`); in the snapshot flow against the current
  linear-memory size, in `JS::NightActivate`, which today copies `layoutPtr`/`layoutLen` from
  the registration into the env unchecked (`NightRegistration.cpp:419-425`) while `ByteReader`
  derives its end pointer from those same two words (`NightRuntime.cpp:150-156`), so a
  declared end past memory would fault during the read instead of being rejected (round 8,
  Astra 1). The check also **rejects a range the reader cannot represent** (round 9, H2):
  `ByteReader` forms the exclusive end `p + len` and computes `remaining()` by pointer
  subtraction (`:153-156`), so a range that ends exactly at 4 GiB (`base = 0xFFFF_FFFC`,
  `len = 4` in a full wasm32 memory) passes a memory-size comparison and then wraps the end
  pointer to 0. The **difference** must be representable too (round 10, H2): `end - p` has the
  signed 32-bit type `ptrdiff_t` on wasm32 and is converted to `size_t` only afterwards
  (`:156`), so `base = 0x10000`, `len = 0x8000_0000` has a representable end and an
  unrepresentable difference, and `remaining()`, which the atom-length rule relies on, would
  be wrong. The rule is therefore, in 64 bits: `len <= PTRDIFF_MAX` (`0x7FFF_FFFF`),
  `base + len <= memorySize`, and `base + len < 2^32`. It applies wherever this reader is used
  on the two inputs H reads, in both flows. Rejecting the unrepresentable ranges is chosen
  over rewriting the reader as a remaining-count cursor: it is three comparisons, and no
  producer makes a 2 GiB table or places one in the last bytes of the address space. This is the precondition of the parse, not a new isolation
  claim;
- it is exactly the bytes its counts imply: no partial row or claim list, no trailing bytes;
- `rowCount < LayoutKey::LIMIT`, the 15-bit stamped-id space the compiler asserts
  (`mod.rs:1262-1265`); **not** the 12-bit early-key ceiling, rows past it are valid output
  (`mod.rs:1266-1275`);
- `nfields <= 16` per row;
- every entry is an atom id below the atom count, the number of atoms that decode completely,
  from one pure walk `NightCountAtoms` that `BuildAtoms` (`NightRuntime.cpp:1576-1598`) also
  uses. "Decodes completely" is defined without overflow, in division form: an atom of `clen`
  UTF-16 units decodes iff `clen <= remaining / 2` (correct once `remaining` is valid, which
  the range rule above ensures). Today's test, `remaining() < size_t(clen) * 2` (`:1591`),
  wraps on wasm32 for `clen >= 0x8000_0000` and then accepts an atom that is not there. The
  product does not wrap where `size_t` is 64 bits, so the mutant "multiply instead of divide"
  is killed only by a test that runs as wasm32; the case below runs in the in-process lane. PR 1a adds the second legal form: opaque, with the dense-first-use rule, claim word 0
  and no value twice in a row;
- `8 * rowCount == layoutCellsLen` and `layoutCellsPtr` is 8-aligned. Install writes a cell
  only for each declared row (`NightRuntime.cpp:1770-1787`) while compiled add arms read cells
  by baked layout id (`compiler/src/wasm/mir/lower/props.rs:597-604`), so a shorter table would
  leave cells the code reads uninitialized. `layoutCellsLen` (kind `Len`) is appended to
  `NIGHT_ENV_REGIONS` (`NightEnv.h:33-48`); both producers set it beside `layoutCellsPtr`
  (`inprocess.rs:535`, `nightmonkey/src/main.rs:751`) to `8 * layout_ctors.len()`
  (`mod.rs:1223`);
- each serialized bound equals `16 + 8 * (longest accepted row this row is a prefix of)`,
  recomputed with `LayoutRowIsPrefix` (6.1): sort the rows, one pass with a stack of open
  prefixes, `O(R log R)` comparisons of at most 16 entries. A test runs it at
  `R = LayoutKey::LIMIT - 1`.

It returns an **owned copy**: one contiguous heap block holding the accepted words. Install
takes it, `night_runtime_install_env(cx, env, NightLayoutTable&&)`, and reads the layout from
that block only; its loop (`NightRuntime.cpp:1762-1797`) keeps its shape and loses its
truncation cases.

**2. The overlap rule.** H controls two writes: the layout cells install fills
(`NightRuntime.cpp:1782-1787`) and, in-process, the string-literal copy to `strlitAddr`
(`NightInproc.cpp:331-340`, unchecked today). Neither range may overlap:

- the serialized inputs install still reads, which are the five `Table` regions of the
  environment (`NightEnv.h:33-48`: atoms, global bindings, layout, fuses, regex). Install
  reads the global-binding payload **after** it has written the cells
  (`BuildGlobalBindingKeys`, `NightRuntime.cpp:1810-1818`), and regex pattern characters are
  used from the segment for the life of the runtime (`:1693-1695`);
- in-process, the descriptor buffer as a whole, which holds those tables and the region words
  (`NightInproc.cpp:343-351`, and "the installed tables alias the descriptor buffer",
  `:361-363`);
- the owned copy's block.

About that block (round 7, Astra): it is **not** outside linear memory and cannot be. The
runtime is itself wasm; its C++ heap, the descriptor, the compiled code's regions and the
string-literal destination share one linear memory, so a bad `strlitAddr` could land on the
copy. That is why the block is one contiguous range and is in the list above; vectors of
vectors would have no single range to check.

The ranges are compared in 64 bits. In-process the region words are read into the
`NightEnvDesc` value before the copy (the loop at `NightInproc.cpp:343-351` is pure and moves
above it), so they are not read from the buffer again.

**Order.** In-process: complete header check (`NightInproc.cpp:313-326`); region words into
the env value; `NightParseLayoutTable`; the overlap rule for the cells and for the
string-literal destination; the copy; `InprocHostInstall`; install. Every failure before the
copy goes through `failBeforeInstall`: nothing is mounted, nothing was written. Snapshot flow:
`JS::NightActivate` (`runtime/NightRegistration.cpp:412-421`) checks the input ranges, parses
and applies the overlap rule to the cells before it calls install. **A rejection there is
fatal (user decision, round 8):** it prints `night: layout table rejected: <reason>` and
aborts the process, before `night_runtime_install_env` is entered. There is no build-time
check in the tool. This is a behaviour change, limited to images whose table H rejects:
today such an image activates anyway, or, for other activation failures, returns false, which
the shell ignores (`shell/nightshell.cpp:222`). Whether a transformed snapshot image runs
correctly after a failed activation was never verified (section 10), which is the reason not
to rely on that fallback. The in-process flow is unchanged in kind: a rejection is the clean
`failBeforeInstall` and the run stays interpreted, as for any failed in-process compile.

**What H does not claim.** Stated once, so that no later text implies more:

- that `layoutCellsPtr` or `strlitAddr` is the region the generated code uses (both producers
  take each from one variable, so there is no independent source to compare with; round 6,
  M4), or that either destination lies inside linear memory, or is non-null (the memory-size
  check above is for the two inputs H reads, not for where it writes);
- anything about the other tables' extents or contents, or about any other destination a
  descriptor names (property caches, call cells, the rest of `NIGHT_ENV_REGIONS`);
- that install's own later writes do not touch the owned copy or `RtLayouts`;
- memory isolation of any kind. H turns a class of compiler and tool bugs into a clean refusal
  before the mount; a wrong destination that satisfies the two rules is not detected.

A second layout table in one context cannot happen: install asserts it runs once
(`NightRuntime.cpp:1666-1673`).

*ABI.* The version owner is `NightAotAbiVersion` (`runtime/NightRegistration.h:33`, 12 today),
scraped by `compiler/build.rs:50,88` and `snapshot/build.rs:49`, checked at
`snapshot/src/registration.rs:76-87` and `NightInproc.cpp:316-323`. H appends a region: 13.
PR 1a changes what an entry may be: 14. Each is verified in both installs: the snapshot flow
(`build/bin/nightmonkey ... && wasmtime run`, AGENTS.md "Verification") and the in-process lane.

### 6.2a Opaque entries in the readers (slice 1)

After validation readers index without further checks. Two rules, both through one accessor
`LayoutRowKey(cx, entry)` (void key for an opaque entry):

- **Named prefill may not cross one.** `night_runtime_new_this_init` (`:7385-7396`) and
  `FillConstructCellFinal` (`:7327-7350`, `ids[row[i]]` at `:7343`) pass `row[i]` to helpers that
  abort on a bad atom (`AtomIdChecked`, `:1349-1357`; `night_runtime_init_field`, `:3624-3626`).
  A named prefill **stops before the first opaque entry**: they return "not prefilled" / leave
  the cell unarmed if any of the first `n` entries is opaque.
  The compiler never asks for it (`ctor_prefill`, section 5).
- **Named slot tables skip them.** `NightSlotTableFor` (`:7615-7632`) adds no (jsid, slot) pair
  for an opaque entry. `DefineKeepsTypes` (`:2474-2477`) and `NightStoreConforms` (`:2362-2365`)
  compare names and never match one.

### 6.3 Add check (D6)

In `NightAddPropCheck`, before the name search: if `id` is a private-name symbol, then
`pos = slot` when `slot < row.size()` and `row[slot]` is opaque, where `row` is the **receiver's
own** row (the early key while constructing, else the stamped id, `:7778-7799`); otherwise
`pos` stays "not found" and **the extension search is skipped**. The existing code after that is
unchanged, so:

- own opaque slot: `clear = slot >= nfixed`; SLOTS kept and, while constructing, bit `pos` set
  (`:7845-7850`);
- anything else is an unpredicted add: SLOTS cleared, or, for a stamped word with the add past
  its own row, kept but marked advance-ineligible (`:7833-7842`), so no restamp advances it.

Why not allow an extension match: receiver stamped for `[a]`, rows `[a, P]` and `[a, b]`. An
existential match on `[a, P]` would keep the receiver advance-eligible, and both restamp paths
check only the prefix key and that the slots are occupied (`:5706-5741`,
`compiler/src/wasm/mir/lower/stamps.rs:476-520`), not what slot 1 holds; a restamp to `[a, b]`
would publish a row whose slot 1 is the private. Cost of the rule: an object that reaches a
private field through a prefix stamp (a two-phase constructor whose delegate adds the private)
does not stay on the layout. A base-class constructor is keyed with its own row, so the case
this issue is about is unaffected. (The named path has the same existential shape for `[a, c]`
versus `[a, b]`; it was not analysed here and is not changed. It is YurtOS/nightmonkey#83; text in "Follow-ups
to file".)

**Acceptance condition for slice 1 (not an assumption):** the add hook runs for a private-name
key inside the define, before `JS_DefinePropertyById` returns. It is checked by the probe tests
of section 8 that read the class word immediately after the define. If it does not hold, slice 1
does not work and the design comes back. (That the define calls no user code is a separate
matter with a separate proof, section 6.4; the probe says nothing about it.)

### 6.3a Stamping an opaque-bearing row (D9)

D6 covers a private add. The other direction also needs a rule: receiver keyed for `[a]`, a
*public* add of `b` at slot 1 is kept through the extension `[a, b]`
(`NightRuntime.cpp:7815-7831`, and the compiled add arm's `(key, offset)` predictions,
`mod.rs:1352-1378`, `compiler/src/wasm/mir/lower/props.rs:597-638`); a restamp to `[a, P]` then
checks only the prefix key and occupancy and would publish SLOTS for a row whose opaque slot
holds `b`. A keyless constructing word is the same problem in another form: it can carry SLOTS
(`compiler/src/wasm/mir/stamp.rs:22-30,49-74` seeds it for unresolved sites and for ids past the
early-key ceiling) and both the first stamp and the restamps admit key 0
(`NightRuntime.cpp:5692-5695`, `:5731-5734`, `lower/stamps.rs:481-489`).

Rule, the simplest that is sound (prohibit, do not certify): **a stamp of a row `L` that has an
opaque entry is allowed only when the word is the constructing sentinel and its early key is
`L`'s own.** The same predicate for the first stamp and for a restamp, inline or in a helper.

D9 covers **only rows with an opaque entry**. The same gates have the same hole for purely
named rows (with `[a]`, `[a, b, c]` and `[a, x, c]` installed, an `[a]`-stamped object that
took `b` and `c` can be restamped to `[a, x, c]`); that exists today, is independent of private
fields, is not changed here, and is tracked in YurtOS/nightmonkey#83.

Why one predicate is enough (round 6, L3; this drops the `StampOp` input added in round 5).
Under key `L` every add that kept SLOTS was checked against `L`'s row at its slot: a named add
by name (hook, or compiled prediction for `L`), a private add by D6. A public add at an opaque
slot matches neither `L`'s row nor, since every row extending `L` repeats `L`'s entries, any
extension at that slot, so SLOTS is cleared. That argument does not mention which operation
writes the stamp, so a restamp of an own-key constructing word (which the helper already admits
for named rows, `NightRuntime.cpp:5731-5734`) is exactly as sound as the first stamp. What the
predicate refuses is the same for both operations: key 0, a prefix key, and a word that is
already stamped.

Owners: compiler `stamp::own_key_only(si) -> bool` in `compiler/src/wasm/mir/stamp.rs` (the row
has a private id); runtime `NightRowStampAllowed(cx, layoutId, word)`, with install recording
`hasOpaque` per row. They are twins like the prefix functions and a unit test feeds both the
same words.

**Every writer of the class word, with its disposition:**

| Writer | Disposition |
|---|---|
| `night_runtime_ctor_stamp` (`NightRuntime.cpp:5681-5701`, key test `:5692-5695`) | `NightRowStampAllowed`: no key-0 case for an opaque-bearing row |
| `night_runtime_ctor_restamp` (`:5706-5741`) | `NightRowStampAllowed`: for an opaque-bearing target only `constructing && key == layoutId + 1`; no key 0, no prefix key, no advance of a stamped word |
| baseline first stamp and restamp (`compiler/src/wasm/baseline/codegen.rs:229-245`) | call the two helpers above; nothing of their own |
| inline first stamp, `ctor.stamp` / `ctor.publish` (`lower/stamps.rs:10-90`) | `own_key_only`: the exact arm only (no keyless alternative, `:31-37`); not emitted when the key is unrepresentable (D10) |
| inline restamp (`lower/stamps.rs:457-520`) | `own_key_only`: the key test starts from false (no `key == 0` term) and compares the target's own key only (no prefix keys); the slow path is the helper |
| `publish_layout` (`lower/inst_construct.rs:228-249`) | unchanged; its `constructing(K, all)` input comes from `guard.ctor` or the inlining `new`, which D10 makes trustworthy |
| `init_field` set bit (`lower/props.rs:714-723`) | unchanged: a named add under a proven constructing type |
| `NightAddPropCheck` set bit (`NightRuntime.cpp:7845-7850`) | D6 |
| `StampFresh` (`lower/inst_control.rs:34-38`) for object-literal rows | literal rows are built from `InitProp` order only and cannot hold a private id; asserted where `lit_stamps` is turned into ids |
| `StampFresh` / `new_this` allocation words (`mir/stamp.rs:22-74`) | a fresh empty object: nothing to prove. Keyed only through D10 |
| snapshot tool (`nightmonkey/src/main.rs:569-577`) | excluded (6.6) |

**Which JavaScript reaches a restamp whose target has an opaque entry.** Section 4's rule
keeps delegate privates out of rows, so every opaque entry of a restamp target lies in the
constructor's prefix row. Restamp facts come from `emit.rs:1235-1239`, `:1263-1272`, the
argument-fill rule after it and the shared-constructor path (`:1466-1482`, whose rows come from
`expand` and so never hold a private); arguments are built by `mir/stamp.rs:163-185`.

- *A restamp that introduces an opaque slot is reachable from JavaScript (round 10, H3;
  revision 9 and 10 said it was not).* The compiler gives a restamp **every** installed row
  that is a strict prefix of its target as an admissible key (`mod.rs:1299-1309`), not only
  the constructor's own prefix, and the restamp is attached to the **delegate script**, which
  any code can call on any receiver. Take
  `class C { a = 0; #p = 1; constructor() { this.init() } init() { this.c = 2 } }`: prefix
  `[a, P]`, full row `[a, P, c]`, delegate restamp to `[a, P, c]` on `init`. If `[a]` is
  installed too, it is a prefix key of that target. Take the receiver's class from the test
  in section 8, itself two-phase:
  `class A { constructor(f) { this.a = 0; if (f) this.fill() } fill() { this.b = 1; this.c = 2 } }`.
  It installs `[a]` and `[a, b, c]` and allocates at least three fixed slots. An instance from
  `new A(false)`, stamped `[a]`, can take `b` and then, inside
  `C.prototype.init.call(o)`, `c`, both kept through the extension `[a, b, c]`, and stay
  advance-eligible with `b` in slot 1. At `init`'s return the restamp finds a stamped word
  whose id is the prefix `[a]`, eligible, three slots occupied. Without D9 it publishes
  `[a, P, c]` with SLOTS over a slot that holds `b`. With D9 the word is not constructing
  with the target's own key and the stamp is refused. **This is the case D9 protects, and it
  has a JavaScript fixture** (section 8).
- *A two-phase constructor whose prefix has the private* (pref on):
  `class C { #p = 0; constructor() { this.a = 1; this.init() } init() { this.b = 2 } }` has
  prefix `[P, a]`, full row `[P, a, b]`, and `init` gets a delegate restamp
  (`emit.rs:809-812`, `:1263-1272`). The allocation word of a constructor with a stamp entry
  is keyed with its **prefix** row (`emit.rs:1222-1224`, `mir/stamp.rs:59-63`), so at `init`'s
  return the word is constructing with the key of `[P, a]`, not the target's own: **D9
  refuses, and the object ends stamped `[P, a]`** by the constructor's return stamp. A word
  constructing with a full row's own key exists only where a construct site is keyed
  separately (`construct_site_keys`, set only by the shared-constructor path, `emit.rs:1486`);
  that path was not traced further and class constructors are not expected on it.
- *A local or argument fill of such a class*:
  `function mk(i) { var o = new C(i); o.b = i; return o }`: target `[P, a, b]`, receiver
  stamped `[P, a]`; refused.

In the second and third shapes the opaque slot lies in a prefix the receiver already proves, so
refusing is stricter than soundness needs. **That is a speed cost on a common pattern** (a
constructor that calls an init method): the object keeps the prefix stamp and its later fields
are not typed by layout. A possible follow-up, **not** part of this design: admit a stamped or
prefix-keyed word whose own row already covers every opaque position of the target. It needs
the predicate to compare rows and its own soundness argument and tests.

**D10: representable early keys (step K, its own PR).** The early key is 12 bits
(`EARLY_KEY_MAX = 0x0FFF`, `compiler/src/wasm/mir/abi.rs:93-94`) but layout ids go to `0x7FFE`.
The allocation word checks the range (`mir/stamp.rs:26-30`); other sites shift unchecked: the
inline stamp (`lower/stamps.rs:29`, `(layout + 1) << 18`), `guard.ctor`
(`lower/inst_construct.rs:206-216`), the inline restamp (`lower/stamps.rs:484-488`), and the
standalone constructor's hint is given without a range test (`build/guards.rs:177-184`). With
`k = id + 1` shifted left by 18 in 32 bits, what goes wrong depends on the lowering, because
the two kinds of site compare against different masks:

| `k` | `guard.ctor` (`inst_construct.rs:205-217`: the constant is `SENTINEL \| k << 18 \| ...`, compared with the word masked to sentinel, key field and bits) | inline stamp and restamp (`lower/stamps.rs:24-37`, `:476-489`: `k << 18` compared with the word masked to the **key field only**) |
|---|---|---|
| `0x0FFF` | last valid key | last valid key |
| `0x1000` (first out of range) to `0x1FFF` | bit 30 is outside the mask: never passes (speed only) | bit 30 is outside the key field: never matches (speed only) |
| `0x2000` | bit 31 is the sentinel bit: the constant equals the **keyless** one, so the guard passes on a keyless word. False proof | bit 31 is outside the key field: never matches |
| `0x2001` | sentinel with **key 1**: passes on another layout's word. False proof | never matches |
| `0x4000` | shifts to 0: same as `0x2000`. False proof | 0: matches **key 0**, a keyless word, also on the exact arm that is meant to exclude it. False proof |
| `0x4001` | shifts to key 1. False proof | key 1: matches another layout's word. False proof |

A typed `init_field` replay or `publish_layout` could then rest on a false ownership proof. The
C++ helpers compare unshifted ids and are not affected. This exists today for named rows; D9
cannot be sound without closing it, so it is fixed for all rows: one function
`early_key(layout_id) -> Option<u32>` beside `early_stamp_word`, used by all five sites; in the
inline restamp it applies to the target **and to each prefix key in the loop**
(`lower/stamps.rs:481-488`), an unrepresentable prefix key being dropped from the comparison
rather than shifted. `None` means: no hint, no `guard.ctor`, no constructing type, no keyed
stamp arm (a named row keeps its keyless arm; an opaque-bearing row is then never stamped,
which is a speed loss for very large programs only).

Cost of D9: two-phase construction and post-construction fills never advance an object to or
past a row with privates unless the word carries that row's own key (the shapes above).
Certifying instead of prohibiting would need a per-object record of what each slot holds.

### 6.4 TYPES: the vouched define

`night_runtime_init_elem` (`:4715-4760`) runs its define under `AutoVouchedStore` (`:2388-2404`)
only when all of these hold: the key is a private-name symbol; the receiver is a `PlainObject`
(no proxy, resolve or addProperty hook); it is extensible; and `lookupPure` finds no such
property. That is an add of a new data property to a plain object, the case the runtime already
treats as running no JS when it vouches a plain add (`PlainStore`, `:2412-2441`, used at
`:3476-3484`). Anything else (redefinition, non-extensible, non-plain) is not vouched and drops
TYPES as today. The vouch is process-wide while it is up, so "runs no JS" is the property that
matters.

What the vouch does and does not prove: it keeps TYPES through the engine's store choke. It says
nothing about *where* the property landed. A private add can land at slot `s` where the
receiver's own row has a public typed field (a foreign private stamped onto an object under
construction before its first field). Trust in slot `s` is then protected **only** by the add
hook: `NightAddPropCheck` sees a private key at a non-opaque entry and clears SLOTS
(`SlotsAddMismatch4`). The order is fixed: the hook runs inside the add, before the helper
returns (the acceptance condition of 6.3); TYPES is whatever it was. An object with TYPES and
without SLOTS is safe because a by-slot typed read needs a layout claim with SLOTS
(`compiler/src/mir/ops/signature.rs:266-269`, `o.layout.filter(|c| c.slots)`), and a by-name
typed read finds the slot by IC (`compiler/src/mir/module.rs:27-29`), i.e. the named property,
whose value the private add did not touch. The MIR side of both statements is cited; that no
*runtime or baseline* reader trusts a slot on TYPES alone was not audited (section 10). Precedent with the same shape of argument:
`DefineKeepsTypes` (`:2444-2482`), which vouches a define whose key is not a row name.

**Re-entry.** Neither the class-word probe nor a nesting check can show that the vouched define
calls no user code. The proof is the engine path taken: under the four preconditions the define
must go through the engine's add of a new data property to a plain native object, which has no
callback. Which entry point of the pinned engine that is (the headers ship in the engine
release; the source is not in this repository) is confirmed as the first task of the vouch
work; if no callback-free entry point is available to the runtime, the define is not vouched and
the design comes back, because TYPES would be lost at every private define. A nesting assertion
in `AutoVouchedStore` is added only as a test-build diagnostic for nested vouches; it is not the
proof.

### 6.5 Baseline

Baseline's `InitHiddenElem` calls the same helper
(`compiler/src/wasm/baseline/codegen/op_objects.rs:47-57`), so it gets the same vouch and add
check. Whether an instance ends up stamped depends on its allocation word: only a word with the
row's own early key can be stamped for an opaque-bearing row (D9). A keyless word may start with
SLOTS (`mir/stamp.rs:68-73`); the hook clears it on the first add it sees
(`NightRuntime.cpp:7783-7790`), and a stamp carries SLOTS only if the word still has it
(`NightClosedIfExact`, `:5669-5677`: `w0 & keepBits`). D9 does not rely on that clear.

### 6.6 Snapshot tool

The shipping snapshot flow stamps heap objects by comparing each row's names **as text** with
the object's string-keyed properties (`nightmonkey/src/main.rs:402-436`, `:487-525`, word at
`:569-577`). A private id's dump text would be compared too, so an object with a public property
spelled `#<scope>.<slot>` could receive an opaque-bearing SLOTS stamp. Slice 1 excludes every
row that has a private id from both routes (`row_of` and the by-prototype route). This is D9
applied to the tool, and it is the one place where the dump text could otherwise have resolved a
row entry.

## 7. Correctness and security (question 5)

- **Key operand** (guest value): slice 1 passes it to the engine's own define; the vouch tests
  "symbol and private name" on the actual value. The scanner's prediction is never trusted.
- **Name text**: cannot collide (D2, D3).
- **Layout blob**: checked for internal consistency once, before any write; install reads the
  owned copy; the cells and the string-literal copy may not land on what install still reads
  (step H, 6.2, which also lists what it does not claim).
- **Test-only shell functions** exist only in the test lane's shell, under a build option (section 8).
- **`slot` from the engine hook**: compared with `row.size()` before indexing.
- **No divergence.** Slice 1 runs the same two engine helpers as today, in the same order, at the
  same pcs. It changes word bits and a prediction.
- **Owners.** Prefix relation: `row_is_prefix` and its wire twin `LayoutRowIsPrefix` (D5). Who may
  stamp an opaque-bearing row: D9 (6.3a). Opaque-vs-named conflict:
  `Layout::define_field`/`define_opaque`. Table validity: `NightParseLayoutTable`. Early key of
  a layout id: `early_key` (D10). Row-entry
  to key: `LayoutRowKey`. Predicted state
  after a generic private define: `ctor_note_private_add`. Presence check and its error: the
  engine op. Private id allocation: `Names::intern_private`.

## 8. Test plan (question 6)

Red first: the test commit precedes the fix and is shown failing for the stated reason. Every
jit-test runs in both lanes; scoped jstests (`non262/PrivateName`,
`test262/language/statements/class/elements`) in both lanes, counts reported.

**The runner's limits** (`scripts/run-night-tests.sh:46-50,66-93`): `mir-has`/`mir-lacks` grep the
whole dump and are skipped in the interpreter lane. So:

- one class and one constructor per MIR-asserting file, with no other function that could
  produce the asserted text;
- assert text that only the fix produces. `init_field` is **already** in today's dump for the
  benchmark class, so it proves nothing. The red/green assertion is the guard state of the late
  constructor store, printed as `guard.ctor L<k>, <n>` (`compiler/src/mir/print.rs:597-603`):
  today `n` is the count of public fields before it, after the fix it includes the privates;
- **run-time evidence, part 1: the word.** A test-only shell function next to `nightTierEnabled`
  (`shell/nightshell.cpp:108-118`) returns an object's raw class word. Tests assert the expected
  bits (stamped id nonzero, SLOTS, and TYPES where claimed), compare words between objects (same
  row, or **not** a forbidden restamp target), and read the word **immediately after** a define
  (from inside the constructor) for the add-hook cases. Beside it, a second test-only function
  calls the stamp and restamp helpers on an object with given arguments (layout ids come from
  the probe), for steps a fixture cannot reach or cannot isolate from JavaScript.
- **Both functions exist only in the test lane's shell (round 7; user decision).** The second
  lets a script give any object any layout id with SLOTS, and `DefineGlobals` is unconditional
  (`shell/nightshell.cpp:116-120`, `:169`) in the shell that wizens snapshot programs
  (`:175-187`; `nightmonkey/src/main.rs:191-196`). CMake already builds two shells from that
  source: `js`, the snapshot flow's shell, and `js-inproc`, the test lane's
  (`CMakeLists.txt:349-379`). So: a CMake option `NIGHT_TEST_HOOKS`, **off by default**, adds
  the compile definition to the `js-inproc` target only; the two definitions and their
  registration are under `#ifdef`. `js` never has them, whatever the option. Work items, all in
  PR T:
  - the option and the target-scoped definition;
  - `scripts/tests/test_no_test_hooks.py`: on `js` and on a snapshot image made from it,
    `typeof` of both names is `"undefined"` and neither name occurs in the binaries; the same
    on `js-inproc` built with the option off. Shown red by temporarily defining the flag for
    `js`;
  - a default build has no hooks, so a probe test would die with a `ReferenceError`:
    `scripts/run-night-tests.sh` checks once, before the first test, that the shell has both
    functions and otherwise stops with one message naming the option;
  - the AGENTS.md build section names the option for the night-test lane;
  - hosted CI builds once and runs the night tests from that build, so its configure line gets
    `-DNIGHT_TEST_HOOKS=ON`: `.github/workflows/engine-release.yml:120-125`, and the pinned
    copy of that step that `scripts/check-engine-release.sh:48-55` compares it with
    (`scripts/ci-suite.sh:33-35` runs `run-night-tests.sh` on that build directory and needs
    no change beyond the runner's presence check).
  Where each half of the absence check runs: on `js` and on a snapshot image made from it, in
  **hosted CI**, from that same build (the option never reaches `js`, so no second
  configuration is needed and the check is meaningful exactly there). On `js-inproc` with the
  option off it needs a second configure and build; that runs **locally** in PR T's
  verification and is recorded in the PR, not in CI. If an in-process shell is ever shipped,
  it is built with the option off.
- **it must not skip silently.** `nightTierEnabled()` is false when compilation falls back, so
  "assert only when enabled" can pass having checked nothing. The runner sets a lane marker on
  **both** of its invocations of a file (the normal run and the `--dump-mir` run,
  `scripts/run-night-tests.sh:64-79`), and the shell passes it through to the script. The marker
  has exactly two legal values; a probe-asserting test throws if it is missing or unknown (a
  missing marker never means "interpreter"), and throws if the lane is compiled and the tier is
  not active.
- **run-time evidence, part 2: no exit.** A final stamp does not prove the constructor stayed in
  MIR: baseline runs the return stamp too (`compiler/src/wasm/baseline/codegen.rs:229-237`).
  The claim to prove is **zero MIR exits while the fixture constructs, and the late store ran
  in MIR every time**. Both are measured with instruments that exist; no new counter is added
  (round 6, M3):
  - `--mir-exit-census`: one static line per exit site,
    `night: mir exit <id> sid#<s> pc <p> <what>`
    (`compiler/src/wasm/mir/lower/exits.rs:103-115`), and at run time a count per id under
    `MIR_EXIT_CENSUS_KIND` (90, `compiler/src/options.rs:140`). It covers the direct failure
    edge of `init_field` (`lower/props.rs:726-736`), which never passes through the guard
    lowering, so guard misses (`lower/guards.rs:24-43`) are the wrong thing to sum;
  - `--block-census`: one static line per MIR block,
    `night: mir block <id> sid#<s> <block> <op mnemonics...>`
    (`lower/flow.rs:66-85`, `options.rs:109-111`), and a count per id under
    `MIR_BLOCK_CENSUS_KIND` (98). An inlined constructor's blocks appear under the inlining
    function;
  - the runtime prints both as `night: census kind <k> id <id> n <n>`
    (`NightRuntime.cpp:5005-5015`).

  A checker script (tooling) joins them by id and **fails closed**. Its rules:
  1. *Complete join.* Every runtime record of kind 90 or 98 with `n > 0` resolves to exactly
     one static line of that kind; a nonzero id with no static line, or with two, is a
     failure, as is a run with no census output or no static lines. Ids come from counters
     that are per compiler process (`lower/exits.rs:108-109`, `lower/flow.rs:69-70`). The
     night-test lane runs `js-inproc`, which compiles and executes in **one** invocation
     (`scripts/inproc-shell.sh.in:19-21,52-72`, `scripts/run-night-tests.sh:64-79`), so the
     static lines and the counts are in the combined output of a single census-enabled
     invocation (`NIGHT_OPTIONS="--mir-exit-census --block-census"`), as the existing
     block-census test uses it (`scripts/test-guest-tier-options.py:45-55`). The checker takes
     exactly that one output. The runner's separate `--dump-mir` invocation is a fresh compile
     with its own ids and is never a source of static lines. The shipping snapshot flow, where
     compiling and running are separate processes, is not used for this gate.
  2. *No exit.* No kind-90 record with `n > 0` in the run. A fixture file holds one class and
     its driver loop and nothing else, so this is the whole-run count; if a fixture has an
     unavoidable exit elsewhere it is allowed only by an explicit `(script, pc)` entry with a
     reason in the test, listed in the PR.
  3. *The intended path ran.* The counts of the blocks whose static line contains a named op
     sum to the number of constructions the fixture performs. The op is named per fixture
     family: `publish_layout` when the row's last field is public (it is emitted only from
     `init_field`, `ctors.rs:325-331`); `ctor.stamp` (`compiler/src/mir/print.rs:534`) when the
     last field is private or the row has only privates, where the return stamp publishes.
     A block count says the block was **entered**, not that its store completed, so rule 3
     means something only together with rule 2.

  For private-last and private-only rows the census is not enough: the define is a plain
  runtime call, so a define that landed in the wrong place produces no exit and rule 2 cannot
  see it. There the evidence is the probe: SLOTS and the field's set bit right after the
  define, and the stamped id with SLOTS after the constructor returns.

  What is red before the fix depends on the fixture family, because the old builder behaves
  differently in each:

  | Family | Red before the fix | Green after |
  |---|---|---|
  | late public store after the privates (the benchmark class) | rule 2: the late `guard.ctor` exits on every construction; rule 3 with `publish_layout`: count 0 | rules 1 to 3 |
  | private last, after public fields | **not** the census, and **not** SLOTS: there is no later store for a guard to exit at; the old builder can already emit `ctor.stamp` at the return (`ctors.rs:9-25`); and in a one-class fixture the old row is the public prefix only, so the trailing private lands at `slot == extLen`, where `NightAddPropCheck` returns before it clears anything (`NightRuntime.cpp:7805-7808`): the object keeps SLOTS and gets the old public-row stamp. The two assertions that discriminate: (1) right after the define, the word is **still constructing** (sentinel set; checked first, because the old public-only row can publish at its last public field, after which the low bits are a stamped id and not a field set) and the private position's **set bit** is in it; (2) after the return, the stamped id is the **private-bearing row's**: the test takes the expected id from the facts dump and first checks that the row with that id really contains the opaque entry (old: the public row's id) | (1) and (2), with SLOTS; plus census rules 1 and 2, and rule 3 with `ctor.stamp`: the stamp block ran once per construction |
  | privates only | (1) and (2) as above: today there is no row, so no set bit and no stamped id | as above |

  The checker itself is shown failing, each time for its own reason:
  - **a direct exit that is reached**: `class R { #x = 0; constructor(a) { this.w = a } }` with
    a setter for `w` on `R.prototype`. The private define advances the hint, `guard.ctor` passes
    on every construction, and `init_field(w)` takes its direct failure edge. The checker is
    run with the named op `init_field`: rule 3 **passes** (the block holding the late store ran
    `N` times) and the only failure is rule 2, reported with the id, script and pc of that
    exit, which the test compares with the `init_field` site. (The existing case `Q` in
    `tests/jit-test/night/mir-ctor-init-prop.js:27-37` exits at its first field, before any
    late store, so it cannot serve.) If the dump shows no `init_field` for `w` in `R`, the
    analysis declined the site and the fixture is redesigned, not weakened;
  - **an unmapped id**: the output of a green run with the static line of one active exit or
    block id deleted fails rule 1;
  - an empty output, and one with a wrong block count, fail rules 1 and 3.
  The last three are unit tests of the checker on recorded outputs.

**Rust unit tests.**
- `Names`: `intern_private` stable per binding, distinct across bindings, distinct from
  `intern` of its own dump text and of `"#x"`; `AtomTable::intern` of a private id panics; a
  serialized module with private rows has no atom for them.
- Scanner: events in source order for private/public interleaved both ways; `this` survives
  `InitHiddenElem`; `private_inits` holds the site.
- Facts: every claim of an opaque entry is none.
- Wire (this is where D4 is tested): `[P]`, `[P, a]`, `[Q, b, c]` (P, Q different bindings; the
  unrelated row is **longer**, otherwise collapsing P and Q would leave every bound unchanged
  and the mutant could not fail). P and Q get different values; over the serialized values
  `[P]` is a prefix of `[P, a]` and not of `[Q, b, c]`; the compiler's bound for `[P]` is the
  two-field one, and the parser's recomputation accepts the table. The mutation "one shared
  value for all private ids" leaves the compiler's bound at two fields while the wire
  recomputation gives three: the parser rejects the table and the prefix assertion is red.
- Row builder (rounds 7 to 9): hand-built events for
  `class C { a = 0; b = 1; #p = 2; constructor(v) { this.a = v } }`, the initializer holding
  `Write(a), Write(b), WritePrivate(P)`. (i) The initializer is a resolved **`DelegM`**
  attributed solely to this constructor: prefix `[a]`, full row `[a, b]`, two-phase, delegate
  restamp to `[a, b]` on the initializer, and **`P` is in no row**. (ii) The same callee as a
  resolved **`Deleg`**: both passes give `[a, b]`, no two-phase pair, `P` in no row. Both
  equal the results computed with the private event removed from the input, which is the
  pref-off invariant. (iii) Pref-on shape: the constructor's own events
  `WritePrivate(P), Write(a)` give the row `[P, a]`.
- Constructor row (rounds 9 and 10, H1). Every case uses **one expander** and asserts the
  **memo values** (`expand`) and the **constructor rows** (`expand_ctor_row`) separately,
  against rows written out in the test, in **both** visitation orders:
  - *one script in both roles, acyclic*: `X = [WritePrivate(P), Write(a)]`, constructed;
    `Y = [Write(c), DelegM(X)]`, constructed (a `DelegM`, because a `.call`/`.apply` delegate
    is hoisted before the root's writes). In both orders: `expand(X) = [a]`,
    `expand(Y) = [c, a]`, constructor rows `X = [P, a]`, `Y = [c, a]`;
  - *cycle* (the reviewers' example): `X = [WritePrivate(P), Write(a), DelegM(Y)]`,
    `Y = [Write(c), DelegM(X)]`. `X` expanded first: `expand(Y) = [c]`, `expand(X) = [a, c]`,
    constructor row `X = [P, a, c]`. `Y` first: `expand(X) = [a]`, `expand(Y) = [c, a]`,
    constructor row `X = [P, a]`. The public rows depend on the order, as they do today; in
    each order the constructor row with `P` removed equals `expand(X)`, which is the
    invariant, and the memo values equal today's code on the same events without the private;
  - *depth cap*: a delegate chain longer than `MAX_DELEG_DEPTH` from a top with a private,
    whose capped target is later expanded on its own: the top's constructor row has only the
    names its `expand` had;
  - *not the simple shape*: a top with `WritePrivate(P), Write(a)` and a `Deleg` event, and a
    top with `Write(a), DelegM(m), WritePrivate(P)`: in both, in both channels,
    `expand_ctor_row == expand` (no private);
  - *delegate call after the private, simple shape*:
    `[WritePrivate(P), Write(a), DelegM(m)]` with `m = [Write(b)]`: prefix channel `[P, a]`,
    full channel `[P, a, b]`, and the pair is two-phase;
  - *counters*: `participants` and `caps` after `expand_ctor_row(top)` equal those after
    `expand(top)` alone;
  - *row cap*, with synthetic events: 15 public writes and 2 privates in the leading segment
    give 16 entries; the result with privates removed is a **strict prefix** of `expand(top)`
    (fewer public names than the public row), and the `dropped` counter equals `expand`'s;
  - *row cap, paired*: one leading private, 15 distinct public writes and a `DelegM` whose
    callee writes a 16th name. Asserted for **both** channels: `expand` gives prefix 15 and
    full 16 (two-phase today); `expand_ctor_row` gives the same 16 entries in both, so the
    pair is not two-phase and no delegate restamp is recorded. The test pins this as the
    documented cost;
  - *the event budget boundary* (scanner level, round 12): a constructor with one private, 63
    stores of **distinct** public names (a repeated name is deduplicated before the budget is
    checked, `scan.rs:303-310`, and would not count) and then `helper.call(this)` records the
    `Deleg` and gets no private in its row; with 64 distinct public stores the `Deleg` is
    refused (`scan.rs:311-316`), the shape test
    passes and the private is in the row. Both outcomes are pinned;
  - *unresolved delegate*: a top with `WritePrivate(P), Write(a)` and a `Deleg` event whose
    site has **no** entry in `apply_targets`: `expand_ctor_row == expand` (no private);
  - *privates only*: a top with only `WritePrivate(P)`: `expand` is empty, `expand_ctor_row`
    is `[P]`; the row is minted, its fold and its masks are built without a name lookup
    failing, and every claim of its entry is none. (The fold and mask code paths were not read
    for a row of only private-namespace ids, section 10; this test is where that is found
    out.)
  The mutants "handle `WritePrivate` inside `collect`" and "second walk through the memo" each
  fail a named case (both-roles order 1 or 2; the cycle with `Y` first).
- Event caps (M6): (a) **64 distinct public writes with privates interleaved** between them,
  then a 65th public write: the 64th is recorded and the 65th refused, exactly as without the
  privates (a filter that wrongly counted privates as primaries refuses an earlier one); at
  most `LAY_CAP` privates are recorded; (b) a script whose non-private events stop one short
  of `TOTAL_EVENT_CAP`, with privates interleaved, still records the next `DelegM`, and one at
  the cap still refuses it, both exactly as without the privates; (c) the same private id
  written twice is recorded once.
- `row_is_prefix`: non-strict, including equal rows and the empty row; the four compiler
  consumers and the runtime's recomputation agree on a table that contains an empty row, equal
  rows and a three-deep prefix chain.
- D9: `own_key_only` and `NightRowStampAllowed` on the same words (own key, key 0, a prefix
  key, a stamped prefix word); the inline stamp for an opaque-bearing row has no keyless arm;
  the inline restamp for an opaque-bearing target compares one key and has no `key == 0` term.
- D10 (step K), against the real lowering and builder entry points (`early_key`, `guard.ctor`,
  the inline stamp, the inline restamp, the standalone hint), with `k = id + 1` at `0x0FFF`,
  `0x1000`, `0x2000`, `0x2001`, `0x4000`, `0x4001`. The false-proof set is wider than these
  samples (any `k >= 0x4000` whose low 14 bits are at most `0x0FFF` wraps to a valid key, for
  example `0x6000` to keyless and `0x6001` to key 1, and `0x7FFF` to key `0xFFF` plus bits 30
  and 31), so there is also one property-style test over every `k` in `0x1000..=0x7FFF`. Its
  statement is about what the **input id** contributes, because other constants are
  legitimately present: a named row keeps its keyless arm, the allocation word for an
  out-of-range id is the keyless word (`mir/stamp.rs:22-30`), and an inline restamp may compare
  a prefix key that is itself representable (`lower/stamps.rs:481-488`). For every such `k`:
  `early_key` is `None`; the id yields **no keyed arm, no `guard.ctor`, no hint and no
  constructing type**; what remains is checked positively and separately, namely the keyless
  arm where the row is named and exactly the arms of the representable prefixes supplied by
  the test. The unchecked-shift mutant fails it at every `k` (it emits a keyed arm or a guard
  for the input id), and at the aliasing values its constant coincides with a live key's.
  Each sampled test asserts on what is emitted and
  names the failure of the mutant "shift without the range check" **for that lowering**, from
  the table in 6.3a:
  - `guard.ctor` and the standalone hint: for `0x2000` and `0x4000` the mutant's constant equals
    the keyless one, for `0x2001` and `0x4001` the one for live key 1; the fix emits no
    `guard.ctor` and no hint for any `k > 0x0FFF`;
  - inline stamp and restamp: the mutant aliases only at `0x4000` (key 0, on the exact arm) and
    `0x4001` (key 1); at `0x1000`, `0x2000`, `0x2001` it emits a comparison that can never
    match, so those cases assert the fix's behaviour (no keyed arm emitted) and are not claimed
    as mutant-killing;
  - **prefix-only mutant**: an inline restamp with a representable target (`k = 5`) and one
    prefix with `k = 0x4001`; the emitted comparison set must not contain the constant for
    key 1. A mutant that checks the target but shifts prefixes unchecked emits it.
  (A JavaScript program with 16,384 layouts is not a practical jit-test.)
- Snapshot tool: a heap object with a public property spelled like a private id's dump text gets
  no stamp from either matching route.
- Layout: opaque bit set, no `FieldDef`; "opaque vs named" conflicts through each of the three
  writers; `priv` round-trips through printer and parser; a public atom spelled like the dump
  text does not resolve to the opaque position.
- MIR dump of a restamp (PR T): the printer and parser round-trip test uses a function with a
  **populated** restamp entry, not the default `Restamp(0)` with an empty table (today the
  parser reads only the index, `compiler/src/mir/parse.rs:1319`, and the table lives in the
  module, `mir/module.rs:151`). The entry has a nonzero target, field count and kept bits and
  two prefixes, one of them layout id 0. The table stores the target **unbiased** and each
  prefix as **id + 1** with 0 for "none" (`wasm/mir/stamp.rs:163-185`); the dump prints layout
  ids for both, and the test requires the reparsed seven-word entry to equal the original, so
  a parser that stores a printed prefix unbiased, or biases the target, or drops prefix id 0
  as "none", fails.
- Parser (step H; hand-built tables): each rejection in 6.2: input past its extent, partial
  row, trailing bytes, `nfields = 17`, atom id out of range (including an id valid by the
  header count but past the last atom that decodes), `rowCount = LayoutKey::LIMIT`, a
  **valid but short** table (`8 * rowCount != layoutCellsLen`), misaligned cells, wrong bound;
  acceptance of a good table, including one with more rows than the early-key ceiling; the work
  bound at `LIMIT - 1` rows. PR 1a adds: gap in `k`, huge `k`, the same opaque value twice in a
  row, nonzero claim on an opaque entry.
- Input ranges (step H), for **both** inputs (layout and atoms): a table whose header is in
  memory and whose declared end is past the current memory size is rejected by `NightActivate`
  before any reader is built; a range that ends **exactly at** the memory size is accepted;
  and, as a unit test of the range predicate with an injected memory size of 4 GiB, a range
  ending exactly at `2^32` (`base = 0xFFFF_FFFC`, `len = 4`) is rejected while one ending at
  `2^32 - 4` is accepted, and a range with a representable end and an unrepresentable
  difference (`base = 0x10000`, `len = 0x8000_0000`) is rejected while `len = 0x7FFF_FFFF`
  from the same base is accepted. An atom whose length word is `0x8000_0001` is not counted and an id
  that refers to it is rejected (run as wasm32, see 6.2).
- Overlap rule (step H): tables that are **valid** by every check above and are rejected only
  for where a write would land. As descriptors: cells overlapping the global-binding payload
  (the input install reads after writing the cells), and cells overlapping the layout input;
  each must fail before any cell is written. The owned copy's address exists only after the
  parse, so "overlaps the owned copy" cannot be built as a descriptor: it is a unit test of
  the range predicate with injected ranges (cells against a block, string-literal destination
  against a block), together with the boundary cases (adjacent ranges do not overlap, empty
  ranges, wrap).
- In-process: a malformed table fails with nothing mounted and no descriptor-directed write
  made, and the build output is freed locally. (On Yurt `InprocHostRelease` only forgets the
  token, `runtime/NightInprocHostYurt.cpp:123-129`, so the test does not assert kernel reclaim.)
- In-process, string-literal destination: descriptors, each with a **valid** layout table,
  whose string-literal destination overlaps (a) the table's row-count word, (b) the
  descriptor's `layoutCellsPtr` word. (The owned-copy case is the predicate unit test above.)
  Both must fail before the copy and before the mount; the test checks that the overlapped bytes are unchanged and that nothing
  was mounted.
- Snapshot lane, end to end: the existing round trip (`scripts/snapshot-roundtrip.sh`,
  `tests/fixtures/snapshot-roundtrip/`) gains a class with private fields instantiated **at
  init** (before the snapshot) and again **at run**, with output compared with the
  interpreter's. The script today checks only the exit status and stdout
  (`scripts/snapshot-roundtrip.sh:79-90`), which an inactive tier would also satisfy. The two restores differ by design: the raw
  snapshot runs interpreted and the transformed module activates (`shell/nightshell.cpp:220-222`,
  `NightRegistration.cpp:412-434`). So the fixture prints `nightTierEnabled()`
  (`shell/nightshell.cpp:104-114`, present in every shell) on one marked line, and the script's
  `restore` takes the expected value: **`false` for the raw snapshot, `true` for the AOT
  module**. It checks that line and compares the rest of the output with the expected file
  independently, so program output is still required to be identical in both. What this lane can cover is limited, and stated:
  the snapshot flow cannot set the pref (`wizen::wizen` takes only the shell and the program,
  `nightmonkey/src/main.rs:191-196`; `--setpref` exists only in the night-test runner,
  `scripts/run-night-tests.sh:46-58`) and the shipping shell has no probe. So in this lane the
  case covers **H and pref-off behaviour**: the real tool's table is accepted and the program
  behaves as in the interpreter. The opaque wire form and the tool's exclusion of
  private-bearing rows (6.6) are tested at unit level: in PR 1a with synthetic rows, and in
  PR 1b on the tool's stamping routine given the rows a pref-on private-field program
  produces, where
  the assertion is on the **word the tool would write** for the init-time object (no stamp for
  a row with a private id), not on output parity. No tool option for prefs is added; if the
  pref becomes the default (open question 2) the round-trip case covers the pref-on path
  without change.

**jit-tests** (`tests/jit-test/night/`, `setpref=...=true` unless stated):
- The benchmark class; privates only (`class C { #p = 0; constructor() {} }`: with the pref on
  the facts show a minted row `[P]` and the instance is stamped with it; with the pref off the
  facts show no row for it, as today); private then public; public then private; private last.
- **Pref-on fallbacks (section 4):** `class C { #p = 0; constructor() { helper.call(this); this.a = 1 } }`
  with `helper` resolved, and the same with a callee the analysis cannot resolve. Each variant
  is exercised with **both** a standalone-compiled constructor and one inlined at its `new`
  site, as the positive fixtures are: the two enter with the constructor hint set up
  differently (a boxed hint from `build/guards.rs:169-185`, or `Ty::Ctor` from the inlining
  `new`, section 5), and the fallback has to hold from both.
  For the unresolved variant, "no target" is established in two steps from the facts dump
  (`compiler/src/likelier/dump.rs:51-62`), because absence from `apply_targets` alone also
  holds when the scanner never recognized the site: first the intended bytecode site must
  **appear in `apply_sites`** as a recognized `.call`; then it must have no entry in
  `apply_targets`, none in `apply_target_sets`, and none in `apply_targets_in` for any entry
  context. The claim is "no global target and no contextual target in the dump"; if a
  contextual resolution turns up, the claim is narrowed to "no global target". The two readers
  differ and neither reads a contextual target: the **shape test** reads the recorded `Deleg`
  event and no resolution at all (`scan.rs:955-962`), so it disqualifies this constructor
  either way; **`collect`** reads the global `apply_targets` map and skips a site with no
  entry there (`emit.rs:284-288`).
  Both variants: the facts show no private in the class's row and results equal the
  interpreter's. The probe is read **inside the constructor, immediately after the private
  define**, not on the finished instance: once the constructor's stamp is written the low bits
  of the word are a layout id, not a field set (`NightRuntime.cpp:5668-5675`, `:5715-5718`).
  The test asserts the constructing sentinel first and then that the private position's set
  bit is absent. They pin the limit of the goal, so that a later change to the shape rule is a
  visible decision.
- **Prohibitions, each with the state it is tested in.** Words are read through the probe; the
  layout id and the validity bits are decoded and asserted separately. "Helper-level" means the
  step under test is made through the test-only stamp function, because JavaScript cannot
  reach or cannot isolate that state.

  | Fixture | Reached from JavaScript? | State before | Step and assertion | With the one check removed |
  |---|---|---|---|---|
  | D6: private add past the own row of a stamped word | yes: `o = new A(1)` stamped `[a]`, then `new S(o)` with `class S extends B { #s = 0 }`, `B` returning its argument. **Three rows must be installed**, asserted in the facts dump first: `[a]`, `[a, b]` (the final restamp target) and `[a, P]` (a third class, `class T { a = 0; #t = 1 }`, pref on). The append must stay in fixed slots, because the add check clears on a dynamic slot even when an extension matches (`clear = !ext \|\| slot >= nfixed`, and the advance-ineligible branch after it, `NightRuntime.cpp:7815-7847`); the test shows that with a positive control that goes through `NightAddPropCheck` itself, not a compiled add arm: a sibling `A` object gets `b` by `Object.defineProperty` with a plain writable, enumerable, configurable data descriptor. Two reviewers traced that path in the engine (self-hosted `defineProperty`, `DefineDataProperty`, `InitElem`, `addProperty`, the property-added hook, `NightAddPropCheck`); the engine source is not in this repository, so the test **fails closed** instead of relying on the trace: before the add it asserts the control's stamp `[a]`, SLOTS and advance eligibility; after it, **both** SLOTS and advance eligibility (a dynamic-slot append can keep SLOTS and lose eligibility, so SLOTS alone proves nothing); and a second sibling gets an unpredicted name `z` by the same call and must become advance-ineligible, which is the hook's observable effect on a stamped word and shows the call reached it. The same entry point is what 6.4's first task confirms for the vouched define | stamped `[a]`, SLOTS, advance-eligible | right after `new S(o)`: SLOTS kept, **advance-ineligible** (`:7839-7845`). Then a restamp to `[a, b]` (helper-level): id stays `[a]` | The control is **not** "re-enable the extension search": that search compares each candidate entry's key with the actual symbol, and an opaque entry resolves to a void key, so it would still not match. The control substitutes, for the own-row requirement, "some row extending the receiver's has an opaque entry at this slot". Then the add stays eligible and the restamp gives id `[a, b]` with SLOTS while slot 1 holds the private. **This check protects.** |
  | D9, introducing an opaque slot through a shorter installed prefix: target `[a, P, c]`, receiver stamped `[a]` with public `b` at slot 1 | **yes** (6.3a), pref on, with these preconditions, each checked by the test before it relies on it. **Classes:** `C` (`a = 0; #p = 1`, constructor calls `init`, `init` writes `c`); and the receiver's class `A`, a two-phase class of its own, `class A { constructor(f) { this.a = 0; if (f) this.fill() } fill() { this.b = 1; this.c = 2 } }`, which installs both `[a]` and `[a, b, c]` and, being two-phase, asks the allocator for its **full** row (`emit.rs:1225-1228`), so `new A(false)` is stamped `[a]` with **at least three fixed slots** (three is the requested minimum; the allocator may keep a larger engine estimate, `NightOps.cpp:613-621,689-709`, `NightRuntime.cpp:7203`). That matters as slot 1 does in the D6 row: an add in a dynamic slot loses SLOTS or eligibility even through a matching extension (`NightRuntime.cpp:7815-7847`), and then the restamp is refused with or without D9. `A`'s own delegate restamp, on `fill`, is not what moves `o`: `fill` is never called in this fixture. **`C` must be constructed in the analyzed module:** rows are built only for scripts in `sv.constructed`, which a resolved `new` fills (`compiler/src/likelier/calls.rs:555-560`, `emit.rs:788-812`), and `init`'s restamp comes from `C`'s two-phase pair (`emit.rs:1259-1271`); calling `C.prototype.init` alone would not create them. So the module has a statically resolved `var keep = new C()` whose result is retained. **Facts:** rows `[a]`, `[a, b, c]`, `[a, P]`, `[a, P, c]`; delegate restamp to `[a, P, c]` on `init`; `ctor_nslots` of `A` is 3. **Emission:** a facts entry does not prove a restamp is emitted (argument construction declines a target with more than four prefix keys, `mir/stamp.rs:166-185`), so a Rust lowering test on this module checks the emitted restamp arguments for `init`: target `[a, P, c]`, and `[a]`'s id + 1 among the prefix arguments. **Sequence:** `keep = new C()` first, in its own step; then `o = new A(false)`; `b` added with `Object.defineProperty` (a store `o.b = ...` on a class-resolved local could mint a local-fill restamp, `emit.rs:1019`, and move `o` off `[a]` before the call); `callInit(o)`, where `function callInit(o) { C.prototype.init.call(o) }` is a top-level function that does only this | before the call: stamped `[a]`, SLOTS, advance-eligible. After `b`: **both** SLOTS and eligibility (so `b` is in a fixed slot, slot 1). Read inside `init` right after `c`: both again (so `c` is in a fixed slot, slot 2) | after the call: id is still `[a]`. **The restamp must have run for this receiver**, and showing it takes care, because a census id names a lowered block of the *enclosing compiled function*, not the source method: `init` inlined into `C`'s constructor and `init` reached by the foreign call can be different blocks with different ids (an inlined return emits its own restamp, `build/ctors.rs:60-69`; ids are per lowered block, `lower/flow.rs:67-85`), and the runtime prints no line for a count of zero (`NightRuntime.cpp:5016-5022`). So: (i) two invocations of the same module that run the **same setup** (`keep = new C()`, `o = new A(false)`, the `defineProperty`) and branch **immediately before** the foreign call, one making it and one not; (ii) each run is joined against **its own** static census lines; (iii) the block that carries the checked restamp is identified **positively** in each run. Today that is not possible: the dump prints `restamp <index>`, an index into the module's restamp table whose arguments the function dump does not show (`compiler/src/mir/print.rs:674`, `build/ctors.rs:109-115`), and the static census line has only the enclosing script, the block and the mnemonics. So PR T makes the MIR dump print, next to each `restamp` instruction, its table entry: the **target layout id, field count, kept bits and prefix ids** (a small diagnostic change; the parser reads the entry back, see the round-trip test in this section's unit-test list). **One compilation per run:** each run is one invocation with the census options, `--dump-mir` and `--dump-facts <path>` together (`compiler/src/options.rs:277-282`, `wasm/mod.rs:1099-1101`), so the census ids, the dump and the facts come from the same compilation. The facts path is **fresh for each run**: a new empty directory per run, the file must not exist before the invocation, and after it the fixture requires both the file and the compiler's line `likelier: facts dump written to <path>` in this invocation's output, because a failed write only logs an error and the compile goes on (`likelier/dump.rs:267-270`), and a reused path would hand over the previous run's layout ids. **Selection, with `init` standalone at the foreign call:** an enclosing function and a target do not identify a block on their own: `init`'s restamp is also emitted in every inlined copy (`build/ctors.rs:60-69`, `build/calls/inline.rs:335-354`), constructor splicing can put `C`'s setup in the function that also makes the foreign call, and the plain dump carries no inline provenance (the per-instruction frame note exists only in the `--viz` text, `wasm/mir/mod.rs:137-139,286-301`). So the foreign call is made from a separate top-level function that does nothing else, `function callInit(o) { C.prototype.init.call(o) }`, all setup stays in the root script, and the fixture selects the block in **`init`'s own compiled function**, `func @s<init>`, with `init`'s script id taken from the delegate-restamp fact of this compilation. Statically it requires: (a) `func @s<init>` is in the dump and holds **exactly one** `restamp` instruction, whose printed target is the id of `[a, P, c]` from this run's facts (`init` makes no call, so its function holds no inlined copy of anything); (b) a `restamp` with that target appears in no function other than `@s<init>`, `C`'s constructor and the root script (the only places a spliced `new C()` can put one), so `callInit`'s function, if compiled, holds none and no copy of `init` is inlined into it; (c) the static census of this run has exactly one line for that block under `sid#<init>` with the `restamp` mnemonic. **A missing or ambiguous match in (a) to (c) is a failure, never a count of zero.** The Rust lowering test of the **Emission** precondition asserts on the same instruction: its printed target and prefix ids are the arguments the lowering emits; (iv) only after the selection and the static join succeed, the dynamic rule applies: that block's count in the calling run is exactly one more than in the other run, where a missing runtime line counts as zero. The two runs differ only in the foreign call, so the extra execution of `init`'s standalone restamp block is the call's, for the receiver `o`. If some function did inline `callInit` together with `init` (the root script, say), the difference is zero and the fixture **fails**; it does not pass. **If the inliner cannot be kept out:** inline eligibility is a property of the callee script alone, and a script with a non-loop try note is not eligible at any call site (`wasm/mir/mod.rs:31-46`), so the forcing mechanism is a `try`/`catch` inside `init`; that changes `init`, so the facts (delegate restamp on `init`), (a) to (c) and the Emission test are re-checked on the changed module. If they do not hold there either, the fixture is not weakened: the helper-level twin (last column) carries the check | id `[a, P, c]` with SLOTS while slot 1 holds `b`: the D9-removed run **must** change `o`'s id; if it does not, a precondition failed and the fixture is not evidence. **This check protects**, on a JavaScript path. If the lowering test or the census step fails because `init` now sees two receiver classes and is compiled differently, the fallback is the **helper-level twin** of this state (kept in any case as a direct test of the two helpers), not a weakened JavaScript fixture. |
  | D9, two-phase with the private in the prefix: `[P, a]` to `[P, a, b]` | yes: the `init()` class of 6.3a, pref on; facts checked first (two-phase, delegate restamp on `init`) | the word is read **from inside the constructor**, before the return stamp overwrites the key: constructing, key of the **prefix** row `[P, a]` (the expected and only asserted branch, 6.3a) | after construction: id is `[P, a]`, with SLOTS | id `[P, a, b]`. Harmless here; shows the cost named in 6.3a. |
  | D9, local fill: `[P, a]` to `[P, a, b]` | yes: `mk` of 6.3a. The test first confirms from the facts dump that the restamp site exists; if the analysis does not mint it, the row is helper-level | stamped `[P, a]`, SLOTS | after the fill: id is still `[P, a]` | id `[P, a, b]`. Harmless in this instance (the opaque slot is in the proven prefix): it shows the check is live on a JavaScript path and what it costs, not that it protects here. |
  | D9, keyless word | yes: `new (pick(i))()` over two classes, one with row `[a, P]`; the probe confirms key 0 first | constructing, key 0; SLOTS **clear** after the first add (`:7777-7790`) | at return: id is not `[a, P]` | id `[a, P]` **with SLOTS clear**, because the stamp keeps only the bits the word has (`:5669-5677`). Harmless: it shows the check is live, not that it protects. It protects only if some add path keeps SLOTS on a keyless word without the hook (section 10). |
  | D10 | **no** (needs 16,384 layouts): Rust lowering tests above | | | the emitted-constant assertions above |
  | D4 | not a word-level property (D4): Rust wire tests above | | | prefix and bound assertions |

  For each row with a JavaScript or helper-level step, the PR records the run with that one
  check removed producing the last column.
- Keyless allocation recipe: construct through a site the analysis cannot resolve to one callee,
  which gets the keyless word (`mir/stamp.rs:68-73`).
- Invisibility: `Object.keys`, `JSON.stringify`, `Object.getOwnPropertySymbols`,
  `Reflect.ownKeys`, `for-in` show nothing; public order unchanged. (Private names are not
  reflectable, so descriptor flags are not guest-observable; `InitAttrFlags(1)` is 0,
  `NightRuntime.cpp:4581-4588`. These check invisibility, nothing more.)
- Class evaluated twice: instances of each; cross `#x in` false; cross getter throws.
- `Reflect.construct(A1, [], N)` and `Reflect.construct(A2, [], N)` with the **same** `N` on one
  warmed site: each result has its own class's `#x` and not the other's.
- **Double initialization.** Guard (cannot go red from this change, the define is in a derived
  class): `class B { constructor(o) { return o } } class D extends B { #x = 1 }`,
  `new D(o); new D(o)` throws. With side effects:
  `class D2 extends B { #x = 1; y = count++ }` asserts `TypeError` and that `count` did not
  advance on the failing construction.
- A base that initializes its own private and returns another object: only the discarded
  receiver has the base brand, only the returned object gets the derived one.
- **Private add at a public typed slot (finding 6):** a constructor that passes `this` to a
  stamper (`class S extends B { #s = 0 }`, `new S(this)`) before its first typed public store;
  the word read **immediately after** the stamper returns has SLOTS clear (a correct result
  after a later fallback would not prove that); then typed reads of the public fields are
  correct, hot.
- Own opaque slot: the word read right after the private define, inside the constructor, has
  SLOTS and the field's set bit (the acceptance condition of 6.3).
- "Private key already present on the same object, in baseline": not constructible for an
  inlined base-class define (a base constructor's `this` is fresh and only that constructor adds
  its names). Covered for derived classes by the double-init cases; stated here so the gap is
  visible.
- Caps: 17 fields with the 17th private, and with a private among the first 16 and a public
  17th: results equal the interpreter's. This is a test of **fallback behaviour**, not of the
  row cap: per the reviewers' reading of the engine (`SharedStencil.h:806-807`,
  `Parser.cpp:8790-8805`; not in this repository) the engine stops inlining above eight simple
  fields and uses `.initializers`, so no JavaScript class reaches an own-private row at
  `LAY_CAP`. The row cap with privates is tested with synthetic events (Rust, above).
- Derived class with own privates over a base with privates, both declaration orders; the same
  with the pref **off** (initializer functions), base and derived. These assert equality with
  the interpreter. With the pref off no fact may change (section 4); the strict facts-diff gate
  is the evidence, and `class C { a = 0; b = 1; #p = 2; constructor(v) { this.a = v } }` is one
  of the programs, with a probe assertion that its instances are still stamped `[a, b]`.
- Public `this["#x"] = 1` beside `#x`: independent properties.
- Frozen / non-extensible receiver, `Proxy`-returning base: equal to the interpreter.
- A private later written with another type in a method, then typed public reads.

**Facts-diff gate, made able to fail.** `tools/diff-facts.py` prints counts and returns 0
whatever it finds (its `main` ends in `return 0`), also for empty inputs. PR T adds a
`--fail-on-diff` mode: exit nonzero if either input has no tables or no rows, or if any table has
a nonzero only-old, only-new or conflict count. In that mode `--table` and `--script` are
rejected, so a filter cannot empty the comparison. Two negative fixtures prove it: an empty
input, and a pair differing in one row.

The pref-off gate (PR 1b), driven by a manifest; the script produces the before and after dumps
itself in that run and fails if any listed program lacks either:

- *Programs.* The benchmark corpora, **and the programs the rule protects**, which have
  private fields: the regression class
  `class C { a = 0; b = 1; #p = 2; constructor(v) { this.a = v } }`, the repeated-public-name
  class `class C { a = 0; #p = 1; constructor(v) { this.a = v } }`, a body-less class with
  only privates, a derived class with privates over a base with privates, and a class whose
  constructor calls an init method. All with the pref off.
- *Tables.* For **each program**, its complete before and after dumps are compared as a pair:
  every table in either must compare equal (but for `private_inits`, below). The dump has one
  line per fact and no header for an empty table (`compiler/src/likelier/dump.rs:95-114`,
  `:141-148`, `:180-195`, `:245-247`; `tools/diff-facts.py:15-32`), so a single program cannot
  be required to contain every table: `construct_site_keys`, `deleg_restamps`, `local_restamp`
  and `lit_stamps` appear only when populated, `class_layout_typed_masks` only when a typed
  mask differs. Coverage is therefore required over the **union** of the manifest's before
  dumps: each of `ctor_layouts`, `ctor_layout_masks`, `ctor_stamps`, `ctor_nslots`,
  `ctor_publish`, `deleg_restamps`, `deleg_inits`, `local_restamp`, `construct_site_keys`,
  `this_layouts`, `class_layout_masks`, `class_layout_typed_masks`, `class_layout_types` and
  `lit_stamps` must have a row in at least one, and the manifest names, per table, the program
  that is there to contribute it (for the conditional ones: a shared-constructor program for
  `construct_site_keys`, the regression class for `deleg_restamps`, a fill function for
  `local_restamp`, an object literal for `lit_stamps`, a field written with two types for
  `class_layout_typed_masks`). A table with no row in the union fails the gate.
- *`private_inits`.* The scanner fills it for initializer scripts too, and it travels into
  `LikelyFacts`. It is a new table and it is not consumed with the pref off (no row has the
  private, so `ctor_note_private_add` never matches). It is dumped under its own name and is
  the **one** table allowed to exist only in the after dump, by name; the mode fails on any
  other only-new table.
- *It can pass, then fail.* First a clean pair: the manifest run twice on one unmodified build
  passes (a gate that fails on identical input proves nothing about the mutants). Then three
  doctored after-dumps of the regression class, each differing in one
  thing (its row, its `deleg_restamps` entry, its `ctor_nslots`), each fail the gate; and the
  gate is run once against a build with the revision-8 behaviour (privates spliced from a
  delegate) and fails on that class's rows and restamp.

The pref-on listing: the same mode over pref-on runs is expected to differ for programs with
private fields; every difference is listed in the PR.

**Other gates.** Benchmark: `tools/` script, one host and engine revision, AOT,
2M constructions, best of 5, `Pub` vs `Priv` (2 fields + 2 stores), with and without a `sum()`
reading the privates; the census checker above on the same programs. Timing is reported apart
from correctness evidence.

## 9. Slices, sizes, proportion (question 7)

**Step 0, before any code: measure.** On today's build, pref on, 2M constructions each, no
constructor stores (so no row and no exit): `class E {}`, `class Q { x = 0; y = -1 }` and
`class P2 { #x = 0; #y = -1 }`. `P2 - Q` is the cost of two generic check+define pairs over two
inline public adds, which is the gap slice 1 leaves: `Priv_after_slice1 ~= Pub + (P2 - Q)`.
`Q - E` shows what the adds themselves cost, as a sanity check on the control. Before
extrapolating, check what was actually measured: `Q`'s public `InitProp`s already record writes
and give it a constructor row, so its MIR should show `init_field` and its exit census zero
exits; `P2` should show the two generic pairs and also zero exits. If either is not so, the
difference is not the quantity wanted and the controls are redesigned.

**Honest expectation.** A public construction costs about 200 ns in total; four engine calls are
unlikely to fit in 25% of that. Slice 1 is expected to **miss** a 1.25x gate, so slices 2 and 3
should be read as planned work, not as contingencies. Step 0 turns that into a number; the user
then decides between accepting slice 1's speed and funding slices 2 and 3.

| PR | Content | Tasks | Production lines (estimate) |
|---|---|---|---|
| H | `NightParseLayoutTable` with `LayoutRowIsPrefix` and the sorted bound recomputation, returning one owned block that install reads; overflow-safe `NightCountAtoms` shared with `BuildAtoms`; `layoutCellsLen` in both producers, ABI 13; the overlap rule for the cells and the string-literal copy, with the in-process order; snapshot flow (input ranges and parse in `NightActivate`, fatal on rejection, round-trip case) | 5 | 135-185 |
| K | D10: `early_key`; its five sites | 2 | 40-60 |
| T | Test infrastructure: shell probe and test-only stamp function; the `NIGHT_TEST_HOOKS` option scoped to `js-inproc`, the absence test, the runner's presence check and the AGENTS.md line; lane marker in the runner and shell; the MIR dump printing each `restamp`'s table entry, read back by the parser; census checker with its unit tests; `diff-facts.py --fail-on-diff` with its fixtures | 6 | 60-85 (shell, build, the dump and its parser; the scripts are tooling) |
| 1a | Representation, with no producer yet: `row_is_prefix` and its four callers; `Names::intern_private` and the `AtomTable` assertion; `Layout.opaque`, its two methods, three writers, `priv` text; wire encoding, the parser's opaque rules, `LayoutRowKey`, the reader rules of 6.2a, ABI 14; claim suppression; snapshot-tool exclusion | 6 | 170-210 |
| 1b | Rules and producer together: scanner ops, `private_inits`, the `WritePrivate` event with its cap and dedup rules, and `expand_ctor_row`; `ctor_note_private_add`; D6 own-row add check; D9 in the runtime (both helpers); D9 in the compiler (inline stamp and restamp); vouched define (its first step: confirm the engine entry point, 6.4) | 6 | 185-245 |
| 2 | inline private define (outline below) | not planned | 500-650 |
| 3 | presence check without the generic call (outline below) | not planned | 200-260 |

**How many tasks, plainly (round 6, M6).** Revision 6 called slice 1 one PR of at most 7 tasks.
It was about 17. The work up for approval is **25 tasks in 5 stacked PRs**, each at most 7
independently verifiable tasks and each far under 1,000 production lines. **Stack order: H, K,
T, 1a, 1b.** K comes before 1b because D9 is not sound without D10. H and
K fix defects that exist today without private fields and do not depend on each other; T is
test infrastructure; 1a changes no behaviour (nothing yet produces a private id; its tests are
Rust unit tests on hand-built ids, and the facts-diff gate must show no change at all); 1b is
where rows first hold an opaque entry, so the add rule, the stamp rule and the producer land
together: D6 and D9 cannot be shown red or green before a producer exists, and a producer
without them would be unsound.

**Growth against the first estimate (round 6, M5).** Revision 1 estimated the part up for
approval, then called slice 1, at 260-320 production lines. It is now H + K + T + 1a + 1b =
**590-785**, about **2.3x to 2.5x** (revision 15: 580-775; revision 14: 570-760; revision 9: 565-750; revision 8: 545-725; revision 7: 560-740; revision 6: 645-815, about
2.5x). That is past org.md's 2x signal; it was put to the user, who decided to continue at
about 2.2x (rounds 7 to 9); revisions 15 and 16 each added about 10 lines to PR T for the
restamp dump and its parser, reported in their rounds. Where the growth came from: validation of the layout table (H, none in revision 1),
the early-key range (K, an existing defect found in review), the own-row and own-key rules (D6,
D9, found in review), per-binding wire values with a shared prefix owner, and the test
infrastructure counted as production code. What revision 7 removed: the destination-identity
machinery in H (M4), the guard execution counter (M3), the operation input on the stamp rule
(L3).

Total if slices 2 and 3 are also built: **1,290-1,695** (revision 15: 1,280-1,685; revision 14: 1,270-1,670; revision 9: 1,265-1,660; revision 8: 1,245-1,635; revision 7: 1,260-1,650; revision 6: 1,345-1,725; revision 1:
760-970). Tooling (`diff-facts.py --fail-on-diff`, the census checker, the benchmark script) is
not counted.

**Smallest fix.** H, K and slice 1 are the smallest change that removes the measured cause (the
per-construction baseline exit) within the contract. A cheaper variant (text names, one shared
sentinel, extension matches, no validation) fails it: forgeable collision (section 3),
common-prefix restamps (review findings), an out-of-range index from an unvalidated table.

### Slice 2 outline: `init_private(i)` (not designed to approval depth)

`[obj: constructing(K, n), key, v] -> ok: constructing(K, n + i) | fail`, a new opcode (not an
`InitField` mode: that op's signature, effects, region, lowering and inliner remap are keyed by
its atom). Plumbing: ops, printer, parser, verifier, effects, inliner, rooting, liveness,
lowering, helper table. Constraints its design must meet:

- The inline replay must check **(old shape, slot, key)**; old shape alone is unsound
  (`Reflect.construct(A1, [], N)` / `(A2, [], N)` share a shape).
- Cache only the exact fixed-slot append at slot `i`. `NightPopulateAddTransition`
  (`runtime/NightInlineCaches.cpp:71-147`) also admits fill and skip transitions, refuses
  non-enumerable properties (`:126-129`) and walks and records the prototype chain (`:131-143`).
  A `hidden` flag on it is not enough; a define needs its own prototype-independent populate.
- Where the key lives in the site row is undecided. Revision 1's "proto pointer 0, key in the
  next word" is withdrawn until the row layout and the GC sweep (`NightRuntime.cpp:3645-3665`)
  are read against it; the entry must not be published across a GC that could move the shape or
  the symbol. "Symbols are always tenured in 161" is unverified.
- Slow path: exception propagation, the relocated receiver in the out-slot, and the rule that
  `fail` resumes baseline at the `InitHiddenElem` pc with `[obj, key, val]` (a completed define
  re-run there is an unobservable redefinition, as `init_field` documents,
  `NightRuntime.cpp:3558-3568`).
- The alias `Region` it writes (definition not read).
- Perf note: two evaluations of one class alternating on one hot site thrash a one-entry row.

### Slice 3 outline: `guard.private_absent` (not designed to approval depth)

- Match only the `CheckPrivateField` with `ThrowHas` that is paired with a private-init site.
- Validate the actual object and key; produce the bytecode's result (`false`).
- `night_runtime_check_private_field` consults the embedding's `canAddPrivateElement` hook
  **before** presence (`NightRuntime.cpp:6644-6651`); the guard must leave any installed hook to
  the original op (exit), not reorder it.
- On "present" or anything unusual: exit at the `CheckPrivateField` pc; baseline throws.
- Standalone constructors arrive with a boxed hint, not `Ty::Ctor`
  (`build/guards.rs:169-185`); the guard has to work from that state.
- The call path for a helper that cannot GC is not confirmed in the lowering.

## 10. Risks and what was not verified

- **Engine behaviour** (source not in the repo): inlining base-class only; mixed simple and
  non-simple initializers; that `JS_DefinePropertyById` with a private-name key reaches the
  property-add hook (the issue's analysis implies it).
- **Initializer-function events and rows** (section 4): delegate privates are dropped by rule,
  so the design no longer rests on how the engine calls an initializer. What is still read
  and not run: that the five consumers listed in section 4 are all the consumers of
  `this_events` (the exhaustive `match` will say), the shared-constructor path beyond the
  expansion it makes, and whether the two special scanner ops move any site-level table with
  the pref off (the strict gate decides).
- **Reachability of the fixtures' restamp sites** is read from the code, not run; each fixture
  checks the emitted facts first. The reachability statements about D9 were wrong in two
  revisions; D9 itself never depended on them.
- **A row of only private ids** through the fold and mask code (`add_row`, `folds`,
  `name_mask`): not read; the privates-only tests find out.
- **The D9 fixture's allocation** (`A` gets at least three fixed slots because it is two-phase) is read
  from `emit.rs:1225-1228`; the engine's own slot estimate also plays a part and was not
  read. The fixture asserts the observable consequence.
- **The engine's inlining limit** (eight simple fields) and the `Object.defineProperty` path to
  the add hook are the reviewers' readings of engine source that is not in this repository.
- **`js-inproc` as a shipped artifact**: not checked whether any release ships it; the absence
  test covers it with the option off.
- **Slice 1 speed**: unmeasured (step 0).
- **Keyless and compiled add paths.** D9 does not depend on them, but the statement "every add
  under key K that kept SLOTS was checked against K's row" was verified for the engine hook and
  read, not exhaustively audited, for the compiled add arms.
- **The callback-free engine entry point** for the vouched define (6.4): engine source is not
  here; confirming it is the first task of that work.
- **D10 reach.** The wrap needs more than 16,383 layouts in one module; no such program was
  found or run. The fix is specified from the code.
- **Census counts.** That a fixture's whole run has zero exit records, and that the block count
  equals the construction count exactly in the AOT lane, are **expectations** from the code
  until the first green run confirms them.
- **A failed activation** in the snapshot flow: that a transformed snapshot image runs
  correctly without the compiled tier is today's behaviour for other activation failures and
  is **unverified**. For a rejected layout table this design replaces it with a fatal error
  (6.2), which is a behaviour change for such images.
- **What H does not claim** is listed in 6.2.
- **TYPES without SLOTS**: the MIR rules are cited in 6.4; runtime helpers and baseline were not
  audited for a by-slot read that trusts TYPES alone.
- **The add hook for a private-name define** is an acceptance condition (6.3), not a verified
  fact.
- **TYPES after a private write.** `this.#x = v` is a generic store and drops TYPES. Such objects
  are off the layout today, so no regression, but a class that mutates privates in a hot method
  will not hold TYPES.
- **More stamped objects**: instances of these classes now get stamped where they were not.

## 11. Non-goals

- Private reads and writes (`this.#x`). Not cheap: D1 forbids deriving a symbol's slot from the
  layout, so a read needs its own (shape, symbol) cache. Separate feature, separate measurement.
- `static` privates, private methods and accessors, brand checks, `#x in o`.
- Optimizing derived-class field initialization.
- The inherited-setter and duplicate-name fences of the public path (#79 follow-ups).
- Out-of-order private adds. Engine or pref changes. Raising `LAY_CAP` / `kCtorSetBits`.
- Anything in 6.2's "What H does not claim": the other env tables, destination identity,
  memory isolation. Issue text in "Follow-ups to file".
- Admitting a stamped or prefix-keyed word whose row already covers the target's opaque
  positions (the cost named in 6.3a).

## 12. Open questions for the user

1. Gate: is "Priv <= 1.25 x Pub in the same run" right? With step 0's number, do you want
   slice 1 alone, or slices 2-3 as well?
2. After this lands, drop patch 0017 so the pref is on by default (yurt-firefox PR, engine
   release, pin bump)?
3. Does 161 inline simple initializers when a class also has non-simple ones?
4. *Decided (round 7):* PR T adds the two test-only shell functions, compiled only under a
   test-build flag, with a test that the shipping shell and image lack them (section 8).
5. `AGENTS.md` here says to read `docs/agents/org.md`, "a verbatim copy" of org policy;
   yurtos-rules says repositories must not carry copies. Not resolved here. (Round 6, L6: the
   reviewer confirmed this is the stop-and-tell case and is raised in the right place.)
6. Steps H (layout-table parse and checks, 150-200 lines) and K (early-key range, 40-60 lines)
   fix existing defects: confirm each goes as its own preceding PR.
7. The named add path has the same existential-extension shape that D6 closes for private adds
   (`[a]` keyed, `c` kept through `[a, c]`, restamp to `[a, b]`). It looks like an existing bug.
   It is filed as YurtOS/nightmonkey#83 (text in "Follow-ups to file"). Do you want it
   fixed together with D9 under one owner, or separately?
8. *Decided (round 7):* continue at about 2.2x the first estimate (section 9).
9. *Decided (round 8):* a rejected layout table in the snapshot flow is fatal at activation;
   no build-time check in the tool (6.2).

## Follow-ups to file

Texts for issues. Item 1 is **filed as YurtOS/nightmonkey#83** (both scenarios below, one
issue). Item 2 is written here and not filed by this design.

**1. A named add kept through one extension can be restamped to another (possible false SLOTS).**
Receiver stamped or keyed for row `[a]`; rows `[a, c]` and `[a, b]` both extend it. An add of
`c` at slot 1 is kept by `NightAddPropCheck` through the extension `[a, c]`
(`runtime/NightRuntime.cpp:7815-7831`) and the word is not marked advance-ineligible. A later
restamp to `[a, b]` checks only that the word's key or stamped id is a prefix of the target and
that the slots are occupied (`night_runtime_ctor_restamp`, `:5706-5741`; inline,
`compiler/src/wasm/mir/lower/stamps.rs:476-520`), not what slot 1 holds. The object would then
carry SLOTS for `[a, b]` with `c` in slot 1, and a by-slot typed read of `b` would read `c`'s
value. Found by reading the code while designing #53's private-name rows (which close the same
shape for private adds); **not reproduced**: it needs a restamp site for `[a, b]` reached by an
object that took `c` first. Wanted: a reproduction or an argument that no restamp site can see
such an object; if real, record at the add which extension kept it, or refuse the restamp
unless the names match.

Second scenario, same cause, through a delegate restamp (observed in review round 11): with
`[a]`, `[a, b, c]` and `[a, x, c]` installed, an `[a]`-stamped object takes `b` and `c`, both
kept through `[a, b, c]`; a delegate restamp to `[a, x, c]`, called on that object, passes the
same gates (`runtime/NightRuntime.cpp:5732-5741`: the stamped id is a prefix key, the word is
advance-eligible, the slots are covered) and publishes SLOTS for `[a, x, c]` over a slot 1 that
holds `b`. #53's D9 closes this only for targets with an opaque entry.

**2. The in-process reader trusts descriptor-named destinations.** After #53's step H the
layout table is parsed before any write and the string-literal copy may not land on the
descriptor or the layout cells. Still unchecked: the extents of the other tables
(`runtime/NightInproc.cpp:343-351` rebases them without a length check), and whether any
destination a descriptor names (string literals, layout cells, the other regions) is the region
the generated code uses. Both producers take each from one variable, so the second needs an
independent source before a check can mean anything.

## Review log

Round 1 (Claude + Codex, on `847e5e8`). Each finding was checked against the code.

1. Shared sentinel breaks the runtime's prefix relation: **confirmed** (`std::equal` at
   `NightRuntime.cpp:7821-7825`, `:7623-7627`; an extension-kept add is not marked
   advance-ineligible). Fixed: D4/D5, 6.1, tests.
2. Blob not validated; ABI owner: **confirmed** (`:1762-1797`, `NightInproc.cpp:343-351`,
   `NightRegistration.h:33`). Fixed: 6.2. Revision 1's `ABI_VERSION` reference was to the
   generated mirror, not the owner.
3. Hint advanced on a pre-fence value: **confirmed** (`build/calls/emit.rs:20-55`,
   `build/exits.rs:9-21`). Fixed: `ctor_note_private_add`, section 5; stamp, not
   `publish_layout`, for private-last rows.
4. Slices 2-3 under-specified, estimates, measurement first: **accepted**. They are now
   outlines marked as not designed to approval depth; step 0 added; sizes re-estimated. The
   zero-proto-pointer scheme is withdrawn (the existing inline arm does treat a zero pointer as
   an empty hop, `compiler/src/wasm/mir/lower/props.rs:689-697`, but that was not enough to
   settle the row layout).
5. Test scoping and the derived-class double-init case: **confirmed**
   (`run-night-tests.sh:66-93`; `init_field` is already in today's dump). Fixed: section 8. One
   requested case ("key already present in baseline on the same object") is recorded as not
   constructible for an inlined base define; deferred to slice 2's design, where the helper's
   present-branch exists.
6. Vouch justification: **confirmed**. Fixed: 6.4.
7. Scanner applies to every script: **confirmed** as a scope statement; whether events reach
   rows is untraced. Addressed by section 4's statement, tests with the pref off, and the
   facts-diff gate; the trace itself is deferred to the implementation plan.
8. Caps truncate; baseline claim too strong: **confirmed** (`emit.rs:101-110`,
   `NightObjectWord.h:137-142`). Fixed: section 3 caps, 6.5, tests.

Nits: all folded in (no claims on opaque entries; side map and `AtomTable` assertion; dump text
never interned; `Layout.opaque` separates a hole from unset; brand claim withdrawn; invisibility
vs descriptor flags; thrash note; line references corrected).

Round 2 (Claude + Codex, on `d523ac3`). Round-1 items were not re-opened.

- **B1** opaque suffix certifies an unrelated extension: **confirmed** (both restamp paths check
  the prefix key and occupancy only, `NightRuntime.cpp:5706-5741`,
  `lower/stamps.rs:476-520`). Fixed: D6 is now own-row only, 6.3; common-prefix test added.
- **B2** `layoutCellsLen` bounds a count, not the destination; input extent; fail before mount:
  **confirmed** (`NightInproc.cpp:343-370`, `NightRegistration.cpp:419-425`). Fixed as step H,
  6.2. One part is specified as a requirement with its source unread: the in-process
  reservation's extent (section 10). Packaging is open question 6.
- **M1** `0xFFF` row cap rejects valid output: **confirmed** (`mod.rs:1262-1275`). Fixed: cap is
  `LayoutKey::LIMIT`; boundary test.
- **M2** (= Claude A) opaque count not on the wire; atom range; one prefix definition:
  **confirmed**. Fixed: dense-first-use rule, `row_is_prefix`, 6.1; rejection tests.
- **M3** (= Claude C) third layout writer: **confirmed** (`build/props.rs:790-812`). Fixed:
  `Layout::define_field`/`define_opaque`, section 5; parser round trip.
- **V1** probe can skip; stamp does not prove no exit: **confirmed**
  (`baseline/codegen.rs:229-237`). Fixed: section 8 (lane marker, raw word, census check).
- **V2** `diff-facts.py` cannot fail: **confirmed** (`return 0`). Fixed: `--fail-on-diff` with
  negative fixtures, in slice 1.
- **V3** hook delivery as acceptance condition; word read at the define: **accepted**. 6.3,
  section 8.
- **Claude B** producers, null and zero cases, AOT extent, install once: **confirmed**
  (`inprocess.rs:535`, `nightmonkey/src/main.rs:751`, `NightRuntime.cpp:1782,1789-1796`).
  Fixed in 6.2; "second install in one context" is specified as rejected and listed as untraced.
- Nits: step 0 control `Q` added; 6.4 cites the MIR rules and lists the unaudited part;
  `ctor_note_private_add` compares `NameId`s against `StampCtorIn.fields`; proportion and the new
  total are in section 9.

Round 3 (Claude + Codex, on `2638e08`).

- **Claude H1 / Codex B2** destination authority, atom count, raw offsets, order, Yurt release:
  **confirmed** (`NightInprocHost.cpp:32-43` reserves table slots; the arena comes from
  `InprocAlloc`, `NightInproc.cpp:60-69`; `BuildAtoms` stops early, `NightRuntime.cpp:1576-1596`).
  Fixed in 6.2: threat model stated; authority is `InprocAlloc`'s own record in-process and the
  linear-memory size in the snapshot flow; `NightCountAtoms`; raw-word checks before rebasing;
  runs before the string-literal copy; negative test asserts no mount and local cleanup.
- **Claude H2** re-estimate H: 170-230 (not reduced to 120-160, because a real authority was
  found and the atom walk and sorted bound were added).
- **Claude H3** work bound: fixed, sort plus one pass, test at `LIMIT - 1`.
- **Claude H4** non-strict `row_is_prefix`: **confirmed** against the three sites. Fixed, 6.1;
  agreement test including empty rows.
- **Codex B1** other direction (public add borrows `[a, b]`, restamp to `[a, P]`) and keyless
  words: **confirmed** (`NightRuntime.cpp:5692-5695,5731-5734`, `lower/stamps.rs:481-489`,
  `mir/stamp.rs:68-73`). Fixed by prohibition, D9 and 6.3a, as the simpler of the two options.
- **Codex B3** snapshot tool matches rows by text: **confirmed**
  (`nightmonkey/src/main.rs:427-430,505-509`). Fixed, 6.6; collision test. Its copy of the bound
  comparison is the fourth `row_is_prefix` consumer.
- **Codex major, prefix ownership / reader coverage:** fixed, 6.1 (`LayoutRowIsPrefix`, both
  lookups through `LayoutRowKey`).
- **Codex major, no-exit gate needs instrumentation that does not exist:** **confirmed**
  (`lower/guards.rs:24-43`, `tools/guards.py:84-99`). Fixed: counter and fail-closed checker are
  slice-1 work; lane marker on both invocations; re-entry checked by a nesting assertion, 6.4.
- **Codex major, keyless guarantee overstated:** **confirmed**; revision 3 was wrong that a
  keyless word never has SLOTS. Corrected in 6.5; D9 accounts for it.
- **V2** strict mode and filters: fixed (filters rejected in strict mode). **Inliner `None`
  skip:** confirmed (`inline.rs:246-247`); fixed in section 5.
- Nits: the once-per-context rule and its open item are deleted (already asserted,
  `NightRuntime.cpp:1666-1673`); atom-count source defined; the named-path hole is open
  question 7.

Round 4 (Claude approved with nits; Codex changes required; on `034d90f`).

- **Codex 1** unchecked early-key shift: **confirmed** (`lower/stamps.rs:29`,
  `lower/inst_construct.rs:211-216`, `build/guards.rs:177-184`; the allocation word does check,
  `mir/stamp.rs:26-30`). Fixed: D10, one `early_key` function, five sites; Rust tests at the
  four boundary ids. A JavaScript-level test of the wrap is deferred as impractical (needs
  16,384 layouts).
- **Codex 2** containment is not identity of the cell region: **confirmed** (the arena holds
  several regions, `mod.rs:1190-1223`). Fixed in 6.2: equality with the base and length the code
  generator used, by a channel other than the descriptor, plus alignment; snapshot flow's weaker
  runtime guarantee stated and the equality check placed in the producer; wrong-subregion test.
- **Codex 3** negative tests may not reach the path; "genuine extension" wording: **accepted**.
  Fixed in section 8 (pinned source state, direct refusal tests, one-check-removed runs; the
  positive case reworded).
- **Codex 4** one guard is not "stayed in MIR"; corpus pairs: **accepted**. Fixed: zero exits
  over the constructor and its inlining function, induced post-guard exit fixture, manifest.
- **Codex 5** nesting assertion is not a re-entry proof; where claims are suppressed:
  **accepted**; `emit_class_rows` confirmed (`emit.rs:2868-2929`). Fixed in 6.4 (vouch narrowed
  to a new-property add on an extensible plain object; engine entry point to be confirmed) and
  section 3.
- Also fixed: prefill stops before the first opaque entry; literal stamps recorded in the writer
  table; stamp eligibility has named owners (`row_stamp_rule`, `NightRowStampAllowed`); step 0
  checks its controls' MIR and exits.
- Claude nits a-f: all applied (wording; writer table in 6.3a; keyless recipe; assertion is a
  test-build diagnostic; table order; the guard counter is counted in slice 1). The round-2 log
  entries that mention the reservation and "reject if the context has rows" are superseded by
  round 3 and left as history.

Round 5 (Codex delta on `649ad5b`).

- **1** null-pointer exemption and short tables: **confirmed** (`NightRuntime.cpp:1770-1787`
  writes only declared rows; `lower/props.rs:597-604` reads cells by baked id). Fixed in 6.2:
  `8 * rowCount == layoutCellsLen`, base and extent equal the trusted pair in every case, null
  only for an empty region; two rejection fixtures added.
- **2** the gate summed guard misses, not exits: **confirmed** (`lower/props.rs:726-736` branches
  to the failure edge without the guard lowering; exit records exist,
  `lower/exits.rs:103-115`). Fixed in section 8: zero `MIR_EXIT_CENSUS_KIND` records for the
  constructor, the execution counter kept as positive evidence, a direct-exit negative fixture.
- **3** one post-add assertion for all fixtures was wrong: **confirmed**
  (`NightRuntime.cpp:7777-7790,7839-7845,5688-5700`). Fixed: per-fixture state table; the keyless
  fixture asserts the layout id independently of SLOTS.
- **4** the stamp-eligibility owner needs the operation: **confirmed**. Fixed in 6.3a
  (`StampOp` / `op` input on both twins; same-word test under both operations).
- Also fixed: D10 applies to each prefix key in the inline restamp loop; the 6.3 sentence
  crediting the probe with non-re-entry is removed; the section 10 note about unread claim
  derivation is removed (`emit_class_rows` was read in round 4).

Round 6 (Claude, Codex, Astra, Fable, on `175a6bc`; revision 7). No finding was rebutted.

- **C1 / M1 / A2** the no-exit gate could pass on unattributed ids, and its direct-exit fixture
  exited before the late store: **confirmed** (`Q` in `mir-ctor-init-prop.js:27-37` exits at its
  first field; record and static-line formats at `NightRuntime.cpp:5005-5015`,
  `lower/exits.rs:103-115`). Fixed in section 8: complete id join that fails closed, fixture `R`
  that reaches the late store and fails only on the attributed exit, checker unit test with one
  mapping deleted.
- **M3** per-guard counter: **accepted**; `--block-census` exists (`lower/flow.rs:66-85`).
  The counter is removed from the design and from the estimate.
- **C2 / M2 / A3** look-alike fixture unreachable behind D9; D9's restamp row named no
  JavaScript path; D10 row and prefix-only mutant missing: **confirmed**. D4 is restated as a
  consistency rule tested in the Rust wire tests and its jit fixture is dropped. The restamp
  sources were traced (`emit.rs:791-812,1235-1272`, `scan.rs:960-984`): no JavaScript path
  introduces an opaque slot by restamp; a local fill reaches a target whose prefix has one.
  Each fixture now says whether JavaScript reaches it. D10 tests assert on emitted constants and
  include the prefix-only mutant. Section 4's "not traced" is replaced by the trace, which also
  settles the pref-off behaviour (rows unchanged) up to two engine-side premises listed in
  section 10.
- **M4** (user decision) destination identity removed from H: **done**; 6.2 says what H no
  longer claims. This reverses round 4, Codex 2, whose check had no independent source and
  could not fail.
- **A1** validated table could be overwritten before install read it: **confirmed**
  (`NightInproc.cpp:331-351`; install re-reads at `NightRuntime.cpp:1765-1783`). Fixed in 6.2:
  install consumes the owned parse, region words are taken before the copy, and the copy's
  destination must be disjoint from the descriptor and the layout cells; two fixtures. The
  "out of scope" note is removed.
- **M5** growth ratio for the part up for approval: stated in section 9 (about 2.2x now, 2.5x
  at revision 6) and raised as open question 8.
- **M6** slice 1 was about 17 tasks: **confirmed**. D10 is its own PR (K); the rest is T, 1a,
  1b; 23 tasks in 5 PRs, stated in section 9.
- **L1** boundaries `0x2000`, `0x2001` and the `0x1000..0x1FFF` class: **confirmed**
  (`lower/inst_construct.rs:206-216`). Added to D10 and its tests.
- **L2** snapshot-lane case and the failure behaviour of a rejected table: added (6.2,
  section 8).
- **L3** `StampOp`: **dropped**. One predicate is equally sound for both operations (6.3a);
  this reverses round 5, item 4, which followed from revision 5's choice to refuse every
  restamp, not from a soundness need.
- **L4** issue text for the named-path hole: written in "Follow-ups to file", not filed.
- **L5** the keyless fixture's check-removed state is harmless: stated in the fixture table.
- **L6** open question 5: noted, unchanged.

Round 7 (Claude, Codex, Astra, Fable, on `4ca0b6e`; revision 8). User decisions folded in:
narrow H; gate the test-only functions; continue at about 2.2x. No finding was rebutted.

- **H-NARROW** (Codex 1, Astra 1): **accepted and confirmed**. Install reads the global-binding
  payload after writing the cells (`NightRuntime.cpp:1782-1787`, `:1810-1818`) and the regex
  segment stays in use (`:1693-1695`); the in-process tables alias the descriptor buffer
  (`NightInproc.cpp:361-363`); the owned parse is in the same linear memory as `strlitAddr`
  (`:339`). 6.2 is rewritten as internal consistency plus one overlap rule (inputs install
  still reads, the descriptor buffer, the owned copy, which is now one contiguous block so
  that it has a range), with a list of what H does not claim. Removed: the in-memory and
  null-pointer rules for the cells and the in-memory rule for the string-literal destination.
  Fixtures added for cells over the global-binding payload and for writes over the owned copy.
- **M2 / TRACE** (Codex 2, Astra 2): **confirmed; revision 7 was wrong**. `LayoutRow::push`
  deduplicates (`emit.rs:93-110`), so a body that rewrites an initializer's public field gives
  a full row that extends the prefix; `.call`/`.apply` delegates are spliced in both passes
  (`emit.rs:279-316`); the shared-constructor path records a restamp itself (`:1466-1482`).
  Section 4 and 6.3a are corrected: the "no JavaScript path" claim and the pref-off "rows
  unchanged" claim are withdrawn; the introducing fixture is reclassified; a row-builder
  regression test is added; fixtures check emitted facts first. D9 is unchanged.
- **Fable N3** the `init()` pattern is refused by D9: **confirmed** (`emit.rs:809-812`,
  `:1263-1272`). 6.3a names it as a speed cost on a common pattern and names the follow-up
  without adding it.
- **Test-only gating** (Astra 4, Fable N1): **confirmed** (`shell/nightshell.cpp:116-120,169,
  175-187`). Fixed in section 8: compile-time flag, absence test on the shipping shell and
  image.
- **Codex 3** the D4 mutant could not fail with equal-length rows: **confirmed**. The unrelated
  row is now longer and the assertion is the bound disagreement.
- **Codex 4** the K matrix conflated two comparisons: **confirmed**
  (`inst_construct.rs:205-217`, `lower/stamps.rs:24-37`). 6.3a has a per-lowering table and the
  tests state the expected mutant failure per lowering.
- **Astra 3 / Claude I2** the D6 fixture needs the row `[a, P]`: **confirmed**; three rows,
  asserted in the facts dump.
- **Codex 5 / Fable N2** snapshot exclusion end to end belongs in 1b and the lane cannot set
  the pref: **confirmed** (`nightmonkey/src/main.rs:191-196`). No tool option is added; the
  lane's coverage is stated as H and pref-off; the exclusion is asserted at unit level on the
  word the tool would write.
- **Claude I1** census rule 3 named an op private-last fixtures lack: **confirmed**
  (`ctors.rs:325-331`). The op is named per family, the probe is the evidence for private-last
  rows, and the entry-not-completion limit is stated.
- **Fable N4** silent fallback on a rejected table: open question 9, with a recommendation.
- **Fable N5** stack order H, K, T, 1a, 1b: stated in section 9.
- Claude nits: `ctor_nslots` change stated as intended and speed-only; static lines joined
  only from the compile that produced the executed module; census counts called expectations;
  the failed-activation fallback called unverified.

Round 8 (Claude approved with nits; Codex, Astra, Fable; on `2e9237e`; revision 9). User
decisions folded in: filter delegate privates out of rows; a rejected table is fatal at
activation only; continue at about 2.2x. No finding was rebutted.

- **Fable P1** revision 8 slowed pref-off classes that are stamped today: **confirmed**
  (`emit.rs:93-110,809-812,1222-1224`; `mir/stamp.rs:59-63`; `NightRuntime.cpp:7805-7856`).
  Fixed in section 4: a new event variant `WritePrivate`, kept in a row only from the
  constructor's own events, neutral to the event caps and invisible to the other consumers of
  `this_events`. Pref-off rows, restamps and allocation sizes are today's and the facts-diff
  gate is strict for pref-off. The "introducing" restamp is unreachable again and its fixture
  is helper-level; 6.3a's shape list and the fixture table are simplified; the `ctor_nslots`
  note is withdrawn; the row-builder regression now asserts the delegate's private is in no
  row. The scanner-side alternative (record only in constructors) was not taken because the
  scanner has no script-kind information that was found.
- **Fable Low 1** the "own key of the full row" branch: **confirmed unreachable** for a class
  constructor (`emit.rs:1222-1224`; `construct_site_keys` is set only at `emit.rs:1486`). The
  fixture asserts the prefix-key branch only.
- **Fable Low 2** owned-copy overlap cannot be a descriptor fixture: **confirmed**; it is a unit
  test of the range predicate with injected ranges.
- **Fable Low 3 / question 9**: fatal at activation only; the build-time option is dropped.
- **Codex 1** the `[a]` to `[a, P]` trace needed a sole-participant `DelegM`: **confirmed**
  (`emit.rs:279-316,873-878`); moot for privates under the filter; the Rust test covers both
  delegate channels explicitly.
- **Codex 2** the census text described the wrong lane: **confirmed**
  (`scripts/inproc-shell.sh.in:19-21,52-72`, `run-night-tests.sh:64-79`). Fixed: one
  census-enabled in-process invocation; `--dump-mir` is not a source of ids; red expectations
  split by fixture family.
- **Codex 3** the D6 negative control could not turn red: **confirmed**
  (`NightRuntime.cpp:7815-7847`). The control is redefined and a fixed-slot positive control
  is added.
- **Codex 4** `NightCountAtoms` overflow: **confirmed** (`NightRuntime.cpp:1591`). Division
  form and an oversized-length case. Also: the round trip prints `nightTierEnabled()`;
  `NIGHT_TEST_HOOKS` is scoped to the `js-inproc` target (`CMakeLists.txt:349-379`).
- **Astra 1** the snapshot flow built a reader on an unchecked input range: **confirmed**
  (`NightRegistration.cpp:419-425`, `NightRuntime.cpp:150-156`). `NightActivate` checks the
  layout and atom input ranges against the memory size first; rejection cases added. This is
  the one addition to H this round; it is the precondition of H's own reads.
- **Astra 2** the late-guard red run does not apply to private-last fixtures: **confirmed**
  (`ctors.rs:9-25`); the probe assertion that goes red is named per family.
- Claude nits: property-style D10 test over `0x1000..=0x7FFF`; the two-phase fixture reads the
  word inside the constructor; the runner detects a shell without the hooks, AGENTS.md names
  the option, and the build work is a task of PR T; the fatal activation is recorded as a
  behaviour change in 6.2 and section 10.

Round 9 (Claude and Fable approved; Codex and Astra changes required; on `576ffb7`;
revision 10). No finding was rebutted.

- **H1** (Codex 1, Astra 1, Fable Low 1) the own-events rule inside `collect` is defeated by
  the row cache: **confirmed** (`emit.rs:259-272`: memo hit before `collect`, keyed by script,
  expander reused across constructed scripts). Fixed in section 4 by leaving the cache alone:
  `collect` and the memo stay private-free (today's values), and a constructor's own privates
  are added by a second, unmemoized walk in a new top-level `expand_ctor_row`. A role-keyed
  memo, the suggested form, was not taken: the pre-inserted empty row is also the cycle guard,
  and a second role computed in a different in-progress state changes today's rows under
  delegation cycles, which the pref-off invariant forbids. Tests: one expander, one script in
  both roles, both orders, and a cycle.
- **H2** (Astra 2, Codex 4) a range ending at 4 GiB passes the memory-size check and wraps the
  reader's end pointer: **confirmed** (`NightRuntime.cpp:153-156`). Fixed in 6.2 by rejecting
  the unrepresentable range (`base + len < 2^32`); exact-end and 4 GiB boundary tests for both
  inputs; division form kept, with the note that its mutant is killed only as wasm32.
- **M1** the D10 property test forbade constants the design emits on purpose: **confirmed**
  (`mir/stamp.rs:22-30`, `lower/stamps.rs:481-488`). Restated on what the input id contributes,
  with the legitimate keyless and prefix arms checked separately.
- **M2** the raw snapshot runs interpreted: **confirmed** (`shell/nightshell.cpp:220-222`).
  Expected `false` for the raw restore, `true` for the AOT restore; program output compared
  independently.
- **M3** hosted CI invocation: **confirmed** (`engine-release.yml:120-125`,
  `check-engine-release.sh:48-55`, `ci-suite.sh:33-35`). PR T updates the configure line and
  its pin; the `js` half of the absence check runs in CI, the `js-inproc` option-off half
  locally.
- **M4** private-last red prediction was wrong: **confirmed** (`NightRuntime.cpp:7805-7808`:
  the add at `slot == extLen` returns before clearing). The discriminating assertions are the
  set bit after the define and the private-bearing row's id after the return.
- **M5** the pref-off manifest omitted the programs it protects: **confirmed**. Manifest,
  required tables, the `private_inits` surface and the failing demonstrations are specified.
- **M6** caps: both legacy counts exclude `WritePrivate`, with a dedup arm; three cap cases
  added.
- **M7** the D6 positive control now goes through `NightAddPropCheck` (a native define).

Round 10 (Fable approved; Claude, Codex, Astra changes required; on `4b57ea7`; revision 11).
No finding was rebutted.

- **H1** (all four reviewers) the second walk replayed completed memo entries: **confirmed**
  with the reviewers' cycle (`emit.rs:259-272`, `:263-266`). The second walk is removed. The
  constructor row is now built from `expand(top)` and the top's own leading events only, for
  tops of a stated simple shape (no `Deleg`, privates before the first `DelegM`); the
  invariant "privates removed, it equals `expand(top)`" is stated and holds unconditionally
  (up to the row cap). Of the offered mechanisms this is closest to (a), with a restriction in
  the spirit of (c) that is narrower than "not in a cycle" and whose cost is named. `collect`
  is not edited at all, so its two passes, the hoisting, the self-edge skip, the caps and the
  participant map are untouched. Tests assert memo values and constructor rows separately with
  written-out rows in both orders, plus depth cap, non-simple shapes, a delegate after the
  private in both channels, counters and the row cap. Call-site citations corrected
  (`emit.rs:791`, `:801`, `:809`, `:1443`).
- **H2** (Codex 2) pointer difference: **confirmed** (`NightRuntime.cpp:153-156`). `len <=
  PTRDIFF_MAX` added to the input-range rule, with the test asked for.
- **H3** (Astra 1) D9's reachability argument ignored shorter installed prefixes: **confirmed**
  (`mod.rs:1299-1309` gives every installed strict prefix as a key; the restamp is on the
  delegate script). 6.3a and section 4 corrected; the fixture is now a JavaScript one that
  calls the delegate on the shorter-prefix receiver and checks the emitted restamp.
- **M1** (Codex 3, Astra 3, Fable Low 3) the 14-table requirement per dump cannot hold:
  **confirmed** (`dump.rs` emits no empty-table headers). Per-program pair comparison, coverage
  over the union with a named contributor per table, clean pair shown passing first.
- **M2** (Codex 4) cap test could stay green; 17-field fixture cannot reach the row cap:
  **accepted**; the first from the code (`scan.rs:311`), the second on the reviewers' reading
  of the engine. Test rewritten at the 64/65 boundary; row cap tested with synthetic events.
- **M3** (Codex) private-last: constructing checked before the set bit; the facts row checked
  to contain the opaque entry before its id is used.
- **M4** (Codex, Claude I3) D6 positive control: pre-state, both bits after, a fail-closed twin
  that shows the hook ran, tied to 6.4's entry-point task.

Round 11 (Claude and Fable approved; Codex and Astra changes required, text and fixtures; on
`5f631f2`; revision 12). No design change; no finding was rebutted.

- **1** (Codex 2, Astra 1) the row cap can collapse a two-phase pair: **confirmed**
  (`emit.rs:101-110,809-812,873-878`). The "extends exactly when today's do" claim is
  qualified, the lost suffix and restamp are documented as a speed cost, and a paired cap
  case is added.
- **2** (Codex 1, Astra 3, Fable Low 3) the goal exceeded the simple-shape rule: **confirmed**
  (`scan.rs:955-962` records `Deleg` before resolution; `emit.rs:286-288`). The goal and the
  acceptance gate are scoped to the supported shape, "pref on is unaffected" is replaced, both
  pref-on fallbacks are named, the `DelegM` wording is corrected, and fixtures are added
  (resolved and unresolved `.call(this)`, in JavaScript and in the row test).
- **3** (Codex, Astra 2, Fable Lows 1-2) D9 fixture preconditions: **accepted**
  (`emit.rs:1019,1225-1228`, `mir/stamp.rs:166-185`). `b` is added by `Object.defineProperty`;
  the receiver is a two-phase class with a three-fixed-slot allocation, with the dependency
  stated; both bits are asserted after each add; emission is checked in a lowering test; the
  restamp is shown to have run; the D9-removed run must change the id.
- **4** (Astra) `collect` does get an ignored arm: wording corrected.
- **5** (Codex) D6 citation extended to `NightRuntime.cpp:7847`.
- **6** (Claude N1) privates-only constructors change category (`emit.rs:792`): documented as
  intended, fixtures added for pref on and off, fold and mask paths listed as unread with the
  test that covers them.
- **7** (Claude N2) the private-bearing row can hold fewer public names; asserted as a strict
  prefix in the cap test.
- **8** the named-row restamp hole: second scenario added to follow-up 1, marked as being filed
  as YurtOS/nightmonkey#83, and D9's text says it covers opaque-bearing rows only.

Round 12 (Claude and Fable approved; Codex and Astra changes required, fixtures and wording;
on `2bf1841`; revision 13). No design change; no finding was rebutted.

- **1** (Codex 1, Astra 1) the D9 fixture never constructed `C`: **confirmed**
  (`calls.rs:555-560` fills `constructed` only at a resolved construct; `emit.rs:788-812`,
  `:1259-1271`). A retained, statically resolved `new C()` is added, and the census hit is
  attributed to the foreign-receiver call by a count difference between two invocations.
- **2** (Codex, Astra 3) "three fixed slots" is a minimum: wording changed to "at least three"
  in the fixture and in section 10; 6.3a now uses the same two-phase class `A` as the test.
- **3** (Astra 2, Codex) the scanner can refuse the `Deleg` event at the 64-primary budget:
  **confirmed** (`scan.rs:301-317`, `constants.rs:58`). The fallback is scoped to **recorded**
  `Deleg` events; the cap exception is documented as safe and consistent with `collect`; a
  63/64 boundary test pins both outcomes; the goal's wording follows. The alternative, a
  separate disqualifying flag, was not taken: it would be new scanner state for a case that is
  already safe.
- **4** (Codex 2) the fallback fixture's probe is read inside the constructor right after the
  define, sentinel first; the unresolved variant asserts the site has no apply target.
- Claude nit: `A`'s own restamp on `fill` is noted as not involved. Fable Low: the helper-level
  twin is named as the fallback if the JavaScript fixture's preconditions fail.

Round 13 (Codex and Astra changes required, fixtures; on `5f43374`; revision 14). No design
change; no finding was rebutted.

- **1** (Codex 2, Astra) the fallback fixture had lost "both standalone-compiled and inlined at
  `new`": **confirmed**, a regression of revision 13's rewrite. Restored, with the reason.
- **2** (Codex 1) census attribution for the D9 fixture: **confirmed** (`lower/flow.rs:67-85`
  ids are per lowered block of the enclosing function; `build/ctors.rs:60-69`;
  `NightRuntime.cpp:5016-5022` omits zero counts). Same setup in both invocations, branch right
  before the foreign call, each run joined against its own static lines, the restamp block
  identified positively, a missing count read as zero only for such a block. "Removing D9
  changes `o`'s id" is kept.
- **3** (Codex 2) the unresolved variant: **confirmed** (`dump.rs:51-62`). The site must first
  appear in `apply_sites`, then have no entry in `apply_targets`, `apply_target_sets` or
  `apply_targets_in`; the claim narrows to "no global target" if a contextual one exists. The
  boundary test says distinct public names, and the "far past the row" explanation is limited
  to straight-line stores that create the properties.

Round 14 (Codex and Astra changes required; on `66f1d1d`; revision 15). No design change to
the feature; one small diagnostic is added to PR T. No finding was rebutted.

- **1** (Codex, Astra) the D9 census step could not identify the restamp's target:
  **confirmed** (`mir/print.rs:674` prints only the index; `build/ctors.rs:109-115` keeps the
  arguments in the module table; the census line has no target). PR T makes the MIR dump print
  each `restamp`'s target and prefix ids; the fixture matches the id against the same
  compilation's facts before the zero-count rule applies, and the lowering assertion is tied
  to the same instruction. Counted: PR T is now 6 tasks, 50-75 lines.
- **2** (Codex) "the add check clears SLOTS" was too strong: **confirmed**
  (`NightRuntime.cpp:7808-7854`); an add at its predicted fixed slot is accepted, SLOTS clears
  on a conflict.
- **3** (Codex) the shape test reads the recorded `Deleg` event, `collect` reads the global
  `apply_targets` map: both sentences corrected.

Round 15 (Codex and Astra changes required; on `1db299c`; revision 16). Fixtures and wording
only; no design change to the feature. No finding was rebutted.

- **1** (Codex) `(enclosing function, target)` does not identify the block that receives `o`:
  **confirmed** (an inlined copy's returns restamp their own, `build/ctors.rs:60-69`;
  constructor splicing, `build/calls/inline.rs:335-354`; the plain dump has no inline
  provenance, `wasm/mir/mod.rs:137-139,286-301`). The foreign call moves to a separate
  top-level function, the block is selected in `init`'s own compiled function (exactly one
  `restamp`, with the target), no other function but `C`'s constructor and the root script may
  hold that target, the static census join must succeed, and only then the count rule applies;
  a missing static match is a failure. The forcing mechanism, if needed, is a non-loop try
  note in `init` (`wasm/mir/mod.rs:31-46`), with the helper-level twin as the fallback.
- **2** (Astra) the facts were not tied to the run: **confirmed** (`options.rs:282`,
  `wasm/mod.rs:1099-1101`; a failed write only logs, `likelier/dump.rs:267-270`). The
  invocation carries `--dump-facts` with a fresh path per run, and the file and the
  compiler's success line are both required.
- **3** (Codex, Astra) acceptance at a predicted slot holds only for a fixed slot: **confirmed**
  (`NightRuntime.cpp:7836-7858`). The three cases are stated: name or position conflict,
  dynamic slot, and loss of advance eligibility only on the extension path of a stamped word.
- Codex, round-trip test: **confirmed** (`mir/parse.rs:1319` reads only the index). The test
  uses a populated entry and checks the unbiased target against the id + 1 prefixes; the
  parser has to read the entry back, so PR T grows to 60-85 lines and the part up for approval
  to 590-785 (about 2.3x to 2.5x), still 25 tasks in 5 PRs.
