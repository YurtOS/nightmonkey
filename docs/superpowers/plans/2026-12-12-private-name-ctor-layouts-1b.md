# PR 1b: private-name field defines on the constructor-layout path — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-1b` (branch `pr-1b`).

Revision 2 (2026-12-12): the runtime half was built and measured; see the Review log.

**Goal:** A base-class constructor whose leading field definitions include private fields
with number-literal initializers (the shape the engine inlines into the constructor) gets a
layout row that holds them as opaque entries, and constructs on the layout path: no
`guard.ctor` exit per construction, the object stamped with its row, SLOTS and TYPES kept.
After it:

1. the scanner models `CheckPrivateField` and `InitHiddenElem`, records a `WritePrivate`
   event for a private define on `this`, and exports `private_inits` (site to private id);
2. `expand_ctor_row` puts a constructor's own leading private defines into its row, for the
   supported shape only; every other shape keeps today's public-only row;
3. the MIR builder advances the constructor's predicted state past a generic private define
   (`ctor_note_private_add`);
4. the compiler stamps a row that has a private id only on its exact (own-key) arm and emits
   no restamp to it (`own_key_only`, D9);
5. the runtime's add check accepts a private add at an opaque slot of the receiver's own row
   (D6), and both stamp helpers admit an opaque-bearing row only for a word constructing
   with that row's own key (D9, replacing 1a's blanket refusal at the same place);
6. the generic private define keeps TYPES when it is a plain add (the vouched define).

**Spec:** `docs/superpowers/specs/2026-12-08-private-name-ctor-layouts-design.md` (approved).
D6, D9, D10 (`:62-66`); section 4, scanner and rows (`:125-296`); section 5, the builder
(`:298-355`); 6.3 the add check and 6.3a D9 (`:530-660`); 6.4 the vouched define
(`:689-722`); 6.5 baseline; section 8 tests (`:780-1215`); the 1b row of section 9 (`:1238`:
6 tasks, 185-245 production lines). Issue: YurtOS/nightmonkey#53. Stack: 5/5 (H #84, K #85,
T #87, 1a #90 merged).

**Base:** `origin/yurt` at `3681f78`. Every `file:line` below was read in that tree.

**Tech stack:** Rust (`compiler/`), C++ (`runtime/`), night tests (`tests/jit-test/night/`),
one pinned count (`scripts/test-layout-table.py`). **No ABI change** (the wire is 1a's).

## What was measured for this plan, and what was not

**Read this first.** Revision 1 was written without an engine build and marked everything in
`runtime/` **derived**. The user then allowed one build directory,
`/home/user/nm-engine/build-p1b`. For revision 2 the whole prototype (compiler and runtime
halves) was built there from a scratch clone of `3681f78` and run. In this revision a
statement about behaviour was observed on that prototype unless it is marked **derived**,
**predicted** or **not run**.

- **The prototype.** `/home/user/nm-logs/1b-plan/proto-v2.patch` (production code) and
  `proto-v2-with-tests.patch` (with the C++ cases). It is a prototype: not written
  test-first, without `admit_this_event` and the group-table line, and none of the Rust unit
  tests of Tasks 1 to 3 exist. `build-p1b` holds a build of it **plus a scratch-only debug
  print** (`NIGHT_DBG_ATOMS`, in `BuildAtomIds`) that must never reach the branch: the
  executing agent rebuilds `build-p1b` from the worktree before relying on it.
- **Measured on the prototype** (evidence under `/home/user/nm-logs/1b-plan/`, fixtures and
  goldens in its `fx/`; timing and census under `/home/user/nm-logs/1b-step0/`):
  - configure and build exit 0; the revision-1 C++ compiled unchanged;
  - `python3 scripts/test-layout-table.py`: 105 passed (104 at the base);
  - class words in the AOT lane, base against prototype (Task 6, `private-ctor-path.js`);
  - the stamp matrix, all six rows and their named controls (Task 5);
  - the add check: own-row cases, the private past the own row, the foreign private (Task 5);
  - the vouch: TYPES kept on a private define, dropped on a public computed define (Task 6);
  - the reader fixtures of the two extension loops, with the alias found (Task 7);
  - the runtime mutants D1 to D7, D4a to D4c, V1 to V4, L1 to L4, and the compiler mutant
    S5, each built in `build-p1b` (tables in Tasks 1, 5, 6, 7; logs `fx/mutants-1.log`,
    `fx/mutants-2.log`, `gate-off-mutant-S5.log`);
  - night tests: 148 passed, 0 failed in each of the four tiers (strict AOT and interpreter
    on the final prototype; baseline and mir-stress on the prototype before the
    privates-only rule of Task 3);
  - both facts gates over the 148 night tests (Verification 6 and 7), and the strict gate
    red on S5;
  - the in-process facts diff of Priv against the host tool's and against Task 3 Step 5;
  - census: zero taken exits in Priv and PrivSum with no allowance;
  - timing: six paired passes, twice (Measurement).
- **Predictions of revision 1 that were wrong** (each is corrected where it stood):
  1. the timing expectation, 2.14x to 2.30x: measured **3.08x** (Measurement, with the
     cause);
  2. mutant D2 is killed by the C++ case only, not by matrix f (Task 5);
  3. the add-check control "wrong slot, with an extension installed: advance-ineligible":
     the word stays eligible, only CLOSED is cleared (Task 5);
  4. the non-extensible vouch case cannot be observed: `Object.preventExtensions` zeroes
     the class word (Task 6);
  5. how the matrix receivers are made: a constructor without a row has word 0, not a
     keyless sentinel, and the MIR tier publishes before `this` escapes, so a probe after
     the last field sees a stamped word, private-last rows included (Task 5);
  6. V2 has a killing fixture after all (Task 6);
  7. a privates-only class should **not** get a row: it gains nothing and its construction
     got 31% slower (Task 3, spec delta 12, open choice 7).
- **Not run on the prototype:** the Rust-side mutants (S1 to S4, S6, S7, C1 to C4, R1 to R7,
  N1 to N4: their tests are not written); the Rust unit tests of this plan; full jit-tests
  in either lane; the snapshot round trip; the baseline and mir-stress tiers on the final
  prototype (they ran on the one before the privates-only rule); the benchmark corpora of
  Verification 7; `cargo clippy` (`cargo fmt --check` passed).
- **Read, not run:** the engine path of the vouched define, in `yurt-firefox` patches
  (`patches/0009`, `0010`) and a local Firefox 161 checkout (`/home/user/ffwork/ff`,
  `js/src/vm/NativeObject.cpp`). Task 6 says what was read.
- If execution finds a measured statement of this plan false on the branch's build, **stop
  and report; do not adapt the test to the result.**

## Step 0 and the user's decision of 2026-12-12 (decision b)

Step 0 was rerun on 2026-12-12 (`/home/user/nm-logs/step0-r2/`: `gen.sh`, `time.sh`,
`analyze.py`, `analysis.log`, `census-check.log`). Median of bests, ns per construction:
Pub 134.5, Priv 675.7 (5.01x), PubSum 139.8, PrivSum 817.7 (5.88x); P2 - Q, the cost of two
generic private defines without the exit, 159.0 (152.7 to 162.1). Derived from that: slice 1
alone leaves Priv at about 2.14x to 2.30x of Pub. **Slice 1 cannot meet the 1.25x gate.**
**Measured on the prototype since: 3.08x** (Measurement): the derivation was too optimistic,
and the conclusion about the gate stands.

**The user decided (2026-12-12): land 1b first, then measure the real Priv/Pub on 1b's
build, and decide slices 2 and 3 from that number.** So this PR has no speed gate. Its
Verification includes a Step-0-style measurement on 1b's build with the step0-r2 harness,
**reported apart from the correctness evidence**, and the census result that Priv's
constructor takes zero exits (today it takes a `guard.ctor` exit on every construction:
`census-check.log`, "exit 24 sid#48 pc 48 taken 14100000 times").

**Decision a (2026-12-10, carried from 1a):** 1a's blanket stamp refusal on opaque rows is
relaxed to D9 in 1b at the same place, `NightRowStampAllowed`.

## Finding: the pinned engine inlines simple field initializers by default

The spec is written for "pref off (the shipped setting)" (`:268`). That is no longer the
shipped setting. Measured in `build-prk` (engine `engine-v161.0-5`):
`getPrefValue("experimental.inline_simple_field_initializers")` is `true` with no
`--setpref`; `dis` of `class Priv { #x = 0; ... }` shows the inlined
`GetAliasedVar "#x"; CheckPrivateField 0 3; Pop; Zero; InitHiddenElem; Pop` in the
constructor; with `--setpref=...=false` the pref reads `false`. yurt-firefox dropped its
patch 0017 ("drop patch 0017; JSOP_SEMANTICS_VERSION 3 (NightMonkey#53)"). The pref is a
startup pref (`setPrefValue` refuses it).

What follows for this PR:

- **1b changes rows for default programs.** Any base class with inlinable private fields
  gets a new row. The spec's "strict no-change gate for pref-off programs" holds only under
  an explicit `--setpref=experimental.inline_simple_field_initializers=false`.
- The gate splits in two (Verification): a **strict** gate with the pref forced off, and a
  **facts-change-expected** gate at the default, with the expected diff written down.
- The snapshot flow cannot set prefs, so it now runs the pref-on path. Its round-trip
  fixture (`tests/fixtures/snapshot-roundtrip/main.js`) already has
  `class Box { #v = 1; #w = 2; constructor(k) { this.k = k; } }` built at init, so the
  tool's exclusion of private rows (1a, spec 6.6) becomes reachable end to end by this PR.
- When is a field inlined (read in the engine frontend, `frontend/Parser.cpp` at the pref
  test): only when **every** non-static field of the class has a plain (or private) name and
  a number-literal initializer, up to a maximum count. One non-inlinable field sends all of
  them to the initializer function. So no user code runs between a constructor's inlined
  defines. The reader fixtures in Task 7 depend on this.

## Scope

Six production pieces in seven tasks (the seventh is tests only). In scope: everything in
the 1b row of spec section 9, the items 1a's plan handed over ("What 1b must add", "Open
questions for 1b's plan"), and the measurement of decision b.

## Non-goals

- Slices 2 and 3 (inline private define, presence check without the generic call).
- Delegate privates, derived-class privates, `static` privates: they stay out of rows
  (spec section 4). This plan tests that they do.
- Admitting a prefix-keyed or stamped word whose row already covers the target's opaque
  positions (spec `:650-656`, a named follow-up).
- #89 (dead `StampCtorIn.ext_bound`, the duplicate bound owner `ext_bound_of`): 1b does not
  need it. The prototype adds one field next to `ext_bound` and reads neither.
- #88 (`likelier/emit.rs:1048`, mutant K3): **not covered here, and the line is not moved
  onto `row_is_prefix`.** Reason: the line compares fill-run candidates, which are runs of
  named property stores after a `new`; a private define is never a member of one, so 1b
  neither changes what the line sees nor gains a test that could tell a wrong comparison
  from a right one. Moving it would be a refactor with no failing test, which is what #88
  is open for.
- No GitHub action, no push, no hosted CI dispatch by the executing agent beyond the one
  push "Review before you push" allows.

## Global constraints

- **Compiler first, runtime after, and why that is safe.** With the compiler half alone an
  opaque-bearing row exists and the runtime treats a private add at its slot as a mismatch
  (SLOTS cleared, as today) and refuses every helper stamp of the row (1a). Measured: the
  prototype's output runs on the base runtime. Each runtime task then has a red test that
  only it turns green. The compiler's own D9 (Task 2) lands **before** the first row with a
  private id (Task 3): no commit has such a row with a keyless or prefix-keyed inline stamp.
- **Red test first.** Each task commits its failing tests, records the output, then commits
  the change. Where a test needs a new name to compile, the red commit adds a named stub.
  Night tests that are red are committed with the task that turns them green, in the red
  commit, and the task records the failing run (`scripts/run-night-tests.sh` output for that
  file) before the fix.
- **Every commit passes** `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings`.
- **Mutants are run at execution and reported per sample** (the tests that failed and the
  first diagnostic). The mutant tables below are **predictions**: none was run by the
  planner unless the table says **measured** (revision 2 ran the runtime mutants and S5 on
  the prototype; the Rust-side ones wait for their unit tests). A measured mutant is run
  again at execution, on the branch's code and the committed tests. A mutant that survives
  is a finding to report, not a row to delete.
- **Scratch edits never reach a commit**: one file, build, run, `git checkout -- <file>`;
  `git status --porcelain` before every commit.
- **Proportion.** Spec: 185-245 production lines, 6 tasks. Plan: about 235 added, 36
  removed, 7 tasks (Estimates). If the diff passes about 2x the plan, stop and tell the
  user.
- **Disk.** `/home/user/nm-engine/build-p1b` exists (1.9 GB) and is the one build directory
  the user allowed; reuse it, and `/home/user/nm-engine/build-prk` as the base build.
  **2.2 GB free at revision 2**, under the 2.5 GB the coordinator asked to keep (the build
  took 4.9 to 3.0; about 0.7 GB more went to files that are not this work's). A debug cargo
  test target is about 2.3 GB with
  `export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`: it
  does **not** fit next to `build-p1b` today. Check `df -h /home/user` first and report to
  the coordinator before `cargo test`; do not delete anything that is not this task's. A
  gate run writes about 250 MB of `.wasm` per build: delete each output directory after its
  comparison. Mutants rebuild in place in `build-p1b` (runtime-only rebuild about 7 s, a
  compiler change about 70 s).
- **Environment trap.** An `rm` guard on `PATH` refuses `rm` from scripts; at the base
  `python3 -m unittest discover -s scripts/tests` reports 234 tests with 22 failures, all in
  `test_snapshot_roundtrip.py`. Base behaviour on this machine; do not work around it.
- **Hosted CI budget.** `AGENTS.md` links no gates document. This plan dispatches no hosted
  CI.
- **Process note.** `docs/agents/org.md` in this repository is an older copy of
  `/home/user/yurtos-rules/org.md` (spec open question 5). Nothing here depends on a rule
  the two state differently; "Review before you push" from the newer one is followed.

## Pieces (checked against `3681f78`)

| # | Piece | Where | Today |
|---|---|---|---|
| 1 | scanner ops | `compiler/src/likelier/scan.rs`: `special()` `:1086-1150`, generic path `:1298-1314`, `get_aliased_var` `:1719-1733` (`CKey::Aliased { scope, slot }`) | both ops take the generic path: operands popped, results unknown |
| 2 | `this` events | `scan.rs`: `primary_events` `:58`, `TEvent` `:68`, `ScanTables` `:89`, `record_this_event` `:301-318` | `Write`, `Deleg`, `DelegM`; caps 64 primary, 128 total |
| 3 | facts | `compiler/src/facts.rs:265` (next to `apply_sites`), `compiler/src/likelier/dump.rs:51` | no private fact |
| 4 | rows | `compiler/src/likelier/emit.rs`: `CtorRowExpander` `:211-325` (`collect` match `:298-307`), `emit_ctor_publish` match `:695-699`, `collect_rows` (three `expand` calls near `:788`, `:801`, `:809`; `row_is_prefix` `:812`), suffix test `:1265`, `emit_class_rows` `:2868-2954` (group tables copied near `:2949`) | rows hold names only |
| 5 | builder | `compiler/src/wasm/mir/build/op_objects.rs:91-107` (`InitHiddenElem` to `RtOp::InitElem`), `build/ctors.rs`: `ctor_stamp` `:9-25`, `make_ctor_layout` `:122-178`, `ctor_set` `:240-330` | the hint advances only on `init_field` |
| 6 | compiler D9 | `compiler/src/wasm/mir/stamp.rs` (`early_key`, `row_is_prefix`, `restamp_args`), `compiler/src/wasm/translate.rs:1457-1479` (`StampCtorIn`), `compiler/src/wasm/mod.rs:1325-1355` (the one `StampCtorIn` literal outside tests), `lower/stamps.rs:12-108` (`ctor_stamp_inline`, exact arm), `:463-552` (inline restamp), `baseline/codegen.rs:229-245` | every row may take the keyless arm and prefix-keyed restamps |
| 7 | runtime D9 | `runtime/NightLayoutTable.h:60-125` (`NightRowStampAllowed(rows, layoutId)`), `runtime/NightRuntime.cpp`: `night_runtime_ctor_stamp` `:5647-5670`, `night_runtime_ctor_restamp` `:5675-5714` | blanket refusal of an opaque-bearing row (1a) |
| 8 | runtime D6 | `NightRuntime.cpp`: `NightAddPropCheck` `:7748-7848` (own-row search `:7789-7795`) | a private key matches no entry: SLOTS cleared or advance-ineligible |
| 9 | vouch | `NightRuntime.cpp`: `AutoVouchedStore` `:2354-2371`, `night_runtime_init_elem` `:4681-4727` | the define drops TYPES through the store choke |
| 10 | hooks | `shell/nightshell.cpp:116-201` (`nightClassWord`, `nightTestStamp`, `nightTestLane`), `tests/jit-test/night/test-hooks.js` (the fixture style) | |
| 11 | C++ cases | `tests/runtime/layout_table_test.cpp:655-668`, `scripts/test-layout-table.py:14` (`EXPECTED = 104`) | |

## Owners (org.md "Single owner for every invariant")

| Invariant | Owner | Everyone else |
|---|---|---|
| Which bytecode is "a private define on `this`" | `Scanner::init_hidden_elem` (`scan.rs`) | it records the event and the `private_inits` site together; nobody else looks at the op |
| Whether a `this` event is admitted (dedup and caps) | `record_this_event` (through the pure `admit_this_event`) | the op handlers call it; `primary_events` stays the reader's count |
| Which private defines enter a constructor's row | `CtorRowExpander::expand_ctor_row` (`emit.rs`) | the three constructor-row call sites call it; `collect` and `emit_ctor_publish` drop `WritePrivate` |
| "A generic private define advanced the predicted state" | `ctor_note_private_add` (`build/ctors.rs`) | `op_objects.rs` calls it after the define; nothing else touches the hint for a private |
| Which stamps a row with a private id may take, compiler | `stamp::own_key_only` (`mir/stamp.rs`), stored once as `StampCtorIn.own_key_only` in `layout_env` | `ctor_stamp` (first stamp: exact arm) and `restamp_args` (no restamp), which both tiers share |
| The same, runtime | `NightRowStampAllowed(rows, layoutId, word)` (`NightLayoutTable.h`) | both helpers ask it once, after the word's own gates and before anything is written |
| Which add a private key may be at an opaque slot | `NightAddPropCheck` (D6) | the engine hook's one callee |
| When a private define is a plain add that keeps TYPES | the four-condition test in `night_runtime_init_elem` | baseline and MIR both call this helper |
| "An opaque entry carries no claim" in class rows and group tables | `emit_class_rows` (1a) | Task 3 adds the group-table test |

## File structure

| File | Task | Kind |
|---|---|---|
| `compiler/src/likelier/scan.rs`, `compiler/src/facts.rs`, `compiler/src/likelier/dump.rs`, `compiler/src/likelier/emit.rs` (two match arms, one copy) | 1 | production |
| `compiler/src/likelier/scan.rs` (test module, new) | 1 | test |
| `compiler/src/wasm/mir/stamp.rs`, `compiler/src/wasm/translate.rs` (`StampCtorIn`), `compiler/src/wasm/mod.rs`, `compiler/src/wasm/mir/build/ctors.rs` (`ctor_stamp`) | 2 | production |
| `compiler/src/wasm/mir/stamp.rs` and `compiler/src/wasm/translate.rs` (tests) | 2 | test |
| `compiler/src/likelier/emit.rs` (`expand_ctor_row`, three call sites) | 3 | production |
| `compiler/src/likelier/emit.rs` (tests), `tests/jit-test/night/private-rows-facts.js` (new) | 3 | test |
| `compiler/src/wasm/mir/build/ctors.rs`, `build/op_objects.rs` | 4 | production |
| `tests/jit-test/night/private-ctor-hint.js` (new) | 4 | test |
| `runtime/NightLayoutTable.h`, `runtime/NightRuntime.cpp` | 5 | production |
| `tests/runtime/layout_table_test.cpp`, `scripts/test-layout-table.py`, `tests/jit-test/night/private-add-check.js`, `private-stamp-matrix.js` (new) | 5 | test |
| `runtime/NightRuntime.cpp` (`night_runtime_init_elem`) | 6 | production |
| `tests/jit-test/night/private-vouch.js`, `private-ctor-path.js` (new) | 6 | test |
| `tests/jit-test/night/private-readers.js` (new) | 7 | test |

## Task 0: rebuild from the branch, and what is left to measure

No commit. Revision 2 already measured most of what revision 1 put here (the build, the
acceptance condition of spec 6.3, the words, the matrix, the mutants of the runtime half).
What remains before Task 1:

- [ ] `df -h /home/user` (see "Disk"). Rebuild `/home/user/nm-engine/build-p1b` from the
      worktree at `3681f78` (it currently holds the prototype with a scratch debug print):
      the configure line is in `/home/user/nm-logs/1b-plan/p1b-configure.log`
      (`-DNIGHT_TEST_HOOKS=ON`, the dist and toolchain of `build-prk`).
- [ ] Base totals not yet measured: `cargo test --workspace --locked` with the default
      features (the prototype run, with `--no-default-features --features ff161`: lib 152,
      `domtree_diff` 5, `reducify_limit` 3, `night_snapshot` 3, `digest-validation` 3,
      `nightmonkey` main 2, `wasm_jit_runner` 3); full jit-tests in both lanes on
      `build-prk` (1a's record: 14297 AOT, 14453 interpreter). Already measured at the base
      and on the prototype: `python3 scripts/test-layout-table.py` 104, night tests 148 in
      each of the four tiers.
- [ ] Confirm `ThrowCondition::ThrowHas == 0` in the pinned engine's headers and that a
      field define's `CheckPrivateField` carries it while `this.#x`, `this.#x = v` and
      `#x in o` do not (`dis` in `js-inproc`). Task 1 depends on it. Measured indirectly
      twice: the define's operands are `0 3`, and mutant S5 (operands kept for every use)
      moves the facts of `mir-misc-ops.js` and `mir-rare-ops.js` while the rule as written
      moves none.
- [ ] Re-read the vouch's engine path at the pinned tag (Task 6 Step 1).

**Already measured (do not redo, but stop if the branch's build disagrees):**

- *Acceptance condition of spec 6.3* (the add hook runs for a private-name define, with the
  slot). Base, AOT lane, `class Priv { #x = 0; #y = 1; constructor(a, b) { this.a = a;
  this.b = b; } }`: the finished object's word is `00000002`, the id with **no** SLOTS and
  no TYPES. The hook saw the private key at slot 0, matched no entry and cleared SLOTS. On
  the prototype the same object is `000b0002`: id 2, SLOTS, TYPES, CLOSED, the flags of the
  public twin `Pub`.
- *D6 sets the field bit.* `class C { #p = 0; constructor(i) { probe(this); this.a = i } }`:
  in the probe the word is constructing with `C`'s key, field set `0b1`, SLOTS, TYPES. At
  the base it is already without SLOTS.

## Task 1: the scanner sees a private define on `this`

**Files:** `scan.rs`, `facts.rs`, `dump.rs`, `emit.rs` (two arms and one copy).

**What changes.** Two ops leave the generic path. A new event, `WritePrivate(NameId)`, with
its own dedup and cap. A site-keyed fact. **No row changes in this task**: both readers of
the events drop the new variant.

**The operand rule (a spec delta, measured).** The spec expected that modelling the two ops
could move a site-level table (`:272-275`). It did: with `CheckPrivateField` keeping its
operands for every use, `mir-misc-ops.js` gained `call_types 144:97`, `elem_sites 112:20`
and `elem_write_sites 117:54` (a private read and write now looked like element accesses on
`this`). With the rule below, the facts of `mir-misc-ops.js` and `mir-rare-ops.js` differ
from the base by one `private_inits` line each and nothing else
(`/home/user/nm-logs/1b-plan/mir-misc-ops.*.facts`). Rule: **only the check of a define
(`ThrowHas`) keeps its operands; every other use keeps the generic model.**

- [ ] **Step 1: red.** Add to `scan.rs` the stub
      `fn admit_this_event(_: &[TEvent], _: &TEvent) -> Admit { Admit::Push }` with
      `enum Admit { Push, Duplicate, Capped }`, the variant `TEvent::WritePrivate(NameId)`
      (with the two `emit.rs` arms so the crate compiles), and a test module:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::LAY_CAP;
    fn ids(n: usize) -> (Vec<NameId>, Vec<NameId>) {
        let mut names = crate::ids::Names::default();
        let public = (0..n).map(|i| names.intern_str(&format!("f{i}"))).collect();
        let private = (0..n).map(|i| names.intern_private(1, i as u32)).collect();
        (public, private)
    }
    /// A private define is deduplicated like a write, and against its own
    /// kind only.
    #[test]
    fn write_private_dedups() {
        let (_, p) = ids(2);
        let ev = [TEvent::WritePrivate(p[0])];
        assert_eq!(admit_this_event(&ev, &TEvent::WritePrivate(p[0])), Admit::Duplicate);
        assert_eq!(admit_this_event(&ev, &TEvent::WritePrivate(p[1])), Admit::Push);
    }
    /// Its cap is its own: LAY_CAP private defines, whatever else is there.
    #[test]
    fn write_private_has_its_own_cap() {
        let (f, p) = ids(LAY_CAP + 1);
        let mut ev: Vec<TEvent> = f.iter().map(|&n| TEvent::Write(n)).collect();
        ev.extend(p[..LAY_CAP].iter().map(|&n| TEvent::WritePrivate(n)));
        assert_eq!(admit_this_event(&ev, &TEvent::WritePrivate(p[LAY_CAP])), Admit::Capped);
        ev.pop();
        assert_eq!(admit_this_event(&ev, &TEvent::WritePrivate(p[LAY_CAP])), Admit::Push);
    }
    /// Private defines do not use up the two legacy budgets: with 16 of
    /// them present, the 64th primary event and the 128th event are still
    /// admitted, and the 65th and 129th are not.
    #[test]
    fn write_private_leaves_the_legacy_caps() {
        let mut names = crate::ids::Names::default();
        let mut ev: Vec<TEvent> =
            (0..LAY_CAP as u32).map(|i| TEvent::WritePrivate(names.intern_private(1, i))).collect();
        let mut w = |i: usize| TEvent::Write(names.intern_str(&format!("w{i}")));
        for i in 0..PRIMARY_EVENT_CAP - 1 {
            ev.push(w(i));
        }
        assert_eq!(admit_this_event(&ev, &w(1000)), Admit::Push);
        ev.push(w(1000));
        assert_eq!(admit_this_event(&ev, &w(1001)), Admit::Capped);
        assert_eq!(primary_events(&ev), PRIMARY_EVENT_CAP);
        let d = |i: u32| TEvent::DelegM(ScriptId::new(i));
        for i in 0..(TOTAL_EVENT_CAP - PRIMARY_EVENT_CAP - 1) as u32 {
            ev.push(d(i));
        }
        assert_eq!(admit_this_event(&ev, &d(9000)), Admit::Push);
        ev.push(d(9000));
        assert_eq!(admit_this_event(&ev, &d(9001)), Admit::Capped);
    }
}
```

      (Adjust constructors such as `ScriptId::new` to the crate's; the cases are the
      contract.) **Predicted red:** `write_private_dedups` fails on the first assertion
      (`left: Push, right: Duplicate`); `write_private_has_its_own_cap` and
      `write_private_leaves_the_legacy_caps` fail on their `Capped` assertions. Commit
      `test: this-event admission for private defines (red)`.
- [ ] **Step 2: implement.** From the prototype (`proto-v1.patch`), restructured so the rule
      is the pure function:

```rust
/// The events the reader's first budget counts.
pub(super) fn primary_events(ev: &[TEvent]) -> usize {
    ev.iter().filter(|e| !matches!(e, TEvent::DelegM(_) | TEvent::WritePrivate(_))).count()
}
/// The events the two legacy budgets count: every one but a `WritePrivate`.
fn legacy_events(ev: &[TEvent]) -> usize {
    ev.iter().filter(|e| !matches!(e, TEvent::WritePrivate(_))).count()
}
/// Whether `ev` joins `events`: a write, public or private, once; a private
/// define under its own cap (LAY_CAP: a row holds no more), so that it
/// never uses up the budgets the public events had before it existed.
fn admit_this_event(events: &[TEvent], ev: &TEvent) -> Admit {
    if matches!(ev, TEvent::Write(_) | TEvent::WritePrivate(_)) && events.contains(ev) {
        return Admit::Duplicate;
    }
    let capped = if let TEvent::WritePrivate(_) = ev {
        events.len() - legacy_events(events) >= crate::constants::LAY_CAP
    } else {
        primary_events(events) >= PRIMARY_EVENT_CAP
            || (matches!(ev, TEvent::DelegM(_)) && legacy_events(events) >= TOTAL_EVENT_CAP)
    };
    if capped { Admit::Capped } else { Admit::Push }
}
```

      `record_this_event` becomes: `Duplicate` returns, `Capped` counts
      `caps.this_events` and returns, `Push` pushes. **Check against the base while
      writing:** the base's dedup and cap expressions at `:301-318` must be reproduced
      exactly for the three old variants (the test `write_private_leaves_the_legacy_caps`
      pins the two limits; the strict gate pins the rest). Then the ops:

```rust
// special(): add InitHiddenElem and CheckPrivateField.
fn check_private_field(&mut self, throw_condition: u8, _msg_kind: u8) {
    // [obj, key] -> [obj, key, bool]. Only the check of a define
    // (ThrowCondition::ThrowHas, 0) keeps its operands, for
    // `init_hidden_elem`; a read, a write and `#x in o` keep the generic
    // model, so no element-site fact moves.
    if throw_condition != 0 {
        self.pop_e();
        self.pop_e();
        self.push_e(Entry::imm(Prims::EMPTY));
        self.push_e(Entry::imm(Prims::EMPTY));
    }
    self.push_e(Entry::imm(Prims::EMPTY));
}
fn init_hidden_elem(&mut self) {
    // [obj, key, val] -> [obj]: the same `obj` entry. No constraint for
    // the value: an opaque slot carries no claim.
    self.pop_e();
    let key = self.pop_e();
    let obj = self.pop_e();
    if let (Val::Key(CKey::This), Val::Key(CKey::Aliased { scope, slot })) =
        (&obj.val, &key.val)
    {
        let n = self.names.intern_private(scope.id(), slot.get());
        self.record_this_event(TEvent::WritePrivate(n));
        self.tables.private_inits.insert(Site::new(self.script_id, self.cur_pc), n);
    }
    self.push_e(obj);
}
```

      `ScanTables` gains `pub private_inits: HashMap<Site, NameId>`; `LikelyFacts` gains the
      same field (doc comment: a prediction, read by `ctor_note_private_add` only; the
      run-time side checks the actual key); the emitter copies it
      (`facts.private_inits.clone_from(&self.tables.private_inits)`); `dump.rs` prints
      `private_inits {site} = {esc(name)}`. In `emit.rs`: `collect`'s arm becomes
      `TEvent::Deleg(_) | TEvent::WritePrivate(_) => None` and `emit_ctor_publish`'s
      `TEvent::Write(_) | TEvent::WritePrivate(_) => None`. The suffix test at `:1265` is a
      `matches!` on `Write` and needs no edit (spec `:152`: a delegate's private never
      completes a suffix); say so in the commit message.
- [ ] **Step 3:** tests green; `cargo fmt`, clippy, `cargo test --workspace --locked`.
- [ ] **Step 4: the task's gate (needs `build-p1b` rebuilt at this commit).** For every
      night test, facts at this commit against the base (`tools/diff-facts.py`): the only
      differences are added `private_inits` lines. **Measured on the prototype** for
      `mir-misc-ops.js` and `mir-rare-ops.js` (one line each, `meta n_cons` unchanged), the
      only two night tests that declare a private field. `--dump-mir` text byte-equal for
      every night test.
- [ ] Commit `feat: scanner records private field defines on this`.

**Mutants (predicted, except S5: measured).**

| # | Mutant | Must fail |
|---|---|---|
| S1 | `admit_this_event`: drop `WritePrivate` from the dedup test | `write_private_dedups` |
| S2 | the private cap compares with `PRIMARY_EVENT_CAP` | `write_private_has_its_own_cap` |
| S3 | `primary_events` counts `WritePrivate` | `write_private_leaves_the_legacy_caps` (the 64th write is refused) |
| S4 | `legacy_events` counts `WritePrivate` | the same test, at the `DelegM` half |
| S5 | `check_private_field` keeps the operands for every `throw_condition` | **measured:** the strict gate exits 1 with `FAIL night/mir-misc-ops` (`call_types`, `elem_sites` differ, MIR differs) and `FAIL night/mir-rare-ops` (`/home/user/nm-logs/1b-plan/gate-off-mutant-S5.log`) |
| S6 | `init_hidden_elem` matches any receiver, not `CKey::This` | Task 3's fixture `private-rows-facts.js` (a private stamped on another object's class would enter no row, but `private_inits` gains a site; the fixture's `mir-lacks` for the derived class) and Task 4's negative case. If neither kills it, report: the row builder may make it unobservable |
| S7 | call site: `record_this_event` not called from `init_hidden_elem` | Task 3's e2e fixture (no row with a private) |

## Task 2: the compiler's D9, before any row can need it

**Files:** `mir/stamp.rs`, `translate.rs`, `wasm/mod.rs`, `build/ctors.rs`.

**Design (two spec deltas, both smaller than the spec's text).** The spec gives the inline
first stamp an `own_key_only` input that drops the keyless alternative, and the inline
restamp a key test that starts from false and compares the target's own key only
(`:603-604`). Read against the code:

- *First stamp.* `ctor_stamp_inline(thisv, layout, nfields, keep, exact)` already has that
  arm: `exact`, which `ctor.publish` uses (`lower/stamps.rs:12-108`: keyed only). So the
  builder emits `ctor.publish` instead of `ctor.stamp` for an own-key-only row. No lowering
  change. Consequence for the census: a private-last class counts `ctor.publish`, not
  `ctor.stamp`. Measured: such a class ends stamped with SLOTS (and TYPES where typed) in
  the AOT lane, and under `--pipeline baseline` through the runtime helper's own-key route
  (`id=5 SLOTS CLOSED`; no TYPES in that tier, for public classes either).
- *Restamp.* **No restamp is emitted to a target that has a private id** (`restamp_args`
  returns `None`, in both tiers, which share it). The spec's inline arm would admit only a
  word constructing with the target's own key; the spec itself finds that such a word
  exists only on the shared-constructor path, whose rows never hold a private (`:641-644`).
  Every reachable restamp to such a target is refused by D9 (`:635-649`), so emitting it
  buys nothing and costs a helper call on the slow path. The spec's JavaScript fixture for
  "the restamp must have run for this receiver" (`:1113`) has nothing to observe then; it
  is replaced by: no `restamp` to that target in the MIR (Task 3, `mir-lacks`), and the
  helper-level rows e and f of the matrix (Task 5), which the spec keeps "in any case".
  Open choice 1 costs the spec-literal alternative.
- *D10.* A row whose id has no early key has no exact arm. Step 2 reads what
  `ctor.publish` lowers to for such an id; if it is not "nothing", `ctor_stamp` returns
  early for `own_key_only && early_key(si.layout_id).is_none()`, with a test at id `0x0FFF`
  in the style of `early_key_inline_stamp` (`translate.rs:6457`).

- [ ] **Step 1: red.** Stub `pub fn own_key_only(_: &Names, _: &[NameId]) -> bool { false }`
      in `stamp.rs` and the field `own_key_only: bool` in `StampCtorIn` (`false` at every
      literal). Tests:

```rust
// stamp.rs tests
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
/// No restamp to an own-key-only target, with or without prefix keys.
#[test]
fn no_restamp_to_an_own_key_only_target() {
    let mut si = test_stamp_in(/* layout 5, two fields, prefix_keys [3] */);
    assert!(restamp_args(&si).is_some());
    si.own_key_only = true;
    assert!(restamp_args(&si).is_none());
    si.prefix_keys.clear();
    assert!(restamp_args(&si).is_none());
}
```

      plus, in `translate.rs` beside `early_key_inline_restamp` (`:6487`), the same check
      through `typed_restamp_args` for the MIR tier and through the baseline tier's caller,
      using the existing `lowered_restamp` helper: a module whose delegate target is
      own-key-only lowers **no** restamp call, and the same module with the flag off lowers
      one (the control). **Predicted red:** `own_key_only_is_a_row_with_a_private_id` fails
      at `own_key_only(&names, &[p])`; the two restamp tests fail at `is_none()`.
- [ ] **Step 2: implement.** `own_key_only` is
      `row.iter().any(|&n| names.is_private(n))`, with the doc comment of the prototype (why
      only the own key proves the opaque slots). `layout_env` sets
      `own_key_only: mir::stamp::own_key_only(&facts.names, fields)` at the one literal.
      `restamp_args` begins `if si.own_key_only || si.prefix_keys.len() > 4 { return None; }`.
      `ctor_stamp`:

```rust
let (nfields, keep) = (
    u32::try_from(si.fields.len()).unwrap(),
    crate::wasm::mir::stamp::typed_keep_bits(self.s.ctx, si),
);
// An own-key-only row (D9) takes the exact arm only: no keyless alternative.
let op = if si.own_key_only {
    Opcode::CtorPublish(si.layout_id, nfields, keep)
} else {
    Opcode::CtorStamp(si.layout_id, nfields, keep)
};
```

      Then the D10 reading above, and its test if a guard is needed.
- [ ] **Step 3:** green; fmt, clippy, tests. Nothing sets the flag yet: the strict gate of
      Task 1 still holds (run it: facts and MIR equal to Task 1's).
- [ ] Commit `feat: a row with a private id is stamped on its own key only (compiler)`.

**The twin test of spec `:593-594`** ("a unit test feeds both the same words") has no
compiler half to feed in this design: the compiler has no predicate over words, it selects
an existing arm. What ties the two sides: Task 5's C++ cases over words, and K's existing
lowering test of the exact arm. Spec delta 3.

**Mutants (predicted).**

| # | Mutant | Must fail |
|---|---|---|
| C1 | `own_key_only` uses `all` instead of `any` | `own_key_only_is_a_row_with_a_private_id` (`[a, p]`) |
| C2 | `restamp_args` ignores the flag | `no_restamp_to_an_own_key_only_target`, the lowering test, and Task 3's `mir-lacks` |
| C3 | call site: `layout_env` passes `false` | Task 3's `private-rows-facts.js` (`mir-has=ctor.publish` on the private-last class), Task 5's matrix is unaffected. Predicted to survive every Rust unit test: that is why Task 3 carries the directive |
| C4 | call site: `ctor_stamp` always emits `CtorStamp` | the same directive |

## Task 3: `expand_ctor_row`, the row producer

**Files:** `emit.rs`; new night test `private-rows-facts.js`.

**Rule (spec section 4, plus one condition).** A constructor's row gets its private defines
only in the simple shape: no `Deleg` event at all, every `WritePrivate` before the first
`DelegM`, **and at least one public name in the row** (the privates-only rule, below). Then
the row is the leading events (public writes and private defines, in order) followed by the
public expansion's remaining names. Otherwise the row is exactly `expand(top)`, today's.

```rust
/// A constructor's row: `expand(top)`, with the constructor's own leading
/// private defines in place where its shape is the simple one (no `Deleg`,
/// every `WritePrivate` before the first `DelegM`) and it has a public
/// field. Any other shape keeps the public row: its privates land where no
/// row predicts them and the add check clears SLOTS, as before private rows
/// existed. A constructor with no public field keeps no row: a row of
/// opaque slots only gives a reader nothing, and an object with a class
/// word pays more for each generic private define than one without.
fn expand_ctor_row(&mut self, top: ScriptId) -> Vec<NameId> {
    let public = self.expand(top);
    let events = self.events.get(&top).map_or(&[][..], Vec::as_slice);
    let lead = events.iter().position(|e| matches!(e, TEvent::DelegM(_))).unwrap_or(events.len());
    let is_private = |e: &TEvent| matches!(e, TEvent::WritePrivate(_));
    if public.is_empty()
        || !events[..lead].iter().any(is_private)
        || events[lead..].iter().any(is_private)
        || events.iter().any(|e| matches!(e, TEvent::Deleg(_)))
    {
        return public;
    }
    let mut out = LayoutRow::default();
    for ev in &events[..lead] {
        if let TEvent::Write(n) | TEvent::WritePrivate(n) = ev {
            out.push(*n);
        }
    }
    for n in public {
        out.push(n);
    }
    out.into_names()
}
```

The three constructor-row call sites in `collect_rows` (near `:788`, `:801`, `:809`) call
it; the shared-constructor path (`expander.expand(init_sid)`, near `:1438`) and
`heap.rs:785-794` do not change. **To check while implementing:** `LayoutRow::push`
deduplicates and caps at `LAY_CAP` (so a row of 16 with privates stays 16 and the public
tail is cut; the test below pins what is cut), and the `expand` memo is not poisoned by the
second read of `events`.

**The privates-only rule (new in revision 2, measured; spec delta 12, open choice 7).** The
spec gives `class P2 { #x = 0; #y = 1 }` the row `[P, Q]`. The prototype did, and P2's
construction went from 286.0 ns to 373.9 ns (+31%, six paired passes): with a row the
object has a class word, and each generic private define then costs about 125 ns against
about 80 ns on an object whose word is 0 (see Measurement). Slice 1 has no reader of an
opaque slot, so such a row buys nothing. With `public.is_empty()` returning the (empty)
public row, P2 has no row, as at the base: 291.7 ns against 280.5 ns in a second run of six
passes (the remaining 4% is the vouch's lookup on a word-0 object; open choice 8), and its
facts differ from the base by two `private_inits` lines only. `public` here is the whole
expansion, so a class whose only public names come from a two-phase delegate keeps its
private row.

- [ ] **Step 1: red (Rust).** Stub `expand_ctor_row` as `self.expand(top)`. Tests in
      `emit.rs`'s test module, on a hand-built `CtorRowExpander` (events per script; the
      helper builds one from `&[(ScriptId, Vec<TEvent>)]`), `P`, `Q` private ids, `a`, `b`,
      `c` names, `D` a delegate script whose events are `[Write(c)]`:

| Test | Events of the constructor | Expected row | Why |
|---|---|---|---|
| `private_first` | `WP(P), Write(a)` | `[P, a]` | |
| `private_last` | `Write(a), WP(P)` | `[a, P]` | |
| `interleaved` | `Write(a), WP(P), Write(b)` | `[a, P, b]` | event order is slot order |
| `privates_only` | `WP(P), WP(Q)` | `[]` (equal to `expand(top)`) | the privates-only rule |
| `private_then_delegate_public` | `WP(P), DelegM(D)` | `[P, c]` | `public` is the whole expansion |
| `two_phase_after` | `WP(P), Write(a), DelegM(D)` | `[P, a, c]` | the delegate's names follow |
| `private_after_delegm` | `Write(a), DelegM(D), WP(P)` | `[a, c]` | not the simple shape |
| `deleg_present` | `WP(P), Deleg(D), Write(a)` | `expand`'s row, no `P` | a resolved `Deleg` is spliced in both passes |
| `delegate_private_dropped` | `Write(a), DelegM(D2)`, `D2 = [WP(P), Write(c)]` | `[a, c]` | a delegate's private enters no row (spec `:245`) |
| `no_private_is_expand` | `Write(a), DelegM(D)` | equal to `expand(top)` | the public path is untouched |
| `cap` | 15 writes then `WP(P)`, `WP(Q)` | 16 entries: the 15 names and `P` | `LAY_CAP` |
| `repeat` | `WP(P), Write(a), Write(a)` | `[P, a]` | |

      **Predicted red:** `private_first`, `private_last`, `interleaved`,
      `two_phase_after`, `private_then_delegate_public` and `cap` fail (the stub returns
      the public row, e.g. `left: [a], right: [P, a]`); the other six pass on the stub and
      are the controls (`privates_only` is killed by its own mutant R8). Also `group_table_mask_at_private_is_empty`: extend 1a's `emitted_claims`
      set-up with `plan.group_tables` holding `([P, a], [PRIM_INT32, PRIM_INT32])` at the
      row's key and assert the emitted group table's mask at `P` is `Prims::EMPTY` and at
      `a` is `PRIM_INT32`. **Predicted red** (the copy near `:2949` is verbatim). Commit.
- [ ] **Step 2: red (night test).** `tests/jit-test/night/private-rows-facts.js`, directives
      `mir-has=ctor.publish` and `mir-lacks=restamp`. One class with the private last and a
      two-phase method, constructed in a loop, nothing else that could stamp:

```js
// |night-test| mir-has=ctor.publish
// |night-test| mir-lacks=restamp
// |night-test| mir-lacks=ctor.stamp
class L { x = 1; #last = 2; constructor() { this.init(); } init() { this.c = 3; }
          get last() { return this.#last; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new L(); s += o.x + o.c + o.last; }
assertEq(s, 300 * 6);
```

      **Predicted red at this commit:** `mir-lacks=restamp` and `mir-lacks=ctor.stamp` fail
      (today the row is `[x]`, stamped by `ctor.stamp`, with a delegate restamp to
      `[x, c]`). Measured on the prototype for the equivalent classes `L` and `D` of
      `tp.js`: `ctor.publish v22 0, 2, ...` and no restamp to the private-bearing target
      (`/home/user/nm-logs/1b-plan/tp.new.mir`). Whether `mir-has`/`mir-lacks` match a
      substring of the whole dump, including other functions of the file, is the runner's
      rule: keep the file to this one class so nothing else emits a stamp, and confirm the
      three directives on the green run.
- [ ] **Step 3: implement** `expand_ctor_row` and the three call sites. Group tables: at the
      copy in `emit_class_rows`, give a private id's position `Prims::EMPTY` by the same
      test that suppresses class-row claims (`:2919`), so the suppression has one owner.
      (Measured: the prototype, without this line, already emits `0x0` at every private
      position, because no heap cell is ever written under a private id:
      `group_tables 4 = a,%002317.4 / 0x1,0x0`. The line makes that a rule and not an
      accident; without it the new test stays red.)
- [ ] **Step 4:** Rust green; night test green in both lanes; fmt, clippy.
- [ ] **Step 5: the facts the producer changes, written down.** For the five programs in
      `/home/user/nm-logs/1b-plan/` (`priv`, `tp`, `apb`, `inner`, plus the two night
      tests), reproduce the planner's diffs with `build-p1b`'s tool against `build-prk`'s
      and attach them. Measured shapes (prototype): `ctor_layouts 20 = a,b` becomes
      `%00235.4,%00235.5,a,b`; `ctor_layout_masks` gains `0x0` at each private position;
      `ctor_nslots` counts the privates (2 to 4); `prop_sites`/`prop_slots`/`typed_sites` of
      public fields move by the number of privates before them; layout ids renumber when a
      class's row changes; a privates-only class gains two `private_inits` lines and
      nothing else (measured on P2; the facts files of revision 1 in that directory still
      show the row it had before the rule); `deleg_restamp_layouts`, `this_layouts`, `this_slots` and
      `group_tables` carry the private id in the prefix; a class whose constructor calls
      `helper.call(this)` (`F` in `apb.js`) and a derived class (`S`) keep today's rows and
      gain only `private_inits`. Measured in process as well: Priv's facts diff from
      `build-p1b` against `build-prk` equals the host tool's (`ctor_layouts
      %00234.4,%00234.5,a,b`, masks `0x0,0x0,0x1,0x1`, `ctor_nslots` 2 to 4, slots +2,
      `this_slots` with the private ids, two `private_inits`), and its MIR has
      `guard.ctor ... L0, 2 types`, two `init_field` and `publish_layout`
      (`/home/user/nm-logs/1b-plan/inproc/`).
- [ ] Commit `feat: a constructor's leading private defines enter its row`.

**Mutants (predicted).**

| # | Mutant | Must fail |
|---|---|---|
| R1 | drop the "no private after the first `DelegM`" condition | `private_after_delegm` |
| R2 | drop the `Deleg` condition | `deleg_present` |
| R3 | take `WritePrivate` from all events, not the leading ones | `private_after_delegm` |
| R4 | append the leading events after `public` | `private_first`, `interleaved` |
| R5 | `collect` passes `WritePrivate` through as a name | `delegate_private_dropped` |
| R6 | call site: one of the three sites calls `expand` (three mutants, one per site) | `private-rows-facts.js` for the site that builds the prefix row; **for the other two the killing fixture is not known**: run each, and where it survives, add the fixture that distinguishes the full row and the two-phase row (`tp.js` shapes `C` and `D`) to `private-rows-facts.js` before the task is done |
| R7 | group-table copy without the suppression | `group_table_mask_at_private_is_empty` |
| R8 | drop `public.is_empty()` | `privates_only` (`left: [P, Q], right: []`) |

## Task 4: `ctor_note_private_add`

**Files:** `build/ctors.rs`, `build/op_objects.rs`; new night test `private-ctor-hint.js`.

The builder's hint for `this` says "under construction for layout `K` with the first `n`
fields". The generic define is a runtime call; after it the hint must say `n + 1`, or the
next `guard.ctor` expects the wrong field set and exits on every construction. Measured on
the prototype: `guard.ctor v35 L0, 2 types` after two private defines (`priv.new.mir`),
`guard.ctor v22 L6, 1 types` for `[P, a]`, `guard.ctor ... L3, 2 types` between `P` and `b`
of `[a, P, b]` (`apb.new.mir`); and a class on the fallback (`F`) keeps
`guard.ctor ... L0, 0 types`.

**Open question 7 of 1a (a layout with an opaque slot cannot publish): answered, no code.**
`publish_layout`'s verifier counts the field set, and the opaque position enters the set
through the hint and `guard.ctor`, not through `init_field`. Measured: `[P, a]`, `[P, P, a,
b]` and `[a, P, b]` publish through `publish_layout`; a private-last row publishes through
the return stamp (`ctor.publish`). Measured at run time too: Priv executes `publish_layout`
once per construction with zero exits (census). The test that "publishes such a
layout" is `private-ctor-hint.js` below plus Task 6's census.

- [ ] **Step 1: red.** `tests/jit-test/night/private-ctor-hint.js`:

```js
// |night-test| mir-has=L0, 2 types
// |night-test| mir-has=publish_layout
class T { a = 0; #t = 1; b = 2; get t() { return this.#t; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new T(); s += o.a + o.b + o.t; }
assertEq(s, 900);
```

      **Predicted red at this commit:** `mir-has=L0, 2 types` fails (without the note the
      second guard reads `L0, 1 types`). The exact dump text (`L0`, the spacing) is taken
      from the first run; if the file's only layout is not `L0`, fix the directive to what
      one class gives and say so. A second file section is not possible (directives are per
      file), so the negative case is a second test file only if the mutant N3 below needs
      it.
- [ ] **Step 2: implement** (prototype, verbatim): in `op_objects.rs`, after the `InitElem`
      `js_void`, `if op == InitHiddenElem { self.ctor_note_private_add(pc); }`; in
      `ctors.rs` the function and the extracted `stamp_in_of`:

```rust
/// After the generic define at an `InitHiddenElem` site: the single owner
/// of "a generic private define advanced the predicted state". Where the
/// receiver, re-read after the op's fence, is a boxed object hinted as
/// under construction for layout `K` with exactly the first `i` fields,
/// and the site's private id (`private_inits`) is entry `i` of `K`'s row,
/// an opaque slot, the hint gains field `i`. A prediction only: the next
/// use guards it (`guard.ctor`).
pub(super) fn ctor_note_private_add(&mut self, pc: Pc) {
    let ctx = self.s.ctx;
    let Some(&name) = ctx.facts.private_inits.get(&self.site(pc)) else { return };
    let recv = self.top();
    let (Ty::Val(_), Some(&(key, n, t))) = (recv.ty, self.ctor_hint.get(&recv.v)) else {
        return;
    };
    let Some(i) = n.as_prefix() else { return };
    let Some(si) = stamp_in_of(ctx, key) else { return };
    // The row as ids (`ctor_layout` holds atoms and cannot tell one private
    // id from another), and the module's layout for the slot.
    let opaque = self.ctor_layout(key).is_some()
        && self.mm.layouts[&crate::ids::LayoutKey::new(key)].is_opaque(i as usize);
    if si.fields.get(i as usize) == Some(&name) && opaque {
        self.ctor_hint.insert(recv.v, (key, n.with(i), t));
    }
}
```

- [ ] **Step 3:** green in both lanes; fmt, clippy, tests.
- [ ] Commit `feat: the constructor hint advances past a generic private define`.

**Security note.** The hint is a prediction. The private id comes from the scanner's
reading of the bytecode, never from the run-time key; the next use is a `guard.ctor` on the
actual word, whose field bit the runtime sets only in D6. Nothing here trusts a guest value.

**Mutants (predicted).**

| # | Mutant | Must fail |
|---|---|---|
| N1 | call site removed from `op_objects.rs` | `private-ctor-hint.js` (`L0, 2 types`) |
| N2 | `n.with(i + 1)` | the same directive, or a builder assertion |
| N3 | drop `si.fields.get(i) == Some(&name)` (any private advances) | **predicted to survive `private-ctor-hint.js`.** Fixture to add if so: a class whose row has opaque entry `P` at position 0 and whose constructor is entered with a foreign private stamped first is not expressible; the reachable case is two private ids in one row in the other order than the events (not producible either). If no program distinguishes it, record N3 as an equivalent mutant with that reason and keep the condition: it is the statement of the invariant, and a later producer (slice 2) can break the equivalence |
| N4 | drop the `opaque` test | as N3; same disposition |

## Task 5: the runtime's D6 and D9

**Files:** `NightLayoutTable.h`, `NightRuntime.cpp`; `layout_table_test.cpp`,
`scripts/test-layout-table.py`; night tests `private-add-check.js`,
`private-stamp-matrix.js`. **Measured:** this C++ compiled as written and the fixtures
below ran on the prototype; the tables say what was seen.

**D9 (decision a).** `NightRowStampAllowed` keeps its place and its two callers and takes
the word:

```cpp
// Whether a stamp helper may publish row `layoutId` on an object whose
// class word is `word`. A row with an opaque entry: only a word that is
// constructing with that row's own early key (D9). Only under its own key
// was every add that kept SLOTS checked against this row, so nothing else
// proves what its opaque slots hold. A named row, or an id with no
// installed row: not this function's to refuse.
inline bool NightRowStampAllowed(const std::vector<std::vector<uint32_t>>& rows,
                                 uint32_t layoutId, uint32_t word) {
  if (layoutId >= rows.size() ||
      LayoutRowPrefixIsNamed(rows[layoutId].data(), rows[layoutId].size())) {
    return true;
  }
  uint32_t half = word >> 16;
  return (half & 0x8000) && ((half >> 2) & 0xfff) == layoutId + 1;
}
```

Both helpers pass `w0`. **Signature and storage (open question 2 of 1a):** the spec's
`(cx, layoutId, word)` with `hasOpaque` recorded at install (`:591-593`) is not taken: the
function stays pure over `rows` (so it stays unit-testable without an engine, which is how
1a tests it) and scans the row per call (at most 16 entries, on the helper path only: MIR's
stamps are inline). Spec delta 4. **D10:** an id at or above `0x0FFF` has no key; the
12-bit comparison with `layoutId + 1` is then false for every word (to check in the cases
below: `layoutId + 1 == 0x1000` against a 12-bit field never matches; a row id that wraps
to a small key is the D10 hazard and gets a case).

**D6.** After the own-row name search in `NightAddPropCheck` (`:7789-7795`), before
`bool clear;`:

```cpp
// A private name is predicted only by an opaque entry of the receiver's
// own row, at this slot (D6): occupancy, never identity. No name search
// matches one (LayoutRowKey), so an extension never predicts it.
if (id.isPrivateName() && slot < atoms.size() &&
    js::night::LayoutEntryIsOpaque(atoms[slot])) {
  pos = slot;
}
```

The existing code then does the rest: `clear = slot >= nfixed || slot != pos`, and under
the sentinel the field bit `pos` is set. The extension search is left as it is: it compares
keys and can never match a private one, so a private add past the own row of a stamped word
ends advance-ineligible as today (spec `:1112`). `slot < atoms.size()` is the bounds check
of spec section 7 ("`slot` from the engine hook: compared with `row.size()` before
indexing").

- [ ] **Step 1: red (C++ unit).** Change the declaration to three parameters with the stub
      body of 1a's refusal (ignore `word`), pass `w0` at both call sites, and replace the
      two cases:

```cpp
// On Installed(): row 0 [a] named, row 1 [P, a], row 2 [a, P, b], row 3 named.
static uint32_t Ctor(uint32_t key, uint32_t extra = 0) {
  return 0x80000000u | (key << 18) | extra;
}
void stamp_allowed_named_rows() {
  const auto rows = Installed();
  for (uint32_t w : {Ctor(0), Ctor(1), Ctor(4), 0x00020001u, 0u}) {
    CHECK(NightRowStampAllowed(rows, 0, w));
    CHECK(NightRowStampAllowed(rows, 3, w));
    CHECK(NightRowStampAllowed(rows, 4, w));  // no installed row
  }
  CHECK(NightRowStampAllowed({}, 0, Ctor(0)));
}
void stamp_opaque_row_own_key_only() {
  const auto rows = Installed();
  // Own key, with and without SLOTS, RANGES and field bits.
  CHECK(NightRowStampAllowed(rows, 1, Ctor(2)));
  CHECK(NightRowStampAllowed(rows, 1, Ctor(2, 0x40020003u)));
  CHECK(NightRowStampAllowed(rows, 2, Ctor(3)));
  // Keyless, a prefix's key, another row's key.
  CHECK(!NightRowStampAllowed(rows, 1, Ctor(0)));
  CHECK(!NightRowStampAllowed(rows, 2, Ctor(1)));
  CHECK(!NightRowStampAllowed(rows, 1, Ctor(3)));
  // Stamped words: the row's own id, a prefix's id, zero.
  CHECK(!NightRowStampAllowed(rows, 1, 0x00020002u));
  CHECK(!NightRowStampAllowed(rows, 2, 0x00020001u));
  CHECK(!NightRowStampAllowed(rows, 1, 0u));
  // The own key's bits without the sentinel.
  CHECK(!NightRowStampAllowed(rows, 1, 2u << 18));
}
void stamp_opaque_row_unrepresentable_key() {
  // A row at id 0x0FFF or above has no early key (D10): no word matches,
  // and a key that only equals the id modulo the field does not either.
  std::vector<std::vector<uint32_t>> rows(0x1002, std::vector<uint32_t>{0});
  rows[0x0FFF] = {kLayoutOpaque | 0, 0};
  rows[0x1001] = {kLayoutOpaque | 0, 0};
  CHECK(!NightRowStampAllowed(rows, 0x0FFF, Ctor(0)));
  CHECK(!NightRowStampAllowed(rows, 0x0FFF, Ctor(0xFFF)));
  CHECK(!NightRowStampAllowed(rows, 0x1001, Ctor(2)));
}
```

      `EXPECTED` goes from 104 to 105 (one case replaced, one added; measured: `105
      passed`). Fit `Installed()`'s real rows and `CtorWord` (the file's existing helper,
      `:653`) while writing; the prototype's cases, which compile, are in
      `proto-v2-with-tests.patch`, with `Allowed(0x1000, CtorWord(0))` (no installed opaque
      row) as the control of the last case. **Predicted red:** `stamp_opaque_row_own_key_only` fails at its first `CHECK` (the stub refuses
      every opaque row); `stamp_opaque_row_unrepresentable_key` passes on the stub and
      **must be shown red on mutant D3**. **The last case needs care:** with the code above,
      `Ctor(2)` against id `0x1001` compares `2 == 0x1002`: false, as wanted; and
      `Ctor(0xFFF)` against `0x0FFF` compares `0xFFF == 0x1000`: false. Both hold because
      the comparison is on the unmasked `layoutId + 1`. Measured: mutant D3 fails this
      case and nothing else. Commit red.
- [ ] **Step 2: red (night tests).** Two files, both `lane-marker=required`, AOT-lane
      assertions under `if (aot)` as in `test-hooks.js`, with its word helpers
      (`SENTINEL 0x80000000`, `SLOTS 0x20000`, `TYPES 0x10000`, `ADV 0x40000`,
      `key = (w >>> 18) & 0xfff`, `id = w & 0xffff`).

      `private-add-check.js` (D6). **Measured on the prototype** (fixtures
      `fx/words.js`, `fx/addcheck.js` and their goldens):

      | Case | Program | Observed, prototype | Base (red today) |
      |---|---|---|---|
      | own row, first | `class C { #p = 0; constructor(i) { w = nightClassWord(this); this.a = i; } }` | `w`: constructing, key of `C`, SLOTS, TYPES, field set `0b1` | SLOTS already clear |
      | own row, middle | `class T { a = 0; #t = 1; b = 2 }`, the finished object | stamped, SLOTS (TYPES where typed) | no SLOTS |
      | private past the own row of a stamped word | `o = new A(1)` stamped `[a]`, a third class installs `[a, P]`, `new S(o)` (a returning base and `class S extends B { #s = 0 }`) | SLOTS and TYPES kept, **advance-ineligible** | the same: a control that D6 did not widen; its mutant is D5 |
      | foreign private on a stamped `[P, a]` | `new S(o)` on a finished `C` | SLOTS and TYPES kept, **still eligible**, CLOSED cleared: slot 2 is at the bound, the fast path returns. The same with the extension `[P, a, b]` installed and `b` added first | control |
      | second define of the same private | `new S(o)` twice | `TypeError`, word as after the first | control |
      | array and function receivers | `new S([])`, `new S(function () {})` | no class word claims, field readable | control |

      Revision 1 predicted "advance-ineligible" for the foreign private with an extension
      installed. **Wrong:** the add lands at the extension bound, where the fast path
      returns before any search. Assert what is in the table.

      **In the MIR tier a probe after the constructor's last field sees a stamped word**
      (`publish_this` runs before `this` escapes), so the in-constructor rows above probe
      **before** the first public write. Under `--pipeline baseline` the words differ
      (stamped at the return through the helper, no TYPES): assert the constructing word
      only `if (aot)` and compare flags with a public twin of the same shape, not with
      constants.

      The "foreign private first" case of spec 6.4 (a foreign private lands where the own
      row has a public field) needs user code between allocation and the first inlined
      define, which the engine does not allow ("Finding" above). **Not expressible; say so
      in the test file's header**, and rely on the C++ reading: at a non-opaque entry `pos`
      stays unset and the name searches cannot match a private key.

      `private-stamp-matrix.js`: the six routes of 1a's plan, exactly its table, each with
      the word asserted before the hook call and the slot count checked. **Measured on the
      prototype, AOT lane: all six outcomes as the table says** (`fx/matrix.js`, golden
      `fx/out/`):

      | # | Helper | Target | Receiver before the call | Observed | Kind | How the receiver is made (measured) |
      |---|---|---|---|---|---|---|
      | a | stamp (4 args) | `[P, a]` | constructing, key 0, two properties (`80000000` after its adds) | word unchanged | negative | **a function constructor that has a row, reached through a polymorphic `new` site**: `function mk(K, i) { return new K(i) }` called with two different constructors gives the object `c0030000` (constructing, key 0); two adds from a probe at the top of the constructor leave `80000000`. A constructor with no row gives word 0, not a sentinel (revision 1 was wrong) |
      | b | stamp | `[P, a]` | constructing, key of `[P, a]`, set `0b11`, SLOTS | stamped `[P, a]`, SLOTS (`id=5 SLOTS`) | positive control | `class C { #p = 0; constructor(i) { probe(this); this.a = i } }`: the probe runs **before** `this.a`, adds `a` itself with `Object.defineProperty`, checks the word and calls the hook. A probe after `this.a` sees a stamped word in the MIR tier, for a private-last class too (revision 1's fallback was wrong) |
      | c | restamp (8 args, prefixes 0) | `[P, a]` | as a | unchanged | negative | as a |
      | d | restamp | `[P, a]` | as b | stamped `[P, a]` | positive control | as b |
      | e | restamp, prefix argument id + 1 of `[a]` | `[a, P, b]` | constructing, key of `[a]`, three slots covered | unchanged | negative | a probe at the top of `A`'s constructor, before `this.a = 0`, defines `a`, `c`, `d` (kept through `A`'s two-phase extension `[a, c, d]`) |
      | f | restamp, same prefix argument | `[a, P, b]` | stamped `[a]`, advance-eligible, three slots covered | unchanged | negative | `new A(false)`, then `c` and `d` |

      Controls on the same routes with a **named** target, on sibling objects, all
      observed to stamp: for a and c a two-field named row (`[c2, a2]` of a plain class);
      for e and f `[a, c, d]`. Rows are identified as in `test-hooks.js`
      (`id(nightClassWord(sample)) - 1`), and the fixture asserts that `nightTestStamp`
      accepts `[a]` as a proper prefix of `[a, P, b]`. `nightTestLane` needs
      `NIGHT_TEST_LANE` in the environment (the runner sets it; a hand run must).

      **The keyless receiver exists only in the default MIR pipeline.** Under
      `--pipeline baseline` the same object has word 0, so rows a and c have no receiver
      there. The fixture asserts the precondition (`constructing(w) && key(w) === 0`) and
      runs a and c only when it holds; **in the strict AOT tier it fails if it does not
      hold** (decide by `nightTestLane()` and a pipeline marker the runner exposes; if the
      file cannot tell the baseline pipeline from MIR, split a and c into a second file
      that the baseline tier skips by directive, and say so). Rows b, d, e, f hold in the
      baseline tier as written.
      **Red today:** b and d (1a's blanket refusal; measured as mutant D4). a, c, e, f pass
      today and are killed only by their mutants.
- [ ] **Step 3: implement** D9 (header, two call sites, the comments) and D6.
- [ ] **Step 4:** `python3 scripts/test-layout-table.py` (105); the two night tests in both
      lanes; all night tests; fmt, clippy.
- [ ] Commit `feat: private adds at an own-row opaque slot keep SLOTS; opaque rows stamp on their own key`.

**Mutants (measured on the prototype; run each again in `build-p1b` on the branch).**

| # | Mutant | Killed by (measured) |
|---|---|---|
| D1 | `NightRowStampAllowed` returns true for every row | C++ (2 cases fail); matrix a, c, e, f |
| D2 | the predicate omits the sentinel test | **C++ only** ("own key's bits without the sentinel"); the matrix is unchanged. Revision 1 predicted matrix f as well: wrong, a stamped `[a]` word's key field is 0 and never equals the target's key. No JavaScript receiver has a row's key bits without the sentinel, so the unit case is the test |
| D3 | the key comparison masks `layoutId + 1` to 12 bits | C++ `stamp_opaque_row_unrepresentable_key` only |
| D4 | 1a's blanket refusal kept (the stub) | C++ own-key case; matrix b, d |
| D4a | call site: `night_runtime_ctor_stamp` does not ask | matrix a, and only a |
| D4b | call site: `night_runtime_ctor_restamp` does not ask | matrix c, e, f |
| D4c | call site: the helpers pass `0` instead of `w0` | matrix b, d |
| D5 | D6 also accepts "some extension row has an opaque entry at this slot" (the spec's control, `:1112`) | `private-add-check.js`, "past the own row of a stamped word": the object stays eligible |
| D6m | D6 sets `pos` for any private add inside the row (drops the opaque test) | **survives**, as predicted (not expressible from JavaScript, see "foreign private first"). The condition is the security check and stays |
| D7 | D6 removed | words, matrix b and d, add check, readers: all change |

## Task 6: the vouched define

**Files:** `NightRuntime.cpp` (`night_runtime_init_elem`); night tests `private-vouch.js`,
`private-ctor-path.js`.

- [ ] **Step 1 (the spec's first task): confirm the engine entry point.** What the planner
      read, to be re-read against the pinned engine's sources (`yurt-firefox` at the pin,
      tag `engine-v161.0-5`), not trusted:
      `JS_DefinePropertyById(cx, obj, id, value, attrs)` reaches `NativeDefineProperty`
      (`js/src/vm/NativeObject.cpp`) for a native object without a `defineProperty` object
      op. There: the `ArrayObject`, `TypedArrayObject` and `ArgumentsObject` branches do not
      apply to a `PlainObject`; `NativeLookupOwnProperty<CanGC>` can call a class resolve
      hook (a `PlainObject` has none); not found, it calls
      `AddOrChangeProperty<IsAddOrChange::Add>`, which adds the property and calls
      `CallAddPropertyHook`: the class `addProperty` op (none on a `PlainObject`) and
      wrapper preservation. The tier's own hooks on this path are `shapeForAdd` and
      `propertyAdded` (patches 0009/0010, `js/src/vm/Shape.cpp`), which run no JS. Note
      also: the engine lets a private name be added to a **non-extensible** object (the
      extensibility test there excepts private names); the vouch does not cover that case
      (condition 3 below), so it drops TYPES as today.
      **If the pinned source shows a callback on this path, do not vouch: stop and report**
      (spec `:716-719`: the design comes back).
- [ ] **Step 2: red.** `private-vouch.js`, AOT-lane assertions. **Measured on the
      prototype** (`fx/vouch.js`, `fx/words.js`):

      | Case | Program | Observed | Base, or without the vouch (mutant V1) |
      |---|---|---|---|
      | plain add | `class C { #p = 0; constructor(i) { w = nightClassWord(this); this.a = i; } }`, `a` typed | constructing, TYPES set after the define | TYPES clear |
      | private define on a finished typed object | `class S extends B { #s = 0 }` over a stamped typed `[a]` object (`B` returns its argument) | TYPES kept | TYPES clear |
      | **public computed define is not vouched** (the V2 fixture) | `var kname = "c"; class S2 extends B { [kname] = "str" }` over a typed `[a]` object: the field is defined through the same helper with a string key | **TYPES cleared** | the same: a control. Mutant V2 keeps TYPES here |
      | redefinition | a second define of the same private throws `TypeError` before the helper's define | no case | |
      | non-extensible | **dropped:** `Object.preventExtensions(o)` zeroes the class word, so there is no TYPES to watch (measured) | | |
      | non-plain receiver | the same with `o` an array or a function: no crash, field readable | as expected | control |

      `private-ctor-path.js`: the end-to-end acceptance, checked by the census in
      Verification, and here by the word: `class Priv { #x = 0; #y = 1; constructor(a, b)
      { this.a = a; this.b = b; } }`; after 300 constructions in the AOT lane the last
      object is stamped (not constructing), `id` nonzero and equal for two instances, and
      **its flags equal those of the public twin `Pub`** (measured: `000b0002`, id 2,
      SLOTS, TYPES, CLOSED; base `00000002`). The same for a private-last class and for
      `[a, P, b]`. A privates-only class has word 0 before and after (the privates-only
      rule): assert that, as the test of the rule end to end. Comparing with the twin, not
      with constants, keeps the file true under `--pipeline baseline`, where neither class
      has TYPES.
      **Red today** (and until this task): SLOTS clear (before Task 5), TYPES clear (before
      this task; measured as mutant V1). If the object is stamped with TYPES before this
      task's change, the vouch is not what keeps it: stop and find out why.
- [ ] **Step 3: implement**, before the final define of `night_runtime_init_elem`:

```cpp
// A private field's define that adds a new data property to an extensible
// plain object runs no JS (no proxy trap, no resolve or addProperty hook,
// nothing to redefine), so it keeps TYPES (AutoVouchedStore). Where the
// property lands is the add check's business (NightAddPropCheck).
bool vouched = id.isPrivateName() && o->is<js::PlainObject>() &&
               o->as<js::NativeObject>().isExtensible() &&
               o->as<js::NativeObject>().lookupPure(id).isNothing();
AutoVouchedStore vouch(vouched);
return JS_DefinePropertyById(cx, o, id, v, InitAttrFlags(attrs));
```

      The key is tested on the actual value (`id` comes from the guest's operand through
      `JS_ValueToId`), never on the scanner's prediction (spec section 7). The spec's
      nesting assertion in `AutoVouchedStore` (`:719-721`, a test-build diagnostic) is one
      `MOZ_ASSERT` that the mask is the default when a vouch goes up; add it only if the
      existing vouch sites are never nested (check `:3476-3484` and `DefineKeepsTypes`'s
      users first; if they can nest, leave it out and say so).
- [ ] **Step 4:** both night tests in both lanes; all night tests; fmt, clippy.
- [ ] Commit `feat: a private field's plain add keeps TYPES`.

**Mutants (measured on the prototype).**

| # | Mutant | Result |
|---|---|---|
| V1 | vouch removed | killed: TYPES lost in every word fixture (ctor path, matrix, add check, readers, vouch). Timing without it: Priv about 740 ns, worse than the base's 683, so the vouch is also what makes the row pay |
| V2 | drop `isPrivateName()` | killed by the "public computed define" case above, and by nothing else. This is the dangerous direction; the case is required |
| V3 | drop `isExtensible()` | **survives**: a non-extensible object has no class word to lose. The condition stays: it is the statement of what the engine path was read for (Step 1) |
| V4 | drop the `lookupPure` condition | **survives**, as predicted (a second define throws before the helper). Stays for the same reason; open choice 8 touches its cost |

## Task 7: reader fixtures and the per-loop mutants (tests only)

**File:** `tests/jit-test/night/private-readers.js`. This task carries items 3 and 4 of
"What 1b must add" of 1a's plan. Two of its four fixtures cannot be built; this section says
which and why.

**The alias.** An opaque entry is `0x8000_0000 | k`, `k` the dense index of the private id
in the module's layout table (`serialize_layout_table`, `wasm/mod.rs:199-212`). The mutant
"this loop reads `ids[entry & 0x7FFF_FFFF]`" makes the entry mean the property named by
atom `k`. The fixture needs that name as a public property, different from every name of
the rows involved. How the executing agent finds it: atoms are interned in serialization
order; determine atom `k` for the fixture's module by a scratch-only print (never
committed) or an existing dump, then arrange the program so that atom `k` is a name the
test owns. **The proof that the alias is right is that the mutant goes red**; a fixture
whose mutant survives is not done. **Measured for the prototype's fixture
(`fx/readers.js`):** its only private id has `k = 0`, and atom 0 of the module is
`nightTestLane`, the first name the root script references, so the alias property is named
`nightTestLane` (found with a scratch-only print in `BuildAtomIds`, not to be committed).
The committed file must begin the same way (`nightTestLane()` first) and re-prove the alias
by L1 and L2 going red. Known weakness, to record in the file's header: a later
change of the atom order can silently stop the fixture from killing its mutant (follow-up
3).

**Extension loops: two fixtures (measured on the prototype; 1a's design with a concrete
program).** Classes:
`A { constructor(f) { this.a = 0; if (f) this.fill(); } fill() { this.c = 1; this.d = 2; } }`
(rows `[a]`, `[a, c, d]`, at least three fixed slots) and `T { a = 0; #t = 1; b = 2 }` (row
`[a, P, b]`). Asserted first: `o = new A(false)` is stamped `[a]`, SLOTS, eligible; `[a]`
is accepted by `nightTestStamp` as a proper prefix of `T`'s row (so both rows are installed
and related).

- *Slot table, extension loop.* On `o`: `Object.defineProperty(o, "b", plain descriptor)`
  first (the table places `b` at slot 2 and leaves slot 1 empty: assert SLOTS and
  eligibility kept, which is the add check finding `b` at slot 2 in `[a, P, b]`). Then the
  alias the same way. Correct code: no pair for it, the engine appends at the span (slot 3,
  at the extension bound: the add check's fast path returns, the word is unchanged,
  **eligible**). Mutant: pair (alias, 1), placed in the hole, inside the bound, matches no
  row: **advance-ineligible**. Observation (iii) of 1a; no new hook.
- *Add check, extension search.* On a sibling `o2 = new A(false)` (span 1): define the
  alias; it lands at slot 1. Correct: the search does not match the opaque entry:
  ineligible. Mutant: matched at position 1: stays eligible. Positive control that the
  search runs for this receiver: a third sibling gets `c` and stays eligible.

Observed with correct code: after `b` the word is unchanged and eligible; after the alias,
SLOTS and eligible, keys `a, b, nightTestLane`; the add-check alias at slot 1 gives SLOTS
with advance-ineligible; the control `c` stays eligible, and a name no row predicts (`zz`)
goes ineligible.

**Own-row loops: not buildable, and why (the reason is derived; the survival of both
mutants is measured).** Both own-row fixtures of 1a need a receiver that carries a row's key or stamp with
SLOTS while one of that row's opaque slots is **empty** (slot table: a hole to place the
alias in) or while a public property can still land **at** an opaque position (add check).
Under this PR's producer that state does not occur: an opaque entry comes only from an
inlined define of the constructor itself; the engine inlines either all of a class's fields
or none, and the inlined defines run in row order before any user code (Parser.cpp, the
`hasOnlyInlinableFields` rule); a stamped object of the row has every opaque slot filled;
and D9 lets no other word take the row. On every state that can occur the two own-row
mutants behave like the correct code: an own-row pair (alias, i) points at an occupied slot
(the placement is refused or equals the append), and an own-row match of the alias gives
`slot != pos`, which clears as the unmatched path does. So:

- the plan does **not** add the two own-row fixtures and does **not** claim the two own-row
  mutants are killed. They are recorded as *equivalent under 1b's producer*, with this
  reason. The executing agent runs both mutants against the whole night suite anyway and
  reports the result; a mutant that goes red anywhere disproves this paragraph and is
  reported.
- What still protects the own-row loops: `LayoutRowKey` is the one accessor (1a), and the
  two own-row loops and the two extension loops call it the same way.
- Open choice 4 offers the engine-free extraction (1a's open choice 2) if the user wants
  the loops unit-tested regardless.

**Prefill (item 2 of 1a's list).** A `[P, a]` program must never ask the runtime for the
crossing prefill: `private-ctor-path.js` gains nothing here; add to `private-readers.js`'s
directives a `mir-lacks` on the prefill mnemonic for a file section whose only class is
`[P, a]` with a named prefill candidate (take the mnemonic from `ctor_prefill`'s emission,
`ctors.rs:478-504`), or a second small file if directives collide. The runtime's side stays
1a's `NightPrefillRow` cases.

- [ ] Write the file; run in both lanes (green).
- [ ] Run the four mutants, one build each, and record which fixture killed which:

| # | Mutant (`ids[entry & 0x7FFF_FFFF]` instead of `LayoutRowKey`) | Measured on the prototype |
|---|---|---|
| L1 | slot table, extension loop | killed by "slot table, extension loop" only (the alias is placed at slot 1: advance-ineligible) |
| L2 | add check, extension search | killed by "add check, extension search" only (the alias stays eligible) |
| L3 | slot table, own-row loop | **survives** the fixtures and the whole night suite (148 passed in strict AOT and in the baseline tier): consistent with "equivalent" |
| L4 | add check, own-row search | **survives**, the same two runs |

      An own-row fixture going red for an extension mutant, or the reverse, does not count
      (1a's rule).
- [ ] Commit `test: opaque entries in the extension loops of the slot table and the add check`.

## Verification (maps to AGENTS.md "Verification")

Run at the head, in `build-p1b`, with `build-prk` as the base. State for each line what it
would print if the claim were false (org.md "Done means verified"), and read executed and
passed totals, not exit codes alone.

1. `cargo fmt --all -- --check`; `cargo check --workspace --locked`;
   `cargo test --workspace --locked` (base totals from Task 0, plus this plan's tests:
   about 3 in `scan.rs`, 2 in `stamp.rs`, 2 in `translate.rs`, 13 in `emit.rs`; report the
   exact new totals); `cargo clippy --workspace --all-targets --locked -- -D warnings`.
2. `python3 scripts/test-layout-table.py`: 105 cases.
3. `python3 scripts/test-build-level.py` and the other build-level scripts 1a ran; the
   script discovery (`python3 -m unittest discover -s scripts/tests`): the base's result on
   this machine is 234 tests, 22 failures from the `rm` guard; the same 22 and no other.
4. **Night tests, all four tiers** (1a's plan, `:3300-3308`; `B` is the build):

   ```sh
   NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage scripts/run-night-tests.sh "$B"
   NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B"
   NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline baseline --strict-coverage" scripts/run-night-tests.sh "$B"
   NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline mir --mir-stress 3 --strict-coverage" scripts/run-night-tests.sh "$B"
   ```

   Each prints `night tests: N passed, 0 failed`. Base: 148. Measured on the prototype:
   148 passed, 0 failed in all four (the last two before the privates-only rule; the AOT
   lane takes about 1m40s); head: 148 plus the seven new files in every tier, zero failed. **The baseline tier matters here more than in 1a:** in it the
   first stamp is the runtime helper, so D9's own-key route (matrix b) is what stamps every
   private-row object (measured: `id=5 SLOTS CLOSED`, no TYPES in that tier for any
   class). Matrix rows a and c have no keyless receiver there (Task 5). `--strict-coverage` may reject a new file whose
   functions do not all compile; fix the file, not the option.
5. **Full jit-tests, both lanes** (`scripts/run-jit-tests.sh "$R/testsrc" "$B" --
   --format=automation`, and with `NIGHT_INPROCESS_OFF=1`; `R` is the engine release directory `build-prk` was configured with: read `SPIDERMONKEY_DIST` in `/home/user/nm-engine/build-prk/CMakeCache.txt`;
   count `^TEST-PASS` and `^TEST-UNEXPECTED` lines and read the runner's summary): base
   totals from a run of `build-prk` in the same session (1a's record on its own build:
   14297 AOT, 14453 interpreter; about 45 and 5 minutes); the same executed totals, zero
   unexpected. A lane whose executed total is lower than the base's fails even with exit 0. Private
   fields are common in the engine's own tests (`class/fields-*`, `fields/private-*`): any
   new failure there is this PR's until shown otherwise.
6. **Strict no-change gate, pref forced off.** The script exists and was run:
   `/home/user/nm-logs/1b-plan/nochange-1b.sh` (1a's `nochange.sh` with a mode argument;
   `off` adds `--setpref=experimental.inline_simple_field_initializers=false` to both
   builds' invocations for every night test that does not set the pref itself). Required:
   for every test, equal facts **except added `private_inits` lines**, and byte-equal
   `--dump-mir` text and output. **Measured, `build-prk` against the prototype:** status 0,
   `148 programs (want 148), 148 equal, 0 failed, 5074 MIR functions compared, pref forced
   off for 146, 2 private_inits lines` (`gate-off.log`; the two lines are in
   `mir-misc-ops.js` and `mir-rare-ops.js`). **Shown red:** on mutant S5 it exits 1 naming
   both files. Copy the script into the PR's evidence, rerun it at the head, and show it
   red once more on a hand-made row change. If it were false it would print `FAIL
   night/<name>` with the differing table and a nonzero status; a count other than 148 is
   a failure too. If a pref-off program's rows or MIR differ, that is a failure to explain
   or remove (spec `:272-275`).
7. **Facts-change-expected gate, default pref.** The same script without the pref. Expected:
   differences only in programs that have a base class with inlinable private fields, and
   only of the kinds listed in Task 3 Step 5. In the night suite at the base that is no
   existing test, so the gate at the default is as strict as gate 6 for the 148 old tests.
   **Measured** (`nochange-1b.sh default`, `gate-default.log`): status 0, 148 equal, 5071
   MIR functions compared, 2 `private_inits` lines, the same two files. The new tests have
   no base to compare with. Then the corpus the spec names
   (`:292-294`, the benchmark corpora): run `tools/diff-facts.py` before/after and **list
   every changed program in the PR description** with the kind of change.
8. **Snapshot round trip.** `scripts/snapshot-roundtrip.sh` with `build-p1b` (on this
   machine the `rm` guard may stop it as it stops its unit tests; then say so and rely on
   the hosted check, do not work around the guard). In addition, by hand, the host-tool
   path the planner used: compile `tests/fixtures/snapshot-roundtrip/main.js` with
   `--keep-snapshot` and `--dump-facts`, and check that the facts hold a row with a private
   id for `Box` (`ctor_layouts ... = %0023...,%0023...,k`), that the produced module runs
   with the fixture's expected output, and that the tool stamped no heap object with that
   row (1a's `private_rows_are_never_stamped` is the unit test; this is the end-to-end
   reading). What it would look like if false: `box` carrying a stamp of the private row,
   visible as a different `nightClassWord` only in a hooks build, so here the evidence is
   the output and the unit test; say that plainly.
9. **Mutants.** Every table above, per sample: the tests that failed and the first
   diagnostic. Survivors listed with their disposition: D6m, V3, V4, L3, L4 survived on
   the prototype (measured); N3 and N4 are predicted survivors; any other survivor is a
   finding.

### Measurement (decision b; reported apart from everything above)

Not a gate. The step0-r2 harness is copied in `/home/user/nm-logs/1b-step0/` (`gen.sh`,
`analyze.py`, `extract.py`, and `time2.sh`, which runs both builds in the same passes: same
programs E, Q, P2, Pub, Priv, PubSum, PrivSum, warm-up 5 x 20000, 7 reps, N 2,000,000,
rotated order). Rerun it at the head with `B` pointing at the rebuilt `build-p1b`, at least
six paired passes; record `/proc/loadavg` and rerun any pass disturbed by another job.

Report, in a section of the PR description titled as a measurement, not as verification:
the table below re-measured at the head, Priv/Pub and PrivSum/PubSum before and after with
the range over passes, and the census.

**First measurement, on the prototype (2026-12-12; six paired passes, median of bests, ns
per construction; `timing-prk.log`, `timing-p1b.log`, `analysis-*.log`, `timing-final.log`):**

| Program | base `build-prk` | prototype | |
|---|---|---|---|
| Pub | 135.2 | 133.9 | |
| Priv | 682.7 | 411.9 | -40% |
| **Priv/Pub** | **5.05x** | **3.08x** | |
| PubSum | 139.7 | 136.9 | |
| PrivSum | 820.2 | 515.7 | -37% |
| **PrivSum/PubSum** | **5.87x** | **3.77x** | |
| Q (two public fields) | 122.8 | 123.1 | |
| E (empty) | 112.0 | 106.8 | |
| P2 (privates only), given a row | 286.0 | 373.9 | +31%: the reason for the privates-only rule |
| P2 with the rule (second run) | 280.5 | 291.7 | +4% |

Second run, on the final prototype: Priv 680.4 to 411.6, Pub 136.2 to 131.9; Priv/Pub per
pass 2.64 to 3.14.

**The derived expectation (2.14x to 2.30x) was wrong.** It took the cost of two generic
private defines from Step 0's P2 - Q (about 160 ns). P2 at the base has no row, so its
objects have class word 0. On an object with a nonzero class word a generic private define
costs about 125 ns, not about 80: P2 - Q is 250 ns with a row and 163 without. This PR's own
runtime code is not where that goes: removing the vouch's lookup (V4) or D6 (D7) moves a
define by about 5 ns each. The rest is in the engine's add path for an object that carries
a class word; **it was not profiled** (follow-up 7). Consequence for the decision on slices
2 and 3: about 280 ns of Priv's 412 are the two generic defines, so slice 2 (the inline
define) is where the remaining factor is, and the number to beat is 3.08x, not 2.2x.

**Census, on the prototype** (`--mir-exit-census --block-census`, `tools/census-check.py`;
`census-check.log`): Priv: `690 exit sites, 0 taken (0 allowed)` with **no** `--allow-exit`
(the base needs `--allow-exit 48:48` and fails without it, "taken 14100000 times");
`publish_layout` 14,100,000, `init_field` 28,200,000, `js.rt.checkprivatefield` 28,200,000,
equal to the constructions and twice them. PrivSum: 0 taken exits with no allowance (the
base needs `--allow-exit 48:48 --allow-exit 45:0`); `publish_layout` 14,100,000.
(`js.rt.initelem` reads 28,200,007: 7 from the harness, as at the base.) The stamp op to
count is `publish_layout` for Priv (public fields last) and `ctor.publish` for a
private-last class. Repeat at the head. If the constructor still exits, 1b has not done its
job, whatever the timing says: that is a correctness-of-purpose failure to report before
anything else.

The user decides slices 2 and 3 from the head's numbers.

## Estimates

Method: the final prototype's `git diff --numstat` against `3681f78` for production files
(`proto-v2.patch`, all of it compiled and run), plus the lines this plan adds that the
prototype did not have.

| Area | Added | Removed | Source |
|---|---|---|---|
| `scan.rs` | 61 (+ about 6) | 9 | prototype (+ `Admit`) |
| `facts.rs`, `dump.rs` | 10 | 0 | prototype |
| `emit.rs` | 43 (+ about 4) | 5 | prototype, with the privates-only rule (+ the group-table suppression) |
| `build/ctors.rs`, `op_objects.rs` | 51 | 10 | prototype |
| `mir/stamp.rs`, `wasm/mod.rs`, `translate.rs` (field) | 20 | 2 | prototype (+ about 3 if the D10 guard is needed) |
| `NightLayoutTable.h`, `NightRuntime.cpp` | 33 | 10 | prototype, compiled (the scratch debug print not counted) |
| **Production total** | **about 230** | **about 36** | of the added lines roughly 150 are code, the rest comments |
| Tests: Rust | about 260 | | planned |
| Tests: C++ | about 45 | 14 | planned |
| Tests: night tests (7 files) | about 420 | | planned |

**Against the spec:** 185-245 production lines, 6 tasks. Planned: about 230 added, 7 tasks
(revision 2 changed the total by one condition and one unit-test row).
Inside the line estimate; **one task over the spec's count** (Task 7 is tests only, split
off so that the fixtures that need all six pieces have one place), at org.md's limit of 7
and not over it. Not near the 2x flag (490 lines). The test-to-code ratio is high (about
3:1) because the behavioural surface is the class word under six stamp routes and the add
check; each fixture has a named mutant.

## Spec deltas (none is silently adopted)

1. **The pref is on by default in the pinned engine** ("Finding"). The spec's pref-off
   guarantees hold under an explicit `--setpref=...=false` only; default programs change.
   The spec text (`:268-275`, `:292-294`) should be updated in its own change.
2. **Compiler D9, restamp:** no restamp is emitted to a target with a private id; the spec
   has an own-key-only inline arm (`:604`). Same observable result on every reachable path
   by the spec's own analysis (`:635-649`); the JavaScript fixture of `:1113` that needs a
   restamp to run is replaced (Task 2). Open choice 1.
3. **Compiler D9, first stamp:** `ctor.publish` (the existing exact arm) and not a new
   input to the inline stamp (`:603`); the "twin unit test fed the same words" (`:593-594`)
   has no compiler half. Open choice 2.
4. **Runtime predicate:** `NightRowStampAllowed(rows, layoutId, word)`, pure, per-call scan;
   the spec has `(cx, layoutId, word)` and `hasOpaque` at install (`:591-593`).
5. **Scanner operand rule:** only the define's `CheckPrivateField` keeps its operands
   (Task 1). The spec anticipated the problem (`:272-275`) and not the rule.
6. **`private_inits` appears in pref-off facts** for initializer functions; the strict gate
   excepts that one table.
7. **D6 leaves the extension search running** for a private key (it cannot match); the
   spec's wording reads as if it were skipped. No behavioural difference.
8. **Reader fixtures:** two of 1a's four per-loop fixtures (own-row) are not buildable
   under this producer; their mutants are recorded as equivalent, not killed (Task 7).
   Likewise the spec's "foreign private lands on a public slot" case (6.4) and mutants N3,
   N4, D6, V4.
9. **Open question 7 of 1a** needs no code: an opaque slot counts as initialized through
   the hint and `guard.ctor` (measured).
10. **Seven tasks**, the spec has six.
11. **Measured, no longer derived:** the runtime half (revision 2). What is still unrun is
    listed under "What was measured".
12. **A privates-only constructor gets no row** (Task 3). The spec gives it `[P, Q]`.
    Measured reason: +31% construction time with the row, nothing gained in slice 1. Open
    choice 7.
13. **The spec's Step 0 arithmetic underestimates slice 1's remaining cost**: a generic
    private define is dearer on an object with a class word (Measurement). Slice 1 gives
    3.08x, not about 2.2x. Nothing in 1b's design changes; the slices 2/3 decision does.
14. **Two fixtures of the spec are replaced or dropped on measurement:** the non-extensible
    vouch case (no word to observe), and the matrix's keyless receiver, which exists only
    in the MIR pipeline (Task 5).

## What of 1a's hand-over is carried where

| 1a item | Here |
|---|---|
| "What 1b must add" 1: the six-route stamp matrix, negative and positive, word and slot preconditions, named controls | Task 5, `private-stamp-matrix.js`, mutants D1 to D4c |
| 2: prefill | Task 7 (`mir-lacks`), runtime side stays 1a's cases |
| 3: slot table, two fixtures, fixed add order, stated observation | Task 7: extension fixture with observation (iii); own-row **not buildable**, reason given |
| 4: add check, two fixtures | Task 7: extension fixture with its positive control; own-row **not buildable**, reason given |
| four per-loop mutants | Task 7 table L1 to L4: two killed, two survive as equivalent (measured on the prototype) |
| Open question 1 | the three rows above |
| 2: signature and storage of `NightRowStampAllowed` | Task 5, spec delta 4 |
| 3: `stamp::own_key_only`, twin test | Task 2, spec delta 3 |
| 4: group and region tables, no mask at an opaque position | Task 3 (`group_table_mask_at_private_is_empty`, mutant R7). Region tables: the executing agent greps for a second table built from row masks (`rg "region_tables|group_tables" compiler/src`: at `3681f78` only `group_tables` exists, in `facts.rs:451`, `emit.rs`, `dump.rs`, `viz.rs`, `wasm/mod.rs:1558`); if there is none, say so in the PR |
| 5: Step 0 rerun and the user's decision | "Step 0 and the user's decision" and "Measurement" |
| 6: `emit.rs:1048` | not done, reason in Non-goals (#88 stays open) |
| 7: a layout with an opaque slot cannot publish | Task 4, answered by measurement, no code |

## Open choices for the user

1. **Restamp to a target with a private id: emit none (planned), or the spec's own-key
   inline arm.** The alternative costs about 15 lines in `lower/stamps.rs` and the runtime
   helper call on its slow path, restores the spec's large JavaScript fixture (`:1113`),
   and changes no reachable outcome. Recommended: none.
2. **First stamp through `ctor.publish` (planned), or an `own_key_only` input to
   `ctor.stamp`'s lowering.** The planned form adds no lowering code; the census names
   `ctor.publish` for private-last classes.
3. **`hasOpaque` at install (spec) or the per-call scan (planned).**
4. **Own-row reader loops:** accept "equivalent under this producer" (planned), or move the
   slot-table build and the two searches into engine-free templates for a unit test (about
   30 lines moved in `NightRuntime.cpp`, 1a's open choice 2). It matters more once slice 2
   adds a second producer.
5. **The spec's pref text is stale** (delta 1). Update the spec in a separate doc change,
   or leave the plan's "Finding" as the record?
6. **A slot-reporting test hook** (1a's observation (i)) is not added. If observation (iii)
   cannot be made red at execution, the fallback is that hook (test-lane shell only); the
   executing agent reports before adding it. (Revision 2: observation (iii) was made red,
   L1 and L2; the hook is not needed.)
7. **Privates-only classes keep no row (planned, delta 12), or get `[P, Q]` as the spec
   says.** With the row: 286 to 374 ns per construction and no reader that benefits. If
   slice 2 later inlines the define, the row becomes useful and the condition is one line
   to remove, with the measurement repeated.
8. **Vouch only when the word has TYPES.** The vouch's `lookupPure` runs for every private
   define, also on objects with no class word, where there is nothing to keep (P2: +11 ns,
   4%). Testing the word's TYPES bit first would skip it. Not measured, not planned: it
   adds a fifth condition to the security-relevant test for about 5 ns per define. Say if
   wanted.

## Follow-ups to file (the coordinator files them; this plan uses no GitHub)

1. **Step 0 side observation, not reproduced.** The Step 0 agent saw no `init_field` in Q's
   constructor when the class and the loop were inside a function. With the base tool,
   `inner.js` (two classes local to `bench()`, 20000 constructions) gives both constructors
   rows and `init_field`s (`/home/user/nm-logs/1b-plan/inner.base.mir`: `@s36`, `a` and
   `b`). So it is not a general property of local classes and not relevant to 1b. What
   differed in the Step 0 program (its `run(C, n)` indirection, warm-up) was not
   investigated.
2. **`docs/agents/org.md` is stale** against yurtos-rules (spec open question 5).
3. **The alias fixtures depend on the atom order** (Task 7; confirmed: the alias is atom 0,
   whatever name the root script references first); an atom dump or a
   `nightAtomName(k)` test hook would let the fixture assert its own precondition.
4. **Two-phase classes with a private keep only the prefix stamp** (spec `:650-656`):
   measured in the facts (`deleg_restamp_layouts 61 = a,%002317.4,c` with no restamp
   emitted) and in the matrix (rows e and f refuse). A speed cost on `constructor() { this.init() }` classes that have a private
   field; the follow-up the spec names (admit a word whose row covers the target's opaque
   positions).
5. (Closed in revision 2: V2 has its fixture, Task 6.)
6. #88 and #89 stay as filed.
7. **A generic private define costs about 45 ns more on an object with a class word** than
   on one without (Measurement). Not profiled. It bounds what slice 1 can give and is the
   first thing to look at before slice 2 is sized.
8. **The keyless constructing word needs a polymorphic `new` site in the MIR pipeline**
   (Task 5). 1a's matrix text assumed a rowless constructor gives one; `test-hooks.js` and
   1a's plan could say how such a receiver is made.
9. **Disk:** 2.2 GB free with `build-p1b` in place; a debug `cargo test` target does not
   fit beside it.

## Review log

**Revision 2 (2026-12-12), after the prototype was built and run in
`/home/user/nm-engine/build-p1b`.** No review round yet. Changes from revision 1:

- "What was measured" and Task 0 rewritten: the runtime half is measured; Task 0 is now the
  rebuild from the branch and the four checks still open.
- Derived to measured, as predicted: the stamp matrix a to f and its controls; D6's field
  bit and SLOTS; the vouch keeping TYPES; the two extension-loop reader fixtures; mutants
  D1, D3, D4, D4a, D4b, D4c, D5, D6m, D7, V1, V4, L1 to L4, S5; `EXPECTED = 105`; night
  tests in four tiers; both facts gates; the census (zero exits); the in-process facts diff.
- Wrong in revision 1 and corrected: the timing expectation (3.08x measured, not 2.14x to
  2.30x); D2's killer (C++ only); the foreign-private control (stays eligible); the
  non-extensible vouch case (dropped); the receivers of matrix a, b, c, d, e (recipes
  replaced); V2 (has a fixture now).
- New: the privates-only rule in `expand_ctor_row` (one condition, test rows
  `privates_only` and `private_then_delegate_public`, mutant R8, delta 12, open choice 7);
  open choice 8; follow-ups 7 to 9; spec deltas 13 and 14.
- Size: production about 230 added (was about 235), 7 tasks: unchanged against the flag.
