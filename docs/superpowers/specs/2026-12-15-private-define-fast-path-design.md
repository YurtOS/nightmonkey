# Private-field define fast path: measurement and options (slice 2 of #53)

Date: 2026-12-15. Issue: YurtOS/nightmonkey#53. Status: **draft for the user's Gate 1**; not
reviewed, nothing implemented. Base: `yurt` at `3a3e6b6` (steps H, K, T, 1a, 1b and the #83
fix). Parent spec: `2026-12-08-private-name-ctor-layouts-design.md` ("Slice 2 outline", "Slice 3
outline", section 10). This note answers the 1b plan's follow-up 7 (profile before sizing
slice 2) and proposes a smaller slice 2 than the outline's.

Every statement is marked **measured** (a timing or census run of this session), **read** (from
the code or the pinned engine's headers, not run) or **guessed**.

## 1. Summary

- Of the roughly 220 ns a private field costs over a public one on this host (135 ns on the 1b
  plan's host), about 125 ns is the engine's generic define, about 55 ns is the rest of the
  define helper call, and about 40 ns is the presence check. Nothing else is above 5 ns.
- A scratch prototype that replays the define inline from a per-site row keyed by (old shape,
  symbol), **with no new MIR opcode**, takes Priv/Pub from 3.71x to **1.37x** (measured). With
  the presence check also removed (an unsound stub, as a bound) it is **1.05x**.
- Recommendation: build that inline arm as slice 2 in one PR of about 170 to 230 production
  lines, not the outline's `init_private(i)` opcode (500 to 650 lines, no measured gain over the
  arm). Then fold the presence check into the same row (about 60 to 90 lines). The outline's
  `guard.private_absent` op is not needed in that form.
- Private reads cost 44 ns each against 0.4 ns for a public read (measured). After slice 2 they
  are most of what is left of PrivSum/PubSum (2.02x). Read-side work is a separate design and
  would pay more than slice 3 for any program that reads its fields.

## 2. Method

Engine build `/home/user/nm-engine/build-p1b`, repointed at this worktree and rebuilt; the
rebuilt `js-inproc` has the same hash as the 1b head build (`19972d9de68313d8`). Variants are
scratch edits (never committed; `scratch-variants.diff`), each built to its own shell under
`/home/user/nm-logs/slice2/variants/`. The build directory was restored to a clean build of
the worktree head afterwards (same three hashes).

Harness: `timeS.sh` and `analyzeS.py` in `/home/user/nm-logs/slice2/`, modelled on 1b's
`time4.sh`: fresh process per cell, variant and program order rotating per pass, identities
recorded at start and end, a log rejected unless every cell is present once with status 0.
Constructor programs: the 1b set (`1b-step0/r4/progs`) plus `K0`, `Kpub{1,2,4}`,
`Kpriv{1,2,4}` (n fields, then `this.a = a; this.b = b`). Loop programs time a method's inner
loop on one object (5M iterations). Numbers are the median over passes of each pass's best of
7, in ns.

Limits. No `perf` on this host, so the split comes from stubs, doubled calls and prototypes,
not from a profile. Engine source is not in the repository, so the inside of
`JS_DefinePropertyById` is not split. Matrices a, b and c ran at the same time, each pinned to
its own core, 3 or 4 passes: differences under about 20 ns per construction (10 per field) on
the private programs are noise. The control `headchk2`, scratch sources with every variant
off, differs from head by at most 7 ns on the public programs and 21 ns on the private ones
(medians of paired differences; single passes by up to 75). The host is about 1.6x slower than the
one the 1b plan's tables came from; the ratios agree with 1b's head run (3.71x here, 3.80x
there).

Variants:

| Name | What it changes | Sound? |
|---|---|---|
| `chk` | the check helper returns "absent" at once for `ThrowHas` | no (stub) |
| `c1` | the compiler emits no call for a `ThrowHas` check (constant false) | no (stub) |
| `hop2`, `lkp`, `v2id` | `HasOwnProperty`, the vouch's `lookupPure`, `JS_ValueToId` called twice | yes |
| `pure` | the check helper uses `lookupPure` on a plain object instead of `HasOwnProperty` | prototype |
| `def` | `night_runtime_init_elem` replays a cached (old shape, symbol) -> (new shape, slot) transition through `NightTryInitAddTransition`, vouched | prototype |
| `defapc` | `def` with one more `NightAddPropCheck` call per replay | yes |
| `l1` | `def`, and the lowering of `js.rt.initelem` (hidden) replays the site's row inline: shape, symbol and class word compared, then slot, shape and word stored | prototype |
| `c2`, `rd` | no call for a `ThrowHasNot` check (stub); a (shape, symbol) -> slot cache in `get_elem_pure` | stub; prototype |

The prototypes pass the 167 local night tests in the AOT lane (`night-l1all.log`, 167 passed,
0 failed, the whole directory) and the exit census of Priv, PrivSum, W3priv, P2 and Lpriv
reads 0 exits taken on `def` and `l1`. That is a sanity check of a prototype, not a gate:
the interpreter lane, jit-tests and jstests were not run. The census was seen to fail once
for the right reason: the first `def` build replayed without the vouch, lost TYPES (word
`80060003` against `80070003`) and exited at `guard.ctor` on every construction.

## 3. Where the time goes (question 1)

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

Per private field, from the paired differences (range over Priv, Kpriv4 and W3priv; P2 apart):

| Part | ns per field | How obtained | Reliability |
|---|---|---|---|
| Whole gap to the public twin | 203 to 227 (P2: 131) | Priv - Pub, W3priv - W3pub, Kpriv4 - K0 | measured |
| Presence check, call and body | 38 to 44 (P2: 42) | head - `c1` | measured; stub |
| of it, the helper's body | 25 to 38 | head - `chk`; cross-check `hop2` - head, 8 to 18 for one more `HasOwnProperty` | measured, noisy |
| of it, the call | 0 to 13 | `chk` - `c1` | difference of two noisy numbers |
| Generic define, over a cached replay in the same helper | 111 to 143 (P2: 79) | head - `def` | measured; prototype |
| of it, `JS_ValueToId` | under 5 | `v2id` - head, inside the noise | measured |
| of it, the vouch's `lookupPure` | 6 to 11 | `lkp` - head | measured, noisy |
| of it, `JS_DefinePropertyById` minus the raw slot and shape write | about 100 to 125 | remainder | **not split**: engine source absent, no profiler |
| Define helper call with the replay inside | 48 to 60 (P2: 29) | `def` - `l1` | measured; prototype |
| of it, the add hook `NightAddPropCheck` | 12 to 20 | `defapc` - `def` | measured |
| Environment reads of the name, `guard.ctor` after the defines, the inline arm | under 5 per construction, all together | `l1c1` - public twin | measured as a remainder |

Observations.

- The parts add up: 40 + 127 + 55 is about 222, against a gap of 203 to 227 (measured; stubs
  are not strictly additive).
- The `guard.ctor` re-guard is not a cost: with the define inline and the check stubbed, Priv
  is within 6 ns of Pub and W3priv within 6 ns of W3pub, guard included (measured).
- A "pure" check helper gains nothing measurable: `l1pure` - `l1` is -11 to +5 ns per
  construction, inside the noise (measured). Shaving the check's body is not worth a change.
- The first private field of an object costs about 100 ns more than the later ones on head
  (Kpriv1 - K0 = 275; Kpriv4 - Kpriv2 = 171 per field). With the inline arm the effect is gone
  (36 and 37). It is inside the generic define; why was not found.
- Word-0 objects (P2) pay about 50 ns less per generic define than objects with a class word.
  The add hook's work (12 to 20) is part of it; the rest was not found. It also disappears
  with the inline arm.
- Lpriv and P5priv end up faster than their public twins with the arm (0.94 to 0.97x on `l1`).
  Not investigated; the public twins do layout work the row-less private classes do not.

### Reads, writes, calls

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

- A private read is two helper calls (**read**: `js.rt.checkprivatefield 1, 5` then
  `getelem.data`, whose symbol key reaches `night_runtime_get_elem_pure`). It costs 43 ns
  against 0.4 for a public read (measured): 18 for the check (head - `c2`), 14 for the engine's
  by-value lookup over a cached slot (head - `rd`), 12 for the remaining call.
- A private write costs 87 ns against under 1, and drops TYPES (spec section 10).
- A private method call is cheaper than a public one here (46 against 91 ns). Why the public
  call costs 91 ns was not looked at; it is not a private-name cost.
- `#x in o` is at parity with `'x' in o`.
- In PrivSum, the two private reads are about 130 ns of 760 on head (PrivSum - Priv against
  PubSum - Pub, matrix c), so about 65 ns each in that context.

## 4. Best case (question 2)

Matrix c (`timingS-c.log`, 270 cells), the 1b programs; ratios are medians of per-pass ratios:

| Variant | Priv | Pub | Priv/Pub | PrivSum/PubSum | W3priv/W3pub | P2/Q |
|---|---|---|---|---|---|---|
| head | 625.2 | 163.6 | 3.71 (3.41 to 3.99) | 4.51 | 3.76 | 2.83 |
| `def` (replay cache in the helper) | 346.5 | 166.5 | 2.08 (1.93 to 2.12) | 2.84 | 2.05 | 1.72 |
| `l1` (inline define) | 224.8 | 162.8 | **1.37** (1.34 to 1.49) | 2.02 | 1.49 | 1.26 |
| `l1c1` (inline define, no check call) | 170.8 | 162.5 | **1.05** (1.04 to 1.10) | 1.71 | 1.00 | 0.92 |

- **Slice 2 upper bound**, per field: 168 to 200 ns of the 203 to 227 (measured on `l1`, which
  is a working prototype of the inline define, so this is also an expected value, not only a
  bound).
- **Slice 3 upper bound**, per field: 27 to 37 ns more (`l1` - `l1c1`; the stub removes the
  check entirely, a real guard keeps two compares).
- **Both**: the public twin. Priv 166.5 against Pub 161 to 165 in matrix a; Kpriv4 172 against
  K0 152 (5 ns per field, and a public field costs about 3).
- Reads: the bound is the public read, 0.4 ns. A helper-side cache with no check reaches 12.6
  (`c2rd`); an inline arm was not prototyped.

## 5. Options for slice 2 (question 3)

Common ground, **read**:

- The pair in bytecode is `CheckPrivateField ThrowHas; Pop; <value>; InitHiddenElem`. MIR today:
  `js.rt.checkprivatefield`, `js.rt.initelem ... 1`, then one `guard.unbox.obj` + `guard.ctor`
  before the first public `init_field` (1b's `ctor_note_private_add` keeps the hint alive).
- A site's add-transition row is 48 bytes in linear memory (`INLINE_IC_TRANS`: old shape, new
  shape, slot byte offset, absolute slot, four prototype pairs). The runtime touches a row
  only by its cache index (`InlineTransRow`, five call sites) and in two sweeps that zero
  whole rows: every row at the start and end of a major GC and at the end of each shrinking
  slice (`NightPurgeMovableCaches`), and all rows at a minor GC when one held a nursery
  prototype. No sweep interprets a row's words. A hidden-define site has no row today.
- `JS::Symbol` is a `TenuredCell` and its alloc kind is neither nursery-allocable nor compacted
  in the pinned engine (`include-private/vm/SymbolType.h:69`, `gc/AllocKind.h:100`). The spec
  listed "symbols are always tenured in 161" as unverified; it is now read, and a
  `static_assert` on `IsNurseryAllocable(AllocKind::SYMBOL)` can pin it.
- Neither the runtime nor the shell installs `canAddPrivateElement` (grep; the helper reads
  it at `NightRuntime.cpp:6639`).
- The engine's raw slot init applies the store mask: a replay must run under the same vouch
  1b's define uses, or it drops TYPES (**measured**, section 2).

### Option B: replay cache inside the helper (smallest; runtime only)

Mechanism. `night_runtime_init_elem` gets an arm for a private-name key on a plain object: a
generation-stamped table keyed (old shape, symbol), as `InitAddRow` is for named defines,
replayed with the existing `NightTryInitAddTransition` under `AutoVouchedStore`; filled after a
generic define that was the exact append. No compiler change, no ABI change.

Must prove.
- Replay checks (old shape, key); the slot comes from the entry. The old shape pins class,
  fixed-slot count, object flags (extensible, not watched) and the absence of the key (the
  entry exists because adding the key to that shape produced the new shape).
- Fill only for the exact fixed-slot append: new span = old span + 1, the new shape's last
  property is the key, a data property with a slot equal to the old span and below the fixed
  count, writable, configurable, not enumerable; not a dictionary shape; no `addProperty` hook;
  not watched. This needs its own populate (the spec's point: `NightPopulateAddTransition`
  admits fill and skip, refuses non-enumerable and walks prototypes).
- The key is a raw symbol pointer in C++ state, valid while the generation is unchanged
  (bumped with every purge); symbols do not move (above).
- The class word: the replay calls `NightAddPropCheck` with the real key and slot, so D6 and
  "occupancy is not identity" are the engine path's, unchanged.
- Semantics: the check op is untouched (TypeError on a second define, `#x in o`). A miss is the
  generic define at the same op: no new exit, no new resume point, no relocated receiver.

Size: 70 to 90 production lines (guessed from the 80-line scratch version).
Saves: 111 to 143 ns per field; Priv/Pub **2.08x**, PrivSum/PubSum 2.84x (measured).
Risks: low. A replay that forgets the vouch loses TYPES silently; the census catches it.
Not verified: the baseline tier calls the same helper and would gain too; not measured.

### Option B2: inline arm on the existing op, keyed site row (recommended)

Mechanism. No new MIR opcode. `js.rt.initelem` for a hidden define keeps its signature,
effects and three edges; its lowering first tries the site's own row and takes `ok_clean` on
a hit, else calls the helper as today. The helper's generic path fills the row.

- Row (the site's 48 bytes, a layout of its own): old shape, new shape, slot byte offset,
  absolute slot, key (the symbol pointer), zeros.
- Inline hit: receiver is an object; key is a symbol; `row.old == shape`; `row.key == key`;
  the class-word rule below; then store the value at `row.slot_off`, store `row.new` as the
  shape, post-barrier unless the value is a number, store the word. This is `init_field`'s
  arm (`lower/props.rs:651`) with a key compare added and the prototype hops removed.
- Class word, two cases, anything else goes to the helper:
  1. `(w & (SLOTS | RANGES)) == 0`: no change. `NightAddPropCheck` returns at once without
     SLOTS, and the vouched store clears only RANGES.
  2. The site has a hint (K, i) from `ctor_note_private_add` (entry i of K opaque), and
     `w` is constructing with K's early key and SLOTS, and `row.slot_off` is fixed slot i:
     set bit i and clear RANGES, exactly what `init_field` writes. This equals D6's result:
     slot i is below K's extension bound, entry i is opaque, the slot is fixed.
  The op carries (K, i) or "none" to the lowering (a field on the `RtOp`, printed and parsed).

Must prove, against the spec's constraints.
- **(old shape, slot, key)**: all three are compared (the slot in case 2; in case 1 the word
  needs no slot fact). `Reflect.construct(A1, [], N)` and `(A2, [], N)` share a shape and
  differ in the key compare.
- **Exact fixed-slot append only**: the helper's populate, as in option B.
- **Where the key lives against the sweeps**: in the site row. The row's words are read only
  by this site's arm and written only by the helper through this site's cache index; both
  sweeps zero whole rows; a symbol neither moves nor is nursery-allocated; a symbol or shape
  that dies does so in a major GC, whose start zeroes the row (the argument the existing
  shape pointers in rows rest on).
- **Slow path, exception, relocated receiver**: the helper call is today's, with today's
  rooting; the arm cannot GC or throw.
- **Resume at pc on fail**: there is no fail edge. The MIR op, its exits and the hint
  mechanism are 1b's. This is the main simplification over `init_private(i)`.
- **Occupancy is not identity**: the arm compares the actual symbol. The layout only says
  which slot the hinted transition must land in and which word bit to set; a foreign private
  under C's key (1b's `mis.js` case) has another symbol, misses, and takes the helper.
- **Brand semantics**: the check op is untouched in this slice.
- **Stamp epoch**: case 1 changes no bit; case 2 is a sentinel word, which bumps nothing
  (`NightObjectWord.h`, "Epoch discipline").
- **TYPES**: kept, as under the vouch. The row is filled only where the vouch's predicate
  held (plain, extensible, key absent), and the old shape pins all three.

Size: 170 to 230 production lines (guessed: lowering 60 to 80, `RtOp` field with print and
parse 30 to 40, builder 15, runtime populate and row constants 55 to 70; the scratch version
is 46 + 40 + 27 lines without the hint plumbing).
Saves: 168 to 200 ns per field; Priv/Pub **1.37x**, PrivSum/PubSum 2.02x, W3priv/W3pub 1.49x,
P2/Q 1.26x (measured on the prototype).
Risks.
- The prototype compares the whole class word with a cached "before" word and stores a cached
  "after" word. The rule above is the recommended form because it does not rest on
  `NightAddPropCheck` being a fixed function of the word; it is a few instructions different
  and its speed is **guessed** equal, not measured.
- One row per site: a class evaluated twice and alternating on one hot site misses every time
  and pays today's cost (the spec's perf note). Option B's table behind the arm would cap that
  at about 60 ns; left out until a program needs it.
- The inline shape store has no pre-barrier, as `init_field`'s; taken from existing practice,
  not re-derived.
Not verified: that the shape tree maps (old shape, private-name key, flags) to one new shape
(the named rows rest on the same property; the prototype ran 28M replays per program with 0
exits); the interpreter lane and the engine suites on the prototype; non-plain receivers
(return-override proxies and arrays miss by the populate's plain-object test, by reading).

### Option A: the outline's `init_private(i)` opcode

Mechanism. A typed terminator `[obj: constructing(K, n), key, v] -> ok: constructing(K, n+i) |
fail` with the same inline row, plus ops, printer, parser, verifier, effects, inliner remap,
rooting, liveness, a helper with its own fail contract, and the rule that `fail` resumes
baseline at the `InitHiddenElem` pc with `[obj, key, val]`.

It must prove everything B2 does, and also the resume rule and the alias region it writes.
What it adds over B2: the object stays typed across the define, so the `guard.ctor` after
the defines goes away. That guard is measured at under 5 ns per construction together with
everything else that remains. And while the check stays a generic call (slice 3 not built),
the receiver is boxed again before each define, so each `init_private` needs the guard first.

Size: 500 to 650 lines (the spec's estimate, not re-derived). Saves: as B2, within noise.
**Proportion**: about 3x B2 for no measured gain; the smaller option does not fail the
contract. Not recommended.

### Considered and dropped

- The element-add table (`elem_add_arm`, keyed (old shape, atom | 1)) already replays keyed
  adds inline. Its replay (`set_ic_trans`) does not set the constructing bit, so `guard.ctor`
  would fail on every construction, and the table is shared with string-keyed adds.
- A cheaper check body (`pure`): no measurable gain.

### Slice 3, and the read side (question 3c)

- The check is 38 to 44 ns of the 203 to 227 per field: under a fifth today, and all of what
  is left after slice 2 on a constructor (1.37x to 1.05x).
- It does not need `guard.private_absent` as a new op. At a private-init site the check and
  the define have the same receiver and key, and a hit on the define's row (shape and key)
  proves the key absent from that shape. So the check's lowering can answer `false` on a row
  hit and call the helper otherwise: about 60 to 90 lines (guessed), no new exit; "present"
  is a miss and the helper throws at the check's own pc.
- Open before that is built: the host hook. The spec requires an installed
  `canAddPrivateElement` to run before the presence test. Compiled code cannot see it today.
  Either the runtime asserts at activation that none is installed (true for this shell and
  runtime by reading) and that becomes an embedding rule, or a cell mirrors it. The user's
  call.
- **Read side.** After slice 2, PrivSum/PubSum is 2.02x and the two private reads are about
  130 of the 180 ns left; slice 3 would take it to 1.71x, read-side work towards 1.3x. A read
  costs 44 ns against 0.4 public. The same (shape, symbol) row design applies (a hit also
  proves presence, which removes the `ThrowHasNot` check), but it is a new feature (spec
  section 11) and needs its own design. Writes (87 ns, TYPES lost) are a third item.

## 6. Recommendation (question 4)

| PR | Content | Tasks | Production lines | Priv/Pub after | PrivSum/PubSum after |
|---|---|---|---|---|---|
| 2 | Option B2: row populate in the helper; (K, i) on the op; the inline arm; fixtures | 6 | 170 to 230 (guessed) | 1.37 (measured, prototype; 1.34 to 1.49) | 2.02 (measured) |
| 3 | The check answered from the define's row; hook rule decided first | 4 | 60 to 90 (guessed) | 1.05 to 1.10 (1.05 measured with a stub; the range guessed) | 1.71 (measured, stub) |
| later | Private reads (own design) | | | unchanged | towards 1.3 (guessed) |

Slice 2 as one PR, six tasks: (1) red fixtures: the define helper is not called after warm-up
(slow-call census), the class word after each define, zero exits; (2) row constants and the
helper's populate, with the symbol `static_assert`; (3) (K, i) on the op, with print and parse
round trip; (4) the inline arm; (5) semantic fixtures in both lanes: second define throws,
`#x in o`, a class evaluated twice on one site, a foreign private under another class's key,
a non-extensible and a non-plain receiver, a GC between populate and replay; mutants for each
compare of the arm; (6) the 1b timing harness and census at the head, reported as a
measurement.

Why not the smallest (B) alone: it gets 58% of the gap (2.08x) and leaves the 48 to 60 ns
helper call per field; B2 gets 86% for about 2.5x the lines and shares the populate. If the
user wants the smallest step first, B is a sound first PR, but B2 then replaces its table.

The spec's gate question (Priv within 1.25x of Pub) is met by PR 2 + PR 3, not by PR 2 alone.

## 7. Not verified, in one place

- No profile: every number is a difference between builds. The inside of the engine define
  (100 to 125 ns) is not split.
- Timing ran three pinned streams at once on a shared host, 3 or 4 passes.
- The recommended word rule differs from the prototype's (section 5, B2 risks).
- Line counts are guesses anchored on the scratch diff.
- The prototypes ran the night tests in the AOT lane only.
- The first-field effect and the class-word surcharge of the generic define are unexplained;
  both vanish with the inline arm.
- `docs/agents/org.md` here is still the stale copy (#101); this note followed yurtos-rules.

## 8. Evidence

`/home/user/nm-logs/slice2/`: `timingS-{a,b,c,r}.log` and `analysisS-*.log`; `variants/` (one
shell per variant) and `build-*.log`; `scratch-variants.diff`; `census-{def,l1}-*.log`;
`night-l1all.log`; `gen.sh`, `progs/`, `timeS.sh`, `analyzeS.py`, `buildv.sh`, `buildc.sh`,
`buildl.sh`; `aborted-timingS-m1.partial.log` (a first serial run, stopped for time, unused).
