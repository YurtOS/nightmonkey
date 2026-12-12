# PR 1b: private-name field defines on the constructor-layout path — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-1b` (branch `pr-1b`).

Revision 6 (2026-12-12): after plan review round 4, a delta review of revision 5
(`3fbf0cc`; Codex and Astra: changes required, three small items). Each was checked
against `3681f78` and the one that can run was run on prototype v5; see "Plan review
round 4". Revisions 3 to 5 answered rounds 1 to 3.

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

**Read this first.** A statement about behaviour in this plan was observed on the prototype
unless it is marked **derived**, **predicted** or **not run**. Revision 1 had no engine
build; revision 2 built and ran the whole prototype in `/home/user/nm-engine/build-p1b`;
revision 3 ran the routes and test designs the three reviewers of round 1 named, and
revision 4 those of round 2.

- **The prototype.** `/home/user/nm-logs/1b-plan/r4/proto-v5-with-unit-tests.patch` (all
  production code, the Rust unit tests of Task 1 and of the row-mask rule of Task 3, and
  the snapshot tool's test of Task 3 Step 6; v5 is v4, `proto-v4-with-unit-tests.patch`,
  plus the hint removal of Task 4 Step 3);
  the C++ cases are in `/home/user/nm-logs/1b-plan/proto-v2-with-tests.patch`. It is a
  prototype: not written test-first, and the Rust unit tests of Tasks 2 to 4 do not exist.
  `build-p1b` holds a build of it **plus a scratch-only debug print** (`NIGHT_DBG_ATOMS`,
  in `BuildAtomIds`) that must never reach the branch: the executing agent rebuilds
  `build-p1b` from the worktree before relying on it.
- **Measured in revision 2** (evidence under `/home/user/nm-logs/1b-plan/`, fixtures and
  goldens in its `fx/`; timing and census under `/home/user/nm-logs/1b-step0/`): configure
  and build; `scripts/test-layout-table.py` 105 passed; class words; the stamp matrix; the
  add check; the vouch; the two extension-loop reader fixtures; runtime mutants D1 to D7,
  D4a to D4c, V1 to V4, L1 to L4 and the compiler mutant S5; night tests in four tiers;
  both facts gates; the in-process facts diff of Priv; the census; the first timing.
- **Measured in revision 3** (evidence under `/home/user/nm-logs/1b-plan/r3/`: `fx/`,
  `compiler-mutants/`, `snapshot/`, the gate files; timing under
  `/home/user/nm-logs/1b-step0/r3/`):
  - three routes to a foreign private on a receiver that is still constructing, and with
    them mutant D6m **killed** (Task 5);
  - the own-row reader fixtures, and with them L3 and L4 **killed** (Task 7);
  - a `new` site that runs another callee than the one predicted, in both pipelines
    (Task 5, "What a key proves");
  - compiler mutants C3, C4, N3, N4, N3+N4, R1, R2, S6 and a reachability mutant of the
    prefill stop, each built in `build-p1b`; unit mutants S1 to S4 and R7 under
    `cargo test` (the tables of Tasks 1 to 4 and 7);
  - the row-mask rule at `LayoutPlan::add_row` with its three unit tests (Task 3);
  - the corrected `admit_this_event` tests, green on the prototype and red on S1 to S4;
  - the vouch built on `PlainStore`, timed against the four-condition one (Task 6);
  - a pref-off fixture with private-then-public fields in a base class, a derived class
    and a non-inlinable initializer; a mixed fixture at the default pref (Verification 6,
    7);
  - the gate rewritten (manifest of `3681f78`, pref cohorts, exact `private_inits`,
    per-program MIR), green in both modes and red on three tampered expectations;
  - the `fields` and `class` jit-test directories in both lanes, on both builds;
  - `scripts/snapshot-roundtrip.sh` on both builds;
  - night tests on prototype v3: 148 passed, 0 failed in each of the four tiers (and
    again on v5 in revision 4);
  - a second timing set that re-measures the per-define cost (Measurement).
- **Measured in revision 5** (evidence under `/home/user/nm-logs/1b-plan/r5/`, fixtures in
  its `fx/`; every control's log ends with the script's own exit status):
  - the gate script's fifth version (`nochange-1b-r5.sh`: coverage inputs checked before
    the corpus, program output compared verbatim and apart from the MIR text, the address
    mask on MIR instruction lines only): status 0 in both modes over the 148-program
    manifest and on the protected programs, and each of fourteen controls with its
    status recorded (Verification 6);
  - **the benchmark manifest**: the engine release's seven `v8-v5/check-*.js` programs,
    base against prototype, in the in-process lane (six programs, both modes) and in the
    snapshot-tool lane (seven): facts equal (Verification 7);
  - **`construct_site_keys` has a contributor in the snapshot-tool lane** (a
    `Class.create` fixture, and `check-raytrace.js` itself); `class_layout_typed_masks`
    has none in any dump of this revision: no contributor found at `3681f78`
    (Verification 6);
  - **a class constructor is never inlined at a `new` site** at `3681f78`, so the
    spec's "inlined" variant of the fallback fixture cannot exist (Task 3 Step 6);
  - the pref pinned in every pref-on fixture, and the N5 directive in its robust form
    on the file that will land: red on prototype v4, green on v5 (Task 4 Step 3);
  - mutants R5, N5 and D6m again, against the reworked files.
- **Measured in revision 4** (evidence under `/home/user/nm-logs/1b-plan/r4/`, fixtures in
  its `fx/`; timing under `/home/user/nm-logs/1b-step0/r4/`):
  - `private-semantics.js` (spec section 8's language-level list) and
    `private-fallback.js`, with the reworked `private-facts-prefoff.js`: equal to the
    interpreter in the four tiers, on the base build and on the prototype
    (`night-new-*.log`);
  - the unit test of `private_define_on_this`, green, and red on mutant S6; the unit
    test of the snapshot tool's stamping routine, green, and red with the tool's filter
    removed;
  - the gate script's fourth version (`nochange-1b-r4.sh`): green in both modes over
    the 148-program manifest and on the protected programs, a clean pair, and red on a
    doctored row, slot count, mask, MIR line and `deleg_restamps` line, on a build with
    the revision-8 behaviour (mutant R5), on a stale no-MIR exception and on a required
    table without a contributor (Verification 6);
  - the expected-diff tool with its wrong-slot and wrong-mask controls (Task 3 Step 5);
  - mutants D6m, D4 and R5 against the new files (Tasks 3 and 5);
  - **the census of every timed private shape on both builds, which found a defect of
    the prototype**: the L shape (`{ x = 1; #y = 2; constructor() { this.init() } }`)
    exits on every construction where the base does not. Fixed in prototype v5 (Task 4
    Step 3), and the night tests, both gates, the protected programs and the census run
    again on v5;
  - the timing harness's fourth version (complete program list, build identities,
    matrix check, the two decision ratios) and run 4; the `PlainStore` vouch timed again
    with its log kept; a scratch stub of the define's `CheckPrivateField` (Measurement).
- **Statements of revision 3 that review round 2 showed wrong** (each corrected where it
  stood; the findings are in "Plan review round 2"):
  1. "a stamp proves where the named and the opaque slots are": only a stamp **with a
     live SLOTS bit** does; the helpers and the exact inline arm stamp an object whose
     SLOTS was cleared (Task 5, "What a key proves");
  2. "any other add clears SLOTS": true of adds below the extension bound only;
  3. "Task 1's unit test of `init_hidden_elem` on a hand-built receiver": no such test
     existed. Revision 4 wrote one (of the pure function the handler now calls); it
     kills S6;
  4. "Task 5 Step 2 is green in the four tiers": not in the baseline tier, where the
     stamped-receiver rows need D9 (Step 5);
  5. "the expected diff has private ids replaced by positions": there was no tool; the
     tool now exists and normalizes nothing;
  6. "run the r3 harness on the programs of both tables": it could not run the five
     headline programs, and its build identities were blank;
  7. "TPpriv is the two-phase class of follow-up 4": it is the rowless P5 shape;
  8. "no spec delta is silently adopted": the test list of spec section 8 and the
     spec's gate design were dropped without a delta (now deltas 18 and 19).
- **Statements of revision 2 that review round 1 showed wrong** (each corrected where it
  stood; the full list of findings is in "Plan review round 1"):
  1. "D6m, L3, L4 and the foreign-private-first case are not expressible, the own-row
     mutants are equivalent": all four are reachable and all three mutants are killed;
  2. "only `group_tables` is built from row masks": `region_tables` is too
     (`emit.rs:1387`), from the same `prefix_masks`;
  3. "a privates-only class whose public names come from a two-phase delegate keeps its
     private row": it gets no row, and `ctor_nslots` goes from 1 to 3 (Task 3);
  4. the test `write_private_leaves_the_legacy_caps` could not pass on correct code;
  5. "under `--pipeline baseline` no class has TYPES": a class with privates has it there
     where its public twin has not (Task 6);
  6. "the vouch and D6 are where none of the remaining time goes, so it is the engine's
     add path": the timing shows a difference between programs, not where it is spent
     (Measurement).
- **Predictions of revision 1 that were wrong**, corrected in revision 2: the timing
  expectation (3.08x measured, not 2.14x to 2.30x); D2's killer (the C++ case only); the
  foreign private on a stamped `[P, a]` (stays eligible); the non-extensible vouch case
  (no word to observe); the matrix receivers; V2 (has a fixture); privates-only rows.
- **Not run on the prototype:** the Rust unit tests of Tasks 2 to 4 and their mutants (C1,
  C2, R4, R6, R8, N1, N2); full jit-tests in either lane; scoped jstests (the local
  engine release has no jstests sources: `testsrc/js/src/tests` holds only `Math` and
  `reflect-parse`); `cargo clippy` and the workspace test total (`cargo fmt --check`
  passed); a facts diff over a benchmark corpus (the repository has none: spec delta
  21); a profile of where a private define's time goes.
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
Verification includes a Step-0-style measurement on 1b's build with the harness of
"Measurement" (`/home/user/nm-logs/1b-step0/r4/`, which stages the Step 0 programs),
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
- **Every night test of this PR that relies on the pref being on pins it** (review round
  3, Claude L2; the spec's section 8 says "`setpref=...=true` unless stated"): its first
  line is `// |night-test| setpref=experimental.inline_simple_field_initializers=true`.
  The one pref-off file pins `false`. Without the pin a results-only file would go on
  passing, on the initializer-function path, if the engine's default flipped. **Measured:**
  the five written files with the pin are green in the four tiers on the prototype, and
  the expected diff of `private-facts-mixed.js` is byte-equal to the unpinned one (33
  lines: a comment line moves no site number).
- **Every commit passes** `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings`.
- **Mutants are run at execution and reported per sample** (the tests that failed and the
  first diagnostic). A mutant table row is a **prediction** unless it says **measured**
  (revision 2 ran
  the runtime mutants and S5 on the prototype; revision 3 ran D6m, L3, L4, C3, C4, N3, N4,
  R1, R2, R7, S1 to S4, S6; revision 4 ran R5, D6m and D4 against the new files, S6
  against its unit test and the snapshot tool's filter mutant; the others wait for their
  unit tests). A measured mutant is run
  again at execution, on the branch's code and the committed tests. A mutant that survives
  is a finding to report, not a row to delete.
- **Scratch edits never reach a commit**: one file, build, run, `git checkout -- <file>`;
  `git status --porcelain` before every commit.
- **Proportion.** Spec: 185-245 production lines, 6 tasks. Plan: about 274 added, 44
  removed, 7 tasks (Estimates). If the diff passes about 2x the plan, stop and tell the
  user.
- **Disk.** `/home/user/nm-engine/build-p1b` exists (1.9 GB) and is the one build directory
  the user allowed; reuse it, and `/home/user/nm-engine/build-prk` as the base build.
  **9.4 GB free at revision 3** (the user had other outputs deleted after revision 2 found
  2.2 GB; 7.9 GB at the end of revision 4, with its gate output directories still on
  disk); keep at least 3 GB free and check `df -h /home/user` before each build. The
  Rust gates fit: the unit-test target of `night-compiler` is 0.6 GB with
  `export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`
  (measured), the whole workspace about 2.3 GB. Use one cargo target directory outside the
  worktree and say where. A gate run writes about 175 MB per mode: delete each output
  directory after its comparison. Mutants rebuild in place in `build-p1b` (runtime-only
  rebuild about 7 s, a compiler change about 80 s). Delete only this task's own files.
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
| 4 | rows | `compiler/src/likelier/emit.rs`: `CtorRowExpander` `:211-325` (`collect` match `:298-307`, the cap count `:319`), `emit_ctor_publish` match `:695-699`, `collect_rows` (three `expand` calls near `:788`, `:801`, `:809`; `row_is_prefix` `:812`), suffix test `:1265`, `emit_class_rows` `:2868-2954` (group tables copied near `:2949`) | rows hold names only |
| 4a | row masks | `emit.rs`: `LayoutPlan::add_row` `:1576-1603` ("the one place a layout row is created"), read by `name_mask` `:330`, `prefix_masks` `:344` for the group tables (`assign_keys`, `:1193`) and the region tables (`add_region_tables`, `:1387`), by `table_slot_fact` `:1609` (the readers at `:2445-2549`, `:2489`, `:2831`) and by `emit_class_rows` | a private id's mask is whatever its class-view cell holds; empty today only because nothing writes that cell |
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
| "A generic private define advanced the predicted state" | `ctor_note_private_add` (`build/ctors.rs`) | `op_objects.rs` calls it after the define; nothing else advances the hint for a private |
| "A complete hint ends where its object is published" (the state the note creates: every field of the row on a `this` that is not yet published) | `publish_this` (`build/ctors.rs:34-58`; Task 4 Step 3) | its seven callers get it with the stamp; `ctor_reguard` and the return stamp only read the hint |
| Which stamps a row with a private id may take, compiler | `stamp::own_key_only` (`mir/stamp.rs`), stored once as `StampCtorIn.own_key_only` in `layout_env` (`wasm/mod.rs:1343`, the one literal) | MIR's first stamp: `ctor_stamp` picks the exact arm. Restamps, both tiers: `restamp_args` returns none (MIR `build/ctors.rs:110`; baseline `codegen.rs:240-244` and `codegen/stamps.rs:82`, all through `typed_restamp_args`). **The baseline first stamp is not the compiler's**: `codegen.rs:230-236` passes the id to the runtime helper, and the runtime row below decides |
| The same, runtime (every helper stamp: the baseline tier's first stamp and restamps, MIR's slow paths) | `NightRowStampAllowed(rows, layoutId, word)` (`NightLayoutTable.h`) | both helpers ask it once, after the word's own gates and before anything is written |
| Which add a private key may be at an opaque slot | `NightAddPropCheck` (D6) | the engine hook's one callee |
| When a private define is a plain add that keeps TYPES | the four-condition test in `night_runtime_init_elem` (its own predicate, not `PlainStore`: Task 6 says why) | baseline and MIR both call this helper |
| "An opaque entry carries no claim": row masks, and every table built from them (group, region) | `LayoutPlan::add_row` (Task 3) | `prefix_masks`, `name_mask`, `table_slot_fact` and the class rows read the row |
| The same for the class-view claims of a class row (types, typed prims) | `emit_class_rows` (1a) | unchanged |
| What a stamp of an opaque-bearing row proves | "What a key proves" under Task 5 (a contract, not code) | D6, D9 and `NightSlotsCovered` each enforce their part |

## File structure

| File | Task | Kind |
|---|---|---|
| `compiler/src/likelier/scan.rs`, `compiler/src/facts.rs`, `compiler/src/likelier/dump.rs`, `compiler/src/likelier/emit.rs` (two match arms, one copy) | 1 | production |
| `compiler/src/likelier/scan.rs` (test module, new), `tests/jit-test/night/private-semantics.js` (new; Step 0, green at the base) | 1 | test |
| `compiler/src/wasm/mir/stamp.rs`, `compiler/src/wasm/translate.rs` (`StampCtorIn`), `compiler/src/wasm/mod.rs`, `compiler/src/wasm/mir/build/ctors.rs` (`ctor_stamp`) | 2 | production |
| `compiler/src/wasm/mir/stamp.rs` (tests; `translate.rs` only gains the field at its test literals) | 2 | test |
| `compiler/src/likelier/emit.rs` (`expand_ctor_row`, three call sites) | 3 | production |
| `compiler/src/likelier/emit.rs` (tests), `tests/jit-test/night/private-rows-facts.js`, `private-rows-last.js`, `private-fallback.js` (new), `nightmonkey/src/main.rs` (one test in the existing module) | 3 | test |
| `compiler/src/wasm/mir/build/ctors.rs` (`ctor_note_private_add`, `publish_this`), `build/op_objects.rs` | 4 | production |
| `tests/jit-test/night/private-ctor-hint.js`, `private-ctor-hint-deleg.js` (new); one directive more in Task 3's `private-rows-facts.js` | 4 | test |
| `runtime/NightLayoutTable.h`, `runtime/NightRuntime.cpp` | 5 | production |
| `tests/runtime/layout_table_test.cpp`, `scripts/test-layout-table.py`, `tests/jit-test/night/private-add-check.js`, `private-stamp-matrix.js`, `private-stamp-keyless.js` (new) | 5 | test |
| `runtime/NightRuntime.cpp` (`night_runtime_init_elem`) | 6 | production |
| `tests/jit-test/night/private-vouch.js`, `private-ctor-path.js` (new) | 6 | test |
| `tests/jit-test/night/private-readers.js`, `private-readers-own-add.js`, `private-readers-own-table.js`, `private-no-prefill.js` (new) | 7 | test |
| `tests/jit-test/night/private-facts-mixed.js`, `private-facts-prefoff.js` (new; gate fixtures) | 3 | test |

Seventeen new night-test files. **Not committed:** the two gate scripts (in-process and
snapshot-tool lane), the expected-diff tool, the expected diffs, the `shared-ctor.js`
fixture of the tool lane and the timing harness (they need a base build, which no lane of
the repository has); they are evidence, attached to the PR (Verification 6 and 7,
Measurement). The timing harness as evidence is spec delta 24 and open choice 12.

## Task 0: rebuild from the branch, and what is left to measure

No commit. What remains before Task 1:

- [ ] `df -h /home/user` (see "Disk"). Rebuild `/home/user/nm-engine/build-p1b` from the
      worktree at `3681f78` (it currently holds the prototype with a scratch debug print):
      the configure line is in `/home/user/nm-logs/1b-plan/p1b-configure.log`
      (`-DNIGHT_TEST_HOOKS=ON`, the dist and toolchain of `build-prk`).
- [ ] Base totals not yet measured: `cargo test --workspace --locked` and `cargo clippy
      --workspace --all-targets --locked -- -D warnings` with the default features (the
      prototype's `night-compiler` lib alone: 152 tests at the base); full jit-tests in
      both lanes on `build-prk` (1a's record: 14297 AOT, 14453 interpreter).
- [ ] The scoped jstests `AGENTS.md` asks for ("For affected language semantics") need the
      jstests sources, which the local engine release lacks. Fetching them
      (`scripts/fetch-engine-release.sh --jstests true`) is a download: ask the coordinator
      before doing it. Then record the base totals of the scope in Verification 5 in both
      lanes.
- [ ] The name of the operand: `dis` shows `CheckPrivateField 0 3` for a field define,
      `1 5` for `this.#x`, `1 6` for `this.#x = v` and `2 3` for `#x in o` (measured,
      `r3/dis3.js`), so "operand 0 is the define" holds. The engine dist ships no header
      that names the enum; confirm against the pinned source that 0 is
      `ThrowCondition::ThrowHas` and name it so in the comment, or say "operand 0" there.
- [ ] Re-read the vouch's engine path at the pinned tag (Task 6 Step 1).

**Already measured (do not redo, but stop if the branch's build disagrees):**

- *Acceptance condition of spec 6.3* (the add hook runs for a private-name define, with the
  slot). Base, AOT lane, `class Priv { #x = 0; #y = 1; constructor(a, b) { this.a = a;
  this.b = b; } }`: the finished object's word is `00000002`, the id with **no** SLOTS and
  no TYPES. The hook saw the private key at slot 0, matched no entry and cleared SLOTS. On
  the prototype the same object is `000b0002`: id 2, SLOTS, TYPES, CLOSED, the flags of the
  public twin `Pub`.
- *D6 sets the field bit.* `class C { #p = 0; constructor(i) { probe(this); this.a = i } }`:
  in the probe the word is constructing with `C`'s key, field set `0b1`, SLOTS. At the base
  it is already without SLOTS.
- *The engine's own class and private-field tests.* `scripts/run-jit-tests.sh "$R/testsrc"
  "$B" -- --format=automation fields class`: 139 passed, 0 failed in the AOT lane and 141
  passed, 0 failed in the interpreter lane, on the prototype and on `build-prk` alike
  (`r3/jit-subset-*.log`; "137" and "139 passing execution results verified").
- *Inlined field defines come before anything a parameter default can run.* `dis` of
  `class D { #x = 0; y = 1; constructor(a = f(), b) { ... } }`: `InitHiddenElem` and
  `InitProp "y"` at pcs 31 and 38, the default's call at 73 (`r3/dis2.js`; its output
  is kept as `r4/dis2.out`).
- *Night tests* on the prototype: 148 passed, 0 failed in each tier, on v3
  (`r3/p1b-v3-night-{aot,interp,baseline,stress}.log`) and on v5
  (`r4/v5-base148-{aot,interp,baseline,stress}.log`).

## Task 1: the scanner sees a private define on `this`

**Files:** `scan.rs`, `facts.rs`, `dump.rs`, `emit.rs` (two arms and one copy).

**What changes.** Two ops leave the generic path. A new event, `WritePrivate(NameId)`, with
its own dedup and cap. A site-keyed fact. **No row changes in this task**: both readers of
the events drop the new variant. `heap.rs:787-789` (a constructor with no `Write` event is
a shared-generated one) matches on `Write` only and is not edited: a class constructor with
privates and only apply delegates is classified as at the base.

**The receiver rule (spec delta 15, measured).** At the base both ops take the generic
path, which pushes a fresh empty entry for the result. `init_hidden_elem` pushes the same
`obj` entry back, for **every** `InitHiddenElem`, also in a pref-off initializer function
and in a derived class. The entry is popped by the `Pop` that follows each field define,
so nothing downstream should move, and nothing does: for
`class Base1 { #p = 1; a = 2; b = 3 }`, `class Der1 extends Base1 { #q = 4; c = 5 }` and
`class NonInl { #r = f(); d = f(); e = 1 }` with the pref forced off, the prototype's facts
differ from the base's by three `private_inits` lines and the MIR is byte-equal
(`r3/compiler-mutants/prefoff.off.factsdiff`). That program is the gate fixture
`private-facts-prefoff.js` (Verification 6).

**The operand rule (a spec delta, measured).** The spec expected that modelling the two ops
could move a site-level table (`:272-275`). It did: with `CheckPrivateField` keeping its
operands for every use, `mir-misc-ops.js` gained `call_types 144:97`, `elem_sites 112:20`
and `elem_write_sites 117:54` (a private read and write now looked like element accesses on
`this`). With the rule below, the facts of `mir-misc-ops.js` and `mir-rare-ops.js` differ
from the base by one `private_inits` line each and nothing else
(`/home/user/nm-logs/1b-plan/mir-misc-ops.*.facts`). Rule: **only the check of a define
(`ThrowHas`) keeps its operands; every other use keeps the generic model.**

- [ ] **Step 0: the language-level cases, before any change.** Commit
      `tests/jit-test/night/private-semantics.js` (spec section 8's list; "Spec section
      8" near the end of this plan maps each item). It asserts results only, the same in
      the interpreter and in every compiled tier, and it is **green at the base**
      (measured: it passes on `build-prk` and on the prototype in the four tiers,
      `r4/` mirror runs). It is the behavioural reference every later commit must keep
      green; it has no red phase and no mutant of its own. Commit
      `test: private-field semantics on the constructor path`.
- [ ] **Step 1: red.** Add to `scan.rs` the stub
      `fn private_define_on_this(_: &Val, _: &Val) -> Option<(SourceObjectId, EnvSlot)> { None }`
      and the test `private_define_is_on_this_with_an_aliased_key` below; and the stub
      `fn admit_this_event(_: &[TEvent], _: &TEvent) -> Admit { Admit::Push }` with
      `#[derive(Debug, PartialEq)] enum Admit { Push, Duplicate, Capped }` (`assert_eq!`
      needs both derives), the variant `TEvent::WritePrivate(NameId)` (with the two
      `emit.rs` arms so the crate compiles), and this test module, which compiles and runs
      as written on the prototype (`Deleg` and `DelegM` carry a `Pc`):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::LAY_CAP;

    fn privates(names: &mut crate::ids::Names, n: usize) -> Vec<TEvent> {
        (0..n as u32)
            .map(|i| TEvent::WritePrivate(names.intern_private(1, i)))
            .collect()
    }
    fn write(names: &mut crate::ids::Names, i: usize) -> TEvent {
        TEvent::Write(names.intern_str(&format!("w{i}")))
    }
    fn delegm(i: u32) -> TEvent {
        TEvent::DelegM(Pc::new(i))
    }

    /// A private define is deduplicated like a write, and against its own
    /// kind only.
    #[test]
    fn write_private_dedups() {
        let mut names = crate::ids::Names::default();
        let p = privates(&mut names, 2);
        let ev = [p[0].clone()];
        assert_eq!(admit_this_event(&ev, &p[0]), Admit::Duplicate);
        assert_eq!(admit_this_event(&ev, &p[1]), Admit::Push);
    }

    /// Its cap is its own: LAY_CAP private defines, whatever else is there.
    #[test]
    fn write_private_has_its_own_cap() {
        let mut names = crate::ids::Names::default();
        let p = privates(&mut names, LAY_CAP + 1);
        let mut ev: Vec<TEvent> = (0..LAY_CAP + 1).map(|i| write(&mut names, i)).collect();
        ev.extend(p[..LAY_CAP].iter().cloned());
        assert_eq!(admit_this_event(&ev, &p[LAY_CAP]), Admit::Capped);
        ev.pop();
        assert_eq!(admit_this_event(&ev, &p[LAY_CAP]), Admit::Push);
    }

    /// LAY_CAP private defines do not use up the primary budget: the 64th
    /// primary event is admitted, the 65th is not.
    #[test]
    fn write_private_leaves_the_primary_cap() {
        let mut names = crate::ids::Names::default();
        let mut ev = privates(&mut names, LAY_CAP);
        for i in 0..PRIMARY_EVENT_CAP - 1 {
            ev.push(write(&mut names, i));
        }
        let (w64, w65) = (write(&mut names, 1000), write(&mut names, 1001));
        assert_eq!(admit_this_event(&ev, &w64), Admit::Push);
        ev.push(w64);
        assert_eq!(primary_events(&ev), PRIMARY_EVENT_CAP);
        assert_eq!(admit_this_event(&ev, &w65), Admit::Capped);
    }

    /// Nor the total budget of a `DelegM`, tested with the primaries under
    /// their own cap: the 128th legacy event is admitted, the 129th is not.
    #[test]
    fn write_private_leaves_the_total_cap() {
        let mut names = crate::ids::Names::default();
        let mut ev = privates(&mut names, LAY_CAP);
        for i in 0..10 {
            ev.push(write(&mut names, i));
        }
        for i in 0..(TOTAL_EVENT_CAP - 10 - 1) as u32 {
            ev.push(delegm(i));
        }
        assert!(primary_events(&ev) < PRIMARY_EVENT_CAP);
        assert_eq!(admit_this_event(&ev, &delegm(9000)), Admit::Push);
        ev.push(delegm(9000));
        assert_eq!(admit_this_event(&ev, &delegm(9001)), Admit::Capped);
    }
}
```

      The two budgets are tested apart: revision 2's single test filled the primary budget
      first, after which the base's rule (`scan.rs:313-314`) refuses a `DelegM` too, so its
      second half could not pass. The receiver test (review round 2, all three
      reviewers: revision 3 named such a test in two places and specified it nowhere):

```rust
    /// A private define is recorded for `this` and for nothing else, and
    /// only with a key read from an aliased binding.
    #[test]
    fn private_define_is_on_this_with_an_aliased_key() {
        let (scope, slot) = (SourceObjectId::new(9), EnvSlot::new(4));
        let key = Val::Key(CKey::Aliased { scope, slot });
        let this = Val::Key(CKey::This);
        assert_eq!(private_define_on_this(&this, &key), Some((scope, slot)));
        for recv in [
            Val::Key(CKey::Arg(FormalIndex::new(0))),
            Val::Key(CKey::Ret),
            Val::Imm(Prims::EMPTY),
            key.clone(),
        ] {
            assert_eq!(private_define_on_this(&recv, &key), None);
        }
        for k in [this.clone(), Val::Imm(Prims::EMPTY), Val::Key(CKey::Ret)] {
            assert_eq!(private_define_on_this(&this, &k), None);
        }
    }
```

      It compiles and passes on the prototype (v4), and is red on the `None` stub at its
      first assertion. **Measured red on the stub, the admission tests:** all four fail
      (`left: Push, right: Duplicate`; `left: Push, right: Capped` three times;
      `r3/compiler-mutants/umut.log`, "S-stub"). Commit
      `test: this-event admission for private defines (red)`.
- [ ] **Step 2: implement.** From the prototype (`r4/proto-v5-with-unit-tests.patch`), where
      the rule is the pure function:

```rust
/// The events the reader's first budget counts.
pub(super) fn primary_events(ev: &[TEvent]) -> usize {
    ev.iter().filter(|e| !matches!(e, TEvent::DelegM(_) | TEvent::WritePrivate(_))).count()
}
/// The events the two legacy budgets count: every one but a `WritePrivate`.
fn legacy_events(ev: &[TEvent]) -> usize {
    ev.iter().filter(|e| !matches!(e, TEvent::WritePrivate(_))).count()
}
/// What `record_this_event` does with an event.
#[derive(Debug, PartialEq)]
enum Admit {
    Push,
    Duplicate,
    Capped,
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
      exactly for the three old variants (the two cap tests pin the two limits; the strict
      gate pins the rest). Then the ops:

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
    if let Some((scope, slot)) = private_define_on_this(&obj.val, &key.val) {
        let n = self.names.intern_private(scope.id(), slot.get());
        self.record_this_event(TEvent::WritePrivate(n));
        self.tables.private_inits.insert(Site::new(self.script_id, self.cur_pc), n);
    }
    self.push_e(obj);
}
/// The private name a define names on `this`, as the environment binding
/// that holds it: the receiver is `this` itself and the key is read from
/// an aliased binding. Any other receiver (an argument, a local, a value
/// the scan does not know) or key: none, and the define records nothing.
fn private_define_on_this(obj: &Val, key: &Val) -> Option<(SourceObjectId, EnvSlot)> {
    match (obj, key) {
        (Val::Key(CKey::This), Val::Key(CKey::Aliased { scope, slot })) => Some((*scope, *slot)),
        _ => None,
    }
}
```

      The receiver rule is a pure function for the same reason `admit_this_event` is: the
      scanner has no harness that feeds it hand-made bytecode, and no bytecode the engine
      emits has a non-`this` receiver at this op, so only a function over the two stack
      values can be tested. The site table is not part of that test: `init_hidden_elem`
      writes the event and the site in the same three lines under the one condition, and
      the sites themselves are compared exactly, per program, by the gates (Verification
      6 and 7).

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

**Mutants (measured on the prototype, except S7; the four admission tests and the receiver
test are the five `scan.rs` tests of Verification 1).**

| # | Mutant | Result |
|---|---|---|
| S1 | `admit_this_event`: drop `WritePrivate` from the dedup test | killed: `write_private_dedups` (`left: Push, right: Duplicate`) |
| S2 | the private cap compares with `PRIMARY_EVENT_CAP` | killed: `write_private_has_its_own_cap` |
| S3 | `primary_events` counts `WritePrivate` | killed: `write_private_leaves_the_primary_cap` (`left: Capped, right: Push`) |
| S4 | `legacy_events` counts `WritePrivate` | killed: `write_private_leaves_the_total_cap` (`left: Capped, right: Push`) and `write_private_has_its_own_cap` |
| S5 | `check_private_field` keeps the operands for every use | killed: the strict gate exits 1 with `FAIL night/mir-misc-ops` (`call_types`, `elem_sites` differ, MIR differs) and `FAIL night/mir-rare-ops` (`gate-off-mutant-S5.log`) |
| S6 | `private_define_on_this` matches any receiver, not `CKey::This` | **killed** by `private_define_is_on_this_with_an_aliased_key` (`left: Some((SourceObjectId(9), EnvSlot(4))), right: None`; `r4/s6-unit-mutant.log`). At program level it survives: the facts compared line by line (rows, `ctor_nslots`, every `private_inits` site) over nine programs are unchanged (`r3/compiler-mutants/cmut.S6`), because no bytecode the engine emits has an `InitHiddenElem` whose receiver is not `this`. Revision 3 recorded it as a survivor in Task 1 and credited a unit test elsewhere; the test now exists |
| S7 | call site: `record_this_event` not called from `init_hidden_elem` | predicted: Task 3's fixtures (no row with a private) |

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
  (matrix b there: `id=5 SLOTS CLOSED`; what TYPES does in that tier is Task 6's).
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
- *D10.* A row whose id has no early key has no exact arm, and needs no guard:
  `ctor_stamp_inline` returns before emitting anything when `exact` and the id has no key
  (`lower/stamps.rs:20-22`), and K's `early_key_inline_stamp` (`translate.rs:6457`) already
  tests that arm at an unrepresentable id.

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
    // `test_stamp_in` is a new helper of this test module: a `StampCtorIn`
    // literal for layout 5, two named fields, `prefix_keys: vec![3]`.
    let mut si = test_stamp_in();
    assert!(restamp_args(&si).is_some());
    si.own_key_only = true;
    assert!(restamp_args(&si).is_none());
    si.prefix_keys.clear();
    assert!(restamp_args(&si).is_none());
}
```

      **Where the callers are tested.** `restamp_args` is the one function every restamp
      emission asks: MIR's `restamp` (`build/ctors.rs:110`, for the delegate, argument and
      local producers of `:60-100`) and the baseline tier's three (`codegen.rs:240-244`,
      `codegen/stamps.rs:82`), all through `typed_restamp_args` (`stamp.rs:152`). K's
      `lowered_restamp` helper (`translate.rs:6375`) is **not** used for this: it writes
      the restamp arguments itself and so goes around the decision. The MIR callers are
      tested end to end by Task 3's `private-rows-facts.js` (`mir-lacks=restamp`; measured:
      the base emits two restamps for that class, the prototype none, and with the flag
      forced false, mutant C3, both are back). The baseline callers have no observable of
      their own: a restamp the baseline tier emitted to such a target would be refused by
      the runtime (matrix e and f), so the object's word is the same either way. They are
      covered by the unit test of the shared function and by reading; say so in the PR.
      **Predicted red:** `own_key_only_is_a_row_with_a_private_id` fails at
      `own_key_only(&names, &[p])`; the restamp test fails at `is_none()`.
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

- [ ] **Step 3:** green; fmt, clippy, tests. Nothing sets the flag yet: the strict gate of
      Task 1 still holds (run it: facts and MIR equal to Task 1's).
- [ ] Commit `feat: a row with a private id is stamped on its own key only (compiler)`.

**The twin test of spec `:593-594`** ("a unit test feeds both the same words") has no
compiler half to feed in this design: the compiler has no predicate over words, it selects
an existing arm. What ties the two sides: Task 5's C++ cases over words, and K's existing
lowering test of the exact arm. Spec delta 3.

**Mutants (C3 and C4 measured on the prototype; C1 and C2 predicted).**

| # | Mutant | Result |
|---|---|---|
| C1 | `own_key_only` uses `all` instead of `any` | predicted: `own_key_only_is_a_row_with_a_private_id` (`[a, p]`) |
| C2 | `restamp_args` ignores the flag | predicted: `no_restamp_to_an_own_key_only_target`, and `mir-lacks=restamp` of `private-rows-facts.js` (C3 shows the directive sees it) |
| C3 | call site: `layout_env` passes `false` | killed by both of Task 3's night tests: the two-phase class gains `ctor.stamp` and two `restamp`s; the private-last class without a delegate (`private-rows-last.js`) has `ctor.stamp` where it had `ctor.publish` (`r3/compiler-mutants/cmut.log`). Survives every Rust unit test, which is why Task 3 carries the directives |
| C4 | call site: `ctor_stamp` always emits `CtorStamp` | killed by the same two files (`ctor.stamp` appears in each). In the class without a delegate nothing else emits `ctor.publish`, so `publish_this` cannot stand in for it |

## Task 3: `expand_ctor_row`, the row producer

**Files:** `emit.rs`; new night tests `private-rows-facts.js`, `private-rows-last.js`; gate
fixtures `private-facts-mixed.js`, `private-facts-prefoff.js`.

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
    self.caps.layout_fields += out.dropped;
    out.into_names()
}
```

`out.dropped` is counted as `collect` counts it (`:319`), so a row cut at `LAY_CAP` by its
privates shows in the cap statistics (the prototype lacks this line; the `cap` test below
asserts the counter).

**Row masks: an opaque entry carries no claim, at the producer (review round 1, Astra H1;
measured).** Row masks are made in one place, `LayoutPlan::add_row`, and read by
`prefix_masks` for **both** the group tables (`assign_keys`, `:1193`) and the region tables
(`add_region_tables`, `:1387`), by `table_slot_fact` (the consumers at `:2489`, `:2831`)
and by the class rows. Revision 2 said only group tables exist and patched the final copy
in `emit_class_rows`, after both tables had been built and consumed: wrong. The rule goes
into `add_row`:

```rust
let masks: Vec<Prims> = names
    .iter()
    .map(|n| {
        // An opaque entry carries no claim: every table built from a
        // row's masks (group and region prefix tables, class rows)
        // reads this one.
        if sv.names.is_private(*n) {
            return Prims::EMPTY;
        }
        class
            .and_then(|c| sv.class_view_prims(c, *n))
            .unwrap_or(Prims::EMPTY)
    })
    .collect();
```

`pair_ranges` pairs a range with a mask, so an empty mask carries no range (check its body
while implementing; assert it in `add_row_private_position_claims_nothing`). Nothing is
added to `emit_class_rows`: 1a's suppression there covers the class-view types of a class
row, a different table, and stays.

The three constructor-row call sites in `collect_rows` (near `:788`, `:801`, `:809`) call
it; the shared-constructor path (`expander.expand(init_sid)`, near `:1438`) and
`heap.rs:785-794` do not change. **To check while implementing:** `LayoutRow::push`
deduplicates and caps at `LAY_CAP` (so a row of 16 with privates stays 16 and the public
tail is cut; the test below pins what is cut), and the `expand` memo is not poisoned by the
second read of `events`.

**The privates-only rule (new in revision 2, measured; spec delta 12, open choice 3).** The
spec gives `class P2 { #x = 0; #y = 1 }` the row `[P, Q]`. The prototype did, and P2's
construction went from 286.0 ns to 373.9 ns (+31%, six paired passes): with a row the
object has a class word, and each generic private define then costs about 125 ns against
about 80 ns on an object whose word is 0 (see Measurement). Slice 1 has no reader of an
opaque slot, so such a row buys nothing. With `public.is_empty()` returning the (empty)
public row, P2 has no row, as at the base: 291.7 ns against 280.5 ns in a second run of six
passes (the remaining 3 to 4% is a whole-program difference, not attributed; the vouch's
lookup on a word-0 object is the likely part, V4 moved a define by about 5 ns; open choice
6), and its
facts differ from the base by two `private_inits` lines only.

**A privates-only constructor with a two-phase delegate (review round 1, Claude M5;
measured).** For `class P5 { #x = 0; #y = 1; constructor() { this.init(); } init() { this.c
= 3; } }` revision 2 said the class "keeps its private row". Wrong for the row that is
stamped: the stamped (prefix) row is built by the expander that does not follow `DelegM`,
whose public row is empty, so the rule gives no row; only the full-row expander sees `c`.
Measured on the prototype (`r3/compiler-mutants/m5.default.factsdiff`): no `ctor_layouts`
line before or after, `ctor_nslots 25 = 1` becomes `3` (the allocation size counts the
full expansion `[P, Q, c]`), and two `private_inits` lines. So P5 is rowless like P2, with
two more preallocated slots. That is an expected facts change (Step 5) and part of open
choice 3.

- [ ] **Step 1: red (Rust).** Stub `expand_ctor_row` as `self.expand(top)`. Tests in
      `emit.rs`'s test module, on a hand-built `CtorRowExpander` (events per script; the
      helper builds one from `&[(ScriptId, Vec<TEvent>)]` and a flag for
      `follow_this_method_delegates`), `P`, `Q` private ids, `a`, `b`, `c` names, `D` a
      delegate script whose events are `[Write(c)]`. Rows are for the following expander
      unless the test says "prefix":

| Test | Events of the constructor | Expected row | Why |
|---|---|---|---|
| `private_first` | `WP(P), Write(a)` | `[P, a]` | |
| `private_last` | `Write(a), WP(P)` | `[a, P]` | |
| `interleaved` | `Write(a), WP(P), Write(b)` | `[a, P, b]` | event order is slot order |
| `privates_only` | `WP(P), WP(Q)` | `[]` (equal to `expand(top)`) | the privates-only rule |
| `privates_only_two_phase` | `WP(P), DelegM(D)` | following: `[P, c]`; **prefix (not following): `[]`** | the stamped row is the prefix one: rowless (P5 above) |
| `two_phase_after` | `WP(P), Write(a), DelegM(D)` | `[P, a, c]`; prefix `[P, a]` | the delegate's names follow |
| `private_after_delegm` | `Write(a), DelegM(D), WP(P)` | `[a, c]` | not the simple shape; **a control only** (see R1) |
| `private_on_both_sides` | `WP(P), Write(a), DelegM(D), WP(Q)` | `[a, c]` | R1's fixture: a leading private passes the first test, the trailing one must still reject |
| `deleg_present` | `WP(P), Deleg(D), Write(a)` | `expand`'s row, no `P` | a resolved `Deleg` is spliced in both passes |
| `delegate_private_dropped` | `Write(a), DelegM(D2)`, `D2 = [WP(P), Write(c)]` | `[a, c]` | a delegate's private enters no row (spec `:245`) |
| `no_private_is_expand` | `Write(a), DelegM(D)` | equal to `expand(top)` | the public path is untouched |
| `cap` | 15 writes then `WP(P)`, `WP(Q)` | 16 entries: the 15 names and `P`; `caps.layout_fields` grew by 1 | `LAY_CAP`, and the drop is counted |
| `repeat` | `WP(P), Write(a), Write(a)` | `[P, a]` | |

      **Predicted red:** `private_first`, `private_last`, `interleaved`,
      `two_phase_after`, `privates_only_two_phase` (its following half) and `cap` fail
      (the stub returns the public row, e.g. `left: [a], right: [P, a]`); the others pass
      on the stub and are controls, each killed by its own mutant below.

      **Row masks, three tests (written and run on the prototype;
      `r4/proto-v5-with-unit-tests.patch`).** A helper `private_rows()` raises the
      `ClassView` cells of `P`, `a`, `b` to int32 (so the private position **would** claim
      int32 without the rule) and mints `[P, a]` (key 0) and `[P, a, b]` (key 1) through
      `add_row`:

      - `add_row_private_position_claims_nothing`: `rows[0].masks == [EMPTY, INT32]`,
        `rows[1].masks == [EMPTY, INT32, INT32]`;
      - `prefix_masks_private_position_claims_nothing`: `prefix_masks(rows, [P, a], 0, 1)
        == [EMPTY, INT32]`. This is what both `assign_keys` (group) and
        `add_region_tables` (region) store;
      - `table_slot_fact_private_position_claims_nothing`: the reader both kinds of table
        go through returns slot 1 with INT32 for `a` (the positive control) and slot 0
        with EMPTY for `P`, in the table form and in the exact single-key form.

      **Measured red** on the rule removed (mutant R7): all three fail,
      `left: [{int32}, {int32}] right: [{}, {int32}]`. At the red commit they are red for
      that reason (`add_row` is unchanged there). **What this does not do:** it does not
      drive `add_region_tables` itself (that needs a solved program with a polymorphic
      receiver region); the region consumer is covered through its two inputs,
      `prefix_masks` and `table_slot_fact`, and by the facts fixture below, whose
      `region_tables` lines, if the program has any, show `0x0` at the private position.
      Say that in the PR. Commit.
- [ ] **Step 2: red (night tests).** Two files. `private-rows-facts.js`, a two-phase class
      with the private in the prefix:

```js
// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=ctor.publish
// |night-test| mir-lacks=restamp
// |night-test| mir-lacks=ctor.stamp
class L { x = 1; #last = 2; constructor() { this.init(); } init() { this.c = 3; }
          get last() { return this.#last; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new L(); s += o.x + o.c + o.last; }
assertEq(s, 300 * 6);
```

      **Measured red at the base, all three directives** (`r3/compiler-mutants/lred.js`;
      the base dump has one `ctor.stamp`, two `restamp`, one `publish_layout`, no
      `ctor.publish`; the prototype has two `ctor.publish` and none of the others).
      Review round 1 (Claude L1) expected `mir-lacks=ctor.stamp` to pass at the base: it
      does not. After Task 2 alone the base row is still `[x]`, named, so the file stays
      red until this task. `mir-lacks=restamp` is also Task 2's test of the MIR restamp
      caller (Task 2 says so).

      `private-rows-last.js`, private last and **no delegate**, so `publish_this` and a
      delegate restamp cannot satisfy or hide the assertion (review round 1, Codex M4):

```js
// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=ctor.publish
// |night-test| mir-lacks=ctor.stamp
class CL { x = 1; #last = 2; get last() { return this.#last; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new CL(); s += o.x + o.last; }
assertEq(s, 900);
```

      **Measured:** base `ctor.stamp` and `publish_layout`, prototype `ctor.publish`
      only (`cl.js`); mutants C3 and C4 of Task 2 both turn it red (Task 2's table).
      Neither file cites a `guard.ctor ... types` count: that text is Task 4's.
- [ ] **Step 3: implement** `expand_ctor_row`, the three call sites, and the `add_row` rule.
- [ ] **Step 4:** Rust green; both night tests green in both lanes; fmt, clippy.
- [ ] **Step 5: the facts the producer changes, as exact expectations.** Two gate
      fixtures, both ordinary night tests with their own assertions, compared between
      `build-prk` and the head's build by Verification 6 and 7.

      **The tool (review round 2, Claude M2: revision 3 named a comparison and no tool).**
      `/home/user/nm-logs/1b-plan/r4/facts-diff-expect.sh OLD NEW PROGRAM EXPECTED OUT`
      (`PROGRAM` relative to the checkout it is run in; a path it cannot open fails),
      kept with the PR's evidence beside the gate script, **not committed**: it needs two
      builds, and the repository has no lane that has a base build, so a committed
      expected file would have no reader. It runs the program on both builds with its own
      `setpref` directives, requires exit 0, a nonempty facts dump and equal program
      output on both, and requires the changed facts lines (`diff old new`, the `<` and
      `>` lines in dump order) to be byte-equal to `EXPECTED`. **It normalizes nothing.**
      Revision 3 said private ids would be replaced by positions; that buys nothing,
      because a private id's text (`%0023<script>.<n>`) and the site numbers both follow
      the script numbering of the one file, so the expected text is exact for that file
      and is regenerated and re-read by a person when the file changes. The expected
      diffs are attached to the PR description.
      - `private-facts-mixed.js` (default pref): `Base1 { #p = 1; a = 2; b = 3 }`,
        `Der1 extends Base1 { #q = 4; c = 5 }`, `NonInl { #r = f(); d = f(); e = 1 }`,
        P2, P5, F2 of Task 4 and `M3 { static #s = 1; a = 2; #x = 3; #m() {...};
        get #g() {...} }`. **Measured** (`r4/private-facts-mixed.expected-diff`, 33
        lines): Base1's row `a,b` becomes `P,a,b`, `class_layout_masks`,
        `class_layout_types` and `ctor_layout_masks` `0x0,0x1,0x1`, `ctor_nslots` 2 to 3,
        `prop_sites` and `prop_slots` of `a` and `b` one slot later; P5's `ctor_nslots` 1
        to 3; eleven `private_inits` lines (one each for Der1, NonInl, Base1 and F2, two
        each for P2 and P5, three for M3); nothing else. M3 with private methods gets no
        row change (with only `static #s; a; #x` it gains the row `[a, P]`,
        `r3/compiler-mutants/pm`).
      - **Negative controls, run** (`r4/fde-neg-*.log`, `fde-control.log`): the expected
        file with `a`'s slot moved back to 0 exits 1 naming
        `prop_sites 0:1029 = 1 1 1 0x1`; with `0x1` at the private position of
        `ctor_layout_masks` it exits 1 naming that line; the untampered file exits 0
        (`33 changed lines, as expected`).
      - `private-facts-prefoff.js` (pref off): **the programs the pref-off rule protects**
        (spec `:1171-1205`; review round 2, Claude M1: revision 3's fixture had private-
        first classes only). The regression class
        `Reg { a = 0; b = 1; #p = 2; constructor(v) { this.a = v } }` with its public twin
        and a word assertion; the repeated-public-name class
        `Rep { a = 0; #p = 1; constructor(v) { this.a = v } }`; a body-less privates-only
        class; derived over base **in both field orders** (`Base1`/`Der1` private first,
        `Base2`/`Der2` public first); a non-inlinable initializer; an init-method class.
        **Measured:** ten `private_inits` lines, no other facts line, MIR byte-equal over
        68 functions (`r4/gate4-protected.log`); green in the four tiers on both builds.
        Two things differ from the spec's text, both as the base already is: the
        regression class's row at the base, pref off, is `[a]` (the constructor's own
        write), not `[a, b]`, so the test asserts "stamped, with the validity bits of its
        public twin" and the gate asserts the row unchanged; and that class has no
        `deleg_restamps` entry (the spec names it as that table's contributor), so the
        doctored `deleg_restamps` control runs on `mir-stamps.js` (Verification 6).
      The measured shapes for Priv and the two-phase classes of revision 2 stay as
      recorded (`/home/user/nm-logs/1b-plan/inproc/`).
- [ ] **Step 6: the pref-on fallbacks, and the snapshot tool (spec section 8).**
      `tests/jit-test/night/private-fallback.js`, `lane-marker=required`:
      `class C { #p = 5; constructor() { helper.call(this); this.a = 1 } }` in four
      variants: `helper` resolved, and a callee the analysis cannot see
      (`Function("this.z = 1;")`), each with a plain body and with a `try`/`catch` in
      the body; the `new` sites are in functions that the MIR tier compiles (revision 4
      had them in the global script, which stays in the baseline tier: `--viz` shows
      `baseline [mir: global script]`). The word is read at the top of the constructor
      body, right after the private define.

      **The spec's "inlined at its `new` site" variant does not exist** (review round 3,
      Codex; spec delta 23). The spec wants each variant "with both a standalone-compiled
      constructor and one inlined at its `new` site", because the two enter with the
      hint set up differently. At `3681f78` a class constructor is never inlined: the
      inline candidate filter drops it for a construct and for a call
      (`build/calls/inline.rs:484-485`), `inline_eligible` requires
      `!script.is_class_ctor` (`mir/mod.rs:37`), and `direct_ok` excludes it
      (`mir/build.rs:294`). A class with a private field is always a class constructor.
      **Checked with the frame notes of `--viz`** (the evidence of inline provenance the
      spec names; `r5/fx/private-fallback.viz`, `inl.viz`): the four functions holding
      the `new` sites are in tier `mir`, each `new` is a generic `construct` op, and no
      instruction of a caller carries the constructor's script id; the same for a
      top-level class, `var B = class`, a class nested in a function and a class passed
      as a parameter (`r5/fx/inl.js`). So every variant enters through the standalone
      hint (`build/guards.rs:169-186`), the `Ty::Ctor` entry of an inlining `new` is not
      reachable for these classes, and the `try`/`catch` variants only vary the body.
      Whether to keep them is the user's (open choice 11).

      **Measured** (`r4/`, and again in `r5/` with the reworked file): results equal the
      interpreter's in the four tiers on both builds; the facts show the four sites in
      `apply_sites`, the unresolved pair with `apply_target_sets ... = []` and no
      `apply_targets` or `apply_targets_in` line, rows `[a]` (unresolved) and `[z, a]`
      (resolved) with no private, and four `private_inits` lines as the only difference
      from the base. **The words at the probe, by pipeline** (`r5/fx/fallback-words.js`,
      the fixture with a print; prototype v5, and the base in brackets where it differs):

      | Variant | default MIR pipeline | `--pipeline baseline` | `--pipeline mir --mir-stress 3` |
      |---|---|---|---|
      | resolved, plain | `80110000` (base `80100000`) | the same | the same |
      | resolved, `try`/`catch` | `800d0000` (base `800c0000`) | the same | the same |
      | unresolved, plain | **`00010002`** (base `00000002`) | `80090000` (base `80080000`) | `80090000` (base `80080000`) |
      | unresolved, `try`/`catch` | **`00010001`** (base `00000001`) | `80050000` (base `80040000`) | `80050000` (base `80040000`) |

      So the resolved pair is constructing with SLOTS and field bit 0 clear in every
      pipeline, and the unresolved pair is constructing in the baseline and stress
      pipelines but **already published** in the default MIR pipeline (an id, SLOTS
      clear; at the base too, there without TYPES). The spec's "asserts the constructing
      sentinel first" therefore cannot hold for the unresolved variants. **The oracle
      the file uses instead, stated exactly** (review round 3, Codex; spec delta 20):
      SLOTS is clear, always; where the word is constructing, field bit 0 is clear; where
      it is not constructing, the variant must be an unresolved one and the word must
      carry a nonzero id (the published state that justifies skipping the field-bit
      check). A resolved variant that is not constructing fails. What the file does not
      pin: the exact words of the table, and which pipeline it runs under (a test cannot
      tell, follow-up 11); the table is the record of the observed states. The facts
      statements are checked with the gate tools, not in the night test (a night test
      cannot read facts). It is green at the base and at every commit; its killers are
      mutants R5 and D6m (**measured again on the reworked file**: R5 fails it in the
      strict AOT tier, D6m in the AOT and baseline tiers; `r5/mutant-R5-night-aot.log`,
      `mutant-D6m-night-*.log`; below and Task 5).

      `nightmonkey/src/main.rs`, test `rows_of_private_field_classes_are_never_stamped`
      (the spec's unit test of the snapshot tool's stamping routine, `:1068-1075`): a
      `StampRows` built from the row shapes this task's producer mints (`[P, Q, a, b]`,
      `[a, P, b]`, the two-phase pair `[x, P]` and `[x, P, c]`) beside a public twin
      `[a, b]`; an init-time object with the public names of any of them gets no stamp
      from a private-bearing row, by name or through its constructor, and the twin's row
      is still found. **Written and run** (`r4/snapshot-unit-test.patch`): passes; with
      the tool's private-row filter removed it and 1a's test both fail
      (`r4/snapshot-unit-mutant.log`). Adopted in part: the rows are of the measured
      shapes, written by hand; the test does not drive the compiler on a program to
      obtain them (the tool's test module has no way to), and of its nine picks only the
      one whose names spell the dump text goes red on the mutant; the others are `None`
      with or without the filter and say so in a comment.
- [ ] Commit `feat: a constructor's leading private defines enter its row`.

**Mutants.**

| # | Mutant | Result |
|---|---|---|
| R1 | drop the "no private after the first `DelegM`" condition | **measured: survives** every program fixture (nine programs, exact rows, `ctor_nslots` and `private_inits` compared) and would survive revision 2's `private_after_delegm`, which the leading-private test already rejects. Killed, predicted, by `private_on_both_sides` only (`[P, a, c]` with `Q` lost against `[a, c]`). No program fixture: a private define after a `this.m()` call needs a non-inlined define on `this` in the constructor body, which the engine does not emit for a base class (defines are inlined before the body) |
| R2 | drop the `Deleg` condition | **measured: killed** by the program fixtures (`hint.js`: F's row `z,a,b` becomes `a,P,b,z`; `f2.js`); predicted: `deleg_present` |
| R3 | take `WritePrivate` from all events, not the leading ones | **redundant under R1's guard** (with a private after the first `DelegM` the function has already returned). Not a mutant to kill; recorded so that nobody counts it |
| R4 | append the leading events after `public` | predicted: `private_first`, `interleaved` |
| R5 | `collect` passes `WritePrivate` through as a name (the spec's "revision-8 behaviour": privates spliced from a delegate) | **measured: killed** by `private-fallback.js` in the default and baseline pipelines, and by the pref-off gate on the protected programs (`FAIL night/private-facts-prefoff: facts differ: < ctor_nslots 136 = 1`; `r4/mutants-4.log`). Predicted: `delegate_private_dropped` |
| R6 | one of the three call sites calls `expand` (three mutants) | predicted: `private-rows-facts.js` or `private-rows-last.js` for the prefix row; `private-facts-mixed.js`'s expected diff for the full and two-phase rows. A survivor gets its fixture added before the task is done |
| R7 | `add_row` without the private rule | **measured: killed**, the three `*_private_position_claims_nothing` tests and nothing else (no program writes a private id's class-view cell today, which is why the rule needs unit tests) |
| R8 | drop `public.is_empty()` | predicted: `privates_only` (`left: [P, Q], right: []`), `privates_only_two_phase` |

## Task 4: `ctor_note_private_add`

**Files:** `build/ctors.rs`, `build/op_objects.rs`; new night tests `private-ctor-hint.js`,
`private-ctor-hint-deleg.js`.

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
// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=L0, 2 types
// |night-test| mir-has=publish_layout
class T { a = 0; #t = 1; b = 2; get t() { return this.#t; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new T(); s += o.a + o.b + o.t; }
assertEq(s, 900);
```

      **Predicted red at this commit:** `mir-has=L0, 2 types` fails (without the note the
      second guard reads `L0, 1 types`). The file holds one class and one constructor, so
      the only `guard.ctor` lines of the dump are that constructor's, and the one with
      `2 types` is the guard after the generic define (review round 1, Codex M4: the
      directive matches a substring of the whole dump, so keep the file to this class).
      The exact dump text (`L0`, the spacing) is taken from the first run; if the file's
      only layout is not `L0`, fix the directive to what one class gives and say so.

      `private-ctor-hint-deleg.js`, the negative case: a private define whose id is
      **not** the row's next entry must not advance the hint.

```js
// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=L0, 0 types
// |night-test| mir-lacks=L0, 1 types
// |night-test| mir-has=ctor.stamp
function helper() { this.z = 1; }
class F2 { #f = 1; constructor() { this.a = 0; helper.call(this); }
           get f() { return this.#f; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new F2(); s += o.a + o.f + o.z; }
assertEq(s, 900);
```

      F2 has an apply delegate, so its row is the public one (`[z, a]` order as the
      expander gives it) and `#f` is in no row; the hint for `this` is the prefix `{}`
      when the define runs. **Measured** (`r3/compiler-mutants/f2.js`): correct code
      keeps `guard.ctor ... L0, 0 types` and a `ctor.stamp`; with the name test and the
      opaque test both removed the guard reads `L0, 1 types` and `ctor.stamp`
      disappears. This file passes before the task (nothing advances the hint yet): it
      is a control at the red commit and N3's killer after. Take the exact directive
      text from the first run, as above.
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
    if si.fields.get(i as usize) == Some(&name) {
        // `name` is a private id (it comes from `private_inits`), so the
        // row's entry `i` is that id and the module's layout has it opaque.
        // The layout exists: every producer of a constructor hint checked
        // `ctor_layout(key)` before setting it (`build/guards.rs:181-186`).
        // A pure read of the cache: `ctor_layout` would fill it, a side
        // effect a debug build alone would have.
        debug_assert!(
            self.ctor_layouts.get(&key).is_some_and(Option::is_some)
                && self.mm.layouts[&crate::ids::LayoutKey::new(key)].is_opaque(i as usize)
        );
        self.ctor_hint.insert(recv.v, (key, n.with(i), t));
    }
}
```

**One condition, not two (review round 1; measured).** The prototype tested both "entry
`i` is this id" and "entry `i` is opaque". Each alone was removed and nothing changed, on
any fixture (N3 alone, N4 alone: outputs identical); both removed is killed by
`private-ctor-hint-deleg.js`. The two are the same fact read from two tables (a row entry
equal to a private id is opaque by construction of the layout table), so keeping both as
conditions means one of them can never be tested. The name equality stays as the
condition, because it is the stronger statement and the one a second producer could
break; the opaque reading becomes a `debug_assert!` on the layout-table invariant. Spec
delta 17.

- [ ] **Step 3: the hint after `publish_this` (new in revision 4; a defect of prototype
      v4 found by the census of review round 2).** The note creates a state the base
      never has: a hint with **every** field of the row on a `this` that is not yet
      published (at the base the last field is an `init_field`, which publishes at
      once, `ctor_set`). Before a call on `this`, `publish_this` (`build/ctors.rs:34-58`)
      emits `ctor.publish`, which at run time stamps such an object; the call's receiver
      is then guarded back to "under construction with all fields" (`ctor_reguard`,
      `build/op_calls.rs:101`), which a published object never is. **Measured on
      prototype v4** with `class Lpriv { x = 1; #y = 2; constructor() { this.init(); }
      init() { this.c = 3; } }`: `ctor.publish`, then `guard.ctor ... L0, 2 types`, then
      the exit at the call, taken 14,100,000 times in 14,100,000 constructions; the base
      takes none (`1b-step0/r4/census4/Lpriv.*.log`). `private-rows-facts.js` (Task 3)
      has this very class and passed: its directives do not see the guard.

      The fix, in `publish_this`, the place that emits the stamp (prototype v5,
      `r4/proto-v5-hint-drop.patch`, 11 lines added, 1 removed):

```rust
            let nfields = u32::try_from(si.fields.len()).unwrap();
            let op = Opcode::CtorPublish(
                si.layout_id,
                nfields,
                crate::wasm::mir::stamp::typed_keep_bits(self.s.ctx, si),
            );
            self.inst(op, vec![t], None);
            // A hint that already has every field (its last was a generic
            // private define, which publishes nothing) describes an object
            // this stamp publishes: no later use may guard it back to
            // "under construction".
            if self.ctor_hint.get(&t).is_some_and(|&(k, n, _)| {
                k == si.layout_id && n == FieldSet::prefix(nfields)
            }) {
                self.ctor_hint.remove(&t);
            }
```

      Dropping a hint is always safe (it is a prediction; without it the next use
      guards nothing and the callee treats `this` as an unknown object). The owner of
      "what the hint says after an op" stays the builder's hint code in `ctors.rs`: the
      note adds the state, `publish_this` ends it. An alternative that publishes at the
      note itself (guard, then `publish_layout`, as `ctor_set` does for a public last
      field) would make `this` a known published object at the call, as at the base;
      it is larger and moves the first stamp of every private-last class from
      `ctor.publish` to `publish_layout`, which Tasks 2 and 3 test. Not taken; say so
      if the head's numbers for the L shape argue for it.

      **The test:** add `// |night-test| mir-lacks=L0, 2` to `private-rows-facts.js`
      in this task's red commit. The directive has no `types` suffix (review round 3,
      Claude L3): `guard.ctor` prints `L{key}, {n}` and appends ` types` only when the
      hint has TYPES (`mir/print.rs:597-602`), so the longer text would pass with the
      defect present if the hint had no TYPES; `L0, 2` matches both forms and nothing
      else in this one-class dump (`ctor.publish` prints `0, 2, ...` with no `L`; the
      result type prints `obj{L0 types constructing(2)}`). It passes at the red commit
      (before the note the guard reads `L0, 1`): a control. After Step 2 alone it is
      red; record that run, then add the fix. **Measured on the file that will land**
      (review round 3, Codex; `r5/fx/private-rows-facts.js`, with the pin): on prototype
      v4 it fails in the strict AOT tier with `the compiled module still contains L0, 2`
      and nothing else (status 1, `r5/mutant-N5-night-aot.log`), and the dump shows the
      order in L's constructor, the only function with a `guard.ctor`: `guard.ctor v9
      L0, 0 types`, `ctor.publish v22 0, 2, ...`, then `guard.ctor v60 L0, 2 types -> ok
      b15(v31: obj{L0 types constructing(2)})` (`r5/mutant-N5-rows-facts.mir`); on v5 the
      second guard is gone and a second `ctor.publish` stands in its place
      (`r5/v5-rows-facts.mir`), green in the four tiers. At the base the file fails on
      its other three directives and passes this one (the control). **Measured in
      revision 4** (as a separate file with the same class,
      `r4/fx/private-ctor-hint-call.js`): on prototype v4 the file fails in the strict AOT tier (`the compiled module still contains L0, 2 types`: the dump has `ctor.publish` and then `guard.ctor v60 L0, 2 types`; `r4/v4-new-aot.log`); green on v5 in the four
      tiers. The observable itself, "no exit per construction", is the census of Lpriv
      in Measurement: **0 exits taken on v5** (`census5/Lpriv.p1b.log`), 1 on v4. The
      finished object's word does not show the defect: it is `00030003` on v4 and on v5
      (stamped with the prefix row, SLOTS and TYPES; the public twin: `000b0002`),
      `00020003` under `--pipeline baseline` on v5; at the base `00060003` and
      `00000004`.

      **Run again on v5:** the 148 base night tests and the six new files, 0 failed in each of the four tiers (`r4/v5-*.log`); the gate in both modes and on the protected programs, status 0 with the counts of Verification 6 and 7 (`v5-gate-*.log`); the expected-diff control (33 lines); `test-layout-table.py`, 105 passed; the fixtures of revisions 2 and 3 against their goldens (`addcheck`, `d6m`, `matrix`, `own3`, `own4`, `readers`, `vouch`: identical; `words` differs from revision 2's golden only where revision 3's privates-only rule made its class `O` rowless); the `night-compiler` lib tests, 160 passed (`v5-recheck.log`). **Not run again on v5:** the mutants, the doctored-dump controls, and run 4 as a whole (eight of its programs were, `timing4-fix5.log`).
- [ ] **Step 4:** green in both lanes; fmt, clippy, tests.
- [ ] Commit `feat: the constructor hint advances past a generic private define`.

**Security note.** The hint is a prediction. The private id comes from the scanner's
reading of the bytecode, never from the run-time key; the next use is a `guard.ctor` on the
actual word, whose field bit the runtime sets only in D6. Nothing here trusts a guest value.

**Mutants.**

| # | Mutant | Result |
|---|---|---|
| N1 | call site removed from `op_objects.rs` | predicted: `private-ctor-hint.js` (`L0, 2 types`) |
| N2 | `n.with(i + 1)` | predicted: the same directive, or a builder assertion |
| N3 | drop `si.fields.get(i) == Some(&name)` (any private define advances) | **measured on the prototype's two-condition form:** alone it survives (the opaque test stands in for it); with the opaque test also gone it is killed by `private-ctor-hint-deleg.js` (`L0, 0 types` becomes `L0, 1 types`, `ctor.stamp` disappears). In the planned one-condition form N3 **is** that joint mutant: required kill, by that file. It survived the first fixture tried (`hint.js`, class F with row `[z, a, b]`): there the hint is not a prefix when the define runs, so `as_prefix` already returns. The fixture must have the define first |
| N5 | drop the hint removal in `publish_this` | **measured: this is prototype v4.** Killed by `mir-lacks=L0, 2` in `private-rows-facts.js` (revision 5, the file that will land), and by the census of Lpriv (one exit per construction) |
| N4 | (the opaque test) | no longer a condition: a `debug_assert!`. Its mutant in a debug build is "assert removed", which no test can see; said here so that it is not counted as covered |

## Task 5: the runtime's D6 and D9

**Files:** `NightLayoutTable.h`, `NightRuntime.cpp`; `layout_table_test.cpp`,
`scripts/test-layout-table.py`; night tests `private-add-check.js`,
`private-stamp-matrix.js`, `private-stamp-keyless.js`. Two red/green pairs, D6 first, so
that the matrix's positive rows are red for D9 and not for a missing precondition (review
round 1, Claude L2, Astra M5). **Measured:** this C++ compiled as written and the fixtures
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

### What a key proves (the provenance contract of D9; review round 1, Codex M3)

D9 admits a word because of its key. What the key and the bits beside it establish, and
what they do not, measured where a program can show it:

1. **A constructing word with key K says where the object was allocated, not which
   constructor runs.** The word is written at the `new` site the compiler predicted for
   row K (`NightOps.cpp:701-711`; baseline `op_control.rs:76-86`). A site predicted as
   class `C` and called with another callee gives that callee's `this` C's key.
   **Measured, identical in the default and the baseline pipeline** (`r3/fx/mis.js`:
   `function mk(i) { return new K(i); }` warmed up with `K = C`, row `[P, a]`, then
   `globalThis["K"]` set to another class):

   | Callee run under C's key | Word in its constructor and after | Reading |
   |---|---|---|
   | `class F { constructor(i) {} }` | `800b0000`: constructing, C's key, set 0, SLOTS | the opaque slot is empty and stays empty; the object is never stamped (no stamp for F's site, and `NightSlotsCovered` would refuse) |
   | `class G { #q = 0; constructor(i) {} }` | `800b0001`: constructing, C's key, **set `0b1`, SLOTS kept** | G's `#q` landed at slot 0, C's opaque slot: D6 is occupancy, not identity. Never stamped either (set `0b1` of two) |
   | G under `T`'s key, row `[a, P, b]` | `80050000`: SLOTS **cleared** | the spec's "foreign private first" case (6.4): the private lands at slot 0, a named entry |
   | `function mkp(Kp, i) { return new Kp(i); }` with the callee as a parameter | word 0 | a site with no single prediction gives no key |

2. **A live SLOTS bit under key K says: every add so far that landed below the extension
   bound of row K was one the check accepts.** Precisely (`NightAddPropCheck`,
   `NightRuntime.cpp:7776-7848`): an add at a slot at or past the bound returns at once
   and is not looked at (`:7784-7787`); below the bound, a name of the own row at its own
   slot keeps SLOTS and, while constructing, sets its field bit; a private-named property
   at an opaque slot of the own row does the same (D6); a name some extension predicts
   at exactly that slot, in a fixed slot, keeps SLOTS; an unpredicted name past the own
   row of a stamped word keeps SLOTS and marks the word advance-ineligible. **Every other
   add below the bound clears SLOTS**, in particular every add at an own-row position
   that is not the row's entry for it. Revision 3 wrote "any other add clears SLOTS",
   which is true only of own-row positions (review round 2, Codex, Astra, Claude nit).
3. **Coverage says there is no hole**: the helpers and the inline arm stamp only when the
   object's slots below the row's length all hold properties (unchanged, 1a).
4. **A stamp does not need SLOTS, so a stamp alone proves little.** The helpers and the
   exact inline arm check ownership (D9) and coverage, then write the layout id with
   whatever validity bits the word still has (`NightClosedIfExact`,
   `NightRuntime.cpp:5634-5642`: `w0 & keepBits`; `lower/stamps.rs:87-91`). An object
   whose SLOTS was cleared during construction is still stamped, without SLOTS.
   **Measured:** the D6m receivers end as `00010003` (the public row `[a, b]`) and
   `00010002` (the opaque-bearing row `[P, a]`, its own key): stamped, TYPES, **no
   SLOTS**, and the second holds `#p`, the foreign `#s` and then `a` at slot 2
   (`r3/fx/d6m.gold`); the unresolved fallback constructors are stamped without SLOTS
   too (Task 3 Step 6). So the contract is about **the stamp and a live SLOTS bit
   together**: an object stamped with opaque-bearing row K **whose word has SLOTS** has,
   at every named slot of the row, the property of that name, and at every opaque slot
   **some** private-named data property. Without SLOTS the id says only that an object
   constructed under K's key, covering K's length, was published; nothing about what is
   where. With SLOTS it still does **not** say which private name an opaque slot holds,
   nor that K's own constructor ran. Slice 1 has no reader of an opaque slot and no
   claim on one (Task 3's row-mask rule), and every by-slot read the compiler emits
   requires SLOTS (Task 6 lists them), so nothing relies on more. A reader added by
   slice 2 must test SLOTS as every by-slot reader does, and must not take the row as
   proof of the private's identity (follow-up 10). D9 itself is unchanged by this
   wording.
5. **What D9 rejects, tested at the boundary** (the C++ cases and the matrix below): for
   an installed opaque-bearing row, every word that is not constructing with that row's
   own key: keyless, a prefix's key, another row's key, any stamped word, the key's bits
   without the sentinel, a row whose id has no twelve-bit key.
6. **What D9 does not check, and whose it is.** `layoutId` out of range or without an
   installed row: returns true, the helpers' own gates decide (unchanged). `nFields`
   against the row's length: both come from compiled code, which is trusted compiler
   output and not a guest value; the helper's coverage test uses `nFields`. A call with
   `nFields` shorter than an opaque-bearing row's length is not reachable from a guest
   and not from the test hook either (**measured**, `r3/fx/prov.js`: `nightTestStamp`
   throws for `nFields` other than the row's length, for bits it may not keep and for an
   id out of range; with the right length and one property too few the helper leaves the
   word unchanged). Whether D9 should compare `nFields` with the row's length anyway is
   open choice 7; not planned.
7. **Snapshots.** The snapshot tool stamps no opaque-bearing row (1a's
   `private_rows_are_never_stamped`), so a restored heap has no stamp that D9 did not
   admit at run time. That is unit-tested only: the snapshot flow's shell has no
   `nightClassWord` (measured, Verification 8).

- [ ] **Step 1: red (D6, night test).** `private-add-check.js`, `lane-marker=required`,
      AOT-lane assertions under `if (aot)` as in `test-hooks.js`, with its word helpers
      (`SENTINEL 0x80000000`, `SLOTS 0x20000`, `ADV 0x40000`, `key = (w >>> 18) & 0xfff`,
      `id = w & 0xffff`). **This file asserts SLOTS, the field set, the key and
      eligibility only. It asserts nothing about TYPES**: TYPES after a generic define is
      Task 6's (the prototype the words below come from already has the vouch, so its
      TYPES bits are not this task's evidence). Words are compared after masking TYPES
      out. **Measured on the prototype** (`fx/words.js`, `fx/addcheck.js`, `r3/fx/d6m.js`,
      `r3/fx/mis.js` and their goldens):

      | Case | Program | Observed, prototype | Base (red today) |
      |---|---|---|---|
      | own row, first | `class C { #p = 0; constructor(i) { w = nightClassWord(this); this.a = i; } }` | `w`: constructing, key of `C`, SLOTS, field set `0b1` | SLOTS already clear |
      | own row, middle | `class T { a = 0; #t = 1; b = 2 }`, the finished object | stamped, SLOTS | no SLOTS |
      | **foreign private on a public row, still constructing** (D6m's first killer) | `class A2 { constructor(i) { if (probe) probe(this); this.a = i; this.b = i; } }`; the probe runs `new S(o)` (`class B { constructor(o) { return o; } }`, `class S extends B { #s = 0 }`) before the first public write | before: constructing, A2's key, set 0, SLOTS. After: **SLOTS cleared**, set 0 (`800f0000` to `800d0000`). The finished object has `a`, `b` and `#s` | the same: a control that D6 did not widen |
      | **foreign private after the own private, still constructing** (D6m's second) | the same probe in `class C { #p = 0; constructor(i) { if (probe) probe(this); this.a = i; } }` | before: set `0b1`, SLOTS. After: **SLOTS cleared**, set `0b1` (`800b0001` to `80090001`): slot 1 is `a`'s, a named entry | control |
      | foreign private first (spec 6.4) | G under T's key, the misprediction route of "What a key proves" | SLOTS cleared | control |
      | occupancy, not identity | G under C's key, the same route | SLOTS kept, set `0b1`; asserted as the documented behaviour, with the comment that slice 2 must not build on it | SLOTS clear |
      | private past the own row of a stamped word | `o = new A(1)` stamped `[a]`, a third class installs `[a, P]`, `new S(o)` | SLOTS kept, **advance-ineligible** | the same: a control; its mutant is D5 |
      | foreign private on a stamped `[P, a]` | `new S(o)` on a finished `C` | SLOTS kept, **still eligible**, CLOSED cleared: slot 2 is at the bound, the fast path returns. The same with the extension `[P, a, b]` installed and `b` added first | control |
      | second define of the same private | `new S(o)` twice | `TypeError`, word as after the first | control |
      | array and function receivers | `new S([])`, `new S(function () {})` | no class word claims, field readable | control |

      Revision 2 said the foreign-private-while-constructing cases and "foreign private
      first" are not expressible because no user code runs between allocation and the
      inlined defines. **Wrong** (all three reviewers): the receiver does not have to be
      one whose own class has privates, and a probe before the first *public* write is
      enough. The misprediction rows use `globalThis["K"] = ...` after the warm-up; they
      were measured in the default and baseline pipelines, not under `--mir-stress 3`:
      run that tier at execution, and if the word there differs, guard those two rows by
      the observed precondition (`constructing(w) && key(w) === key of C`) and say so.

      **In the MIR tier a probe after the constructor's last field sees a stamped word**
      (`publish_this` runs before `this` escapes), so the in-constructor rows probe
      **before** the first public write.

      **Which rows are in the file at this step, and the tiers (review round 2, Claude
      M3).** Three rows need a *finished, stamped* object of a private-bearing row: "own
      row, middle", "foreign private on a stamped `[P, a]`" and "second define of the
      same private". In the MIR pipelines such an object is stamped by the compiler's
      exact arm (Task 2), with or without the runtime's D9. Under `--pipeline baseline`
      its first stamp is the runtime helper, which 1a's blanket rule still refuses until
      Step 5. **Measured** with that rule put back (mutant D4, `r4/mutants-4.log`): in
      the baseline pipeline the finished objects of `T { a = 0; #t = 1; b = 2 }` and
      `C { #p = 0; constructor(i) { this.a = i } }` are `800a0007` and `80070003`, still
      constructing; in the default pipeline they are stamped (`000b0002`, `000b0001`).
      So those three rows are **not** in the file at Step 1: they are added in Step 4,
      with the D9 red set. The other rows (constructing words and public-row receivers)
      do not depend on a helper stamp.

      **Red at this commit:** "own row, first" and "occupancy" fail in every compiled
      tier (SLOTS clear at the base, measured as mutant D7); the others pass and are
      killed by D5 and D6m. Record the failing run. Commit.
- [ ] **Step 2: implement D6**; `private-add-check.js`, with the rows it has at this
      step, green in both lanes and in the four tiers. Commit
      `feat: a private add at an own-row opaque slot keeps SLOTS`.
- [ ] **Step 3: red (D9, C++ unit).** Change the declaration to three parameters with the
      stub body of 1a's refusal (ignore `word`), pass `w0` at both call sites, and replace
      the two cases with the prototype's, which compile and pass (`Installed()`'s rows are
      `[a, b]`, `[P, a]`, `[a, P, b]`, `[]`; `CtorWord(k)` is the file's helper):

```cpp
  // (in the named-rows case) A named row is not this predicate's to refuse,
  // whatever the word: keyless, another row's key, stamped.
  for (uint32_t w : {CtorWord(0), CtorWord(1), CtorWord(2), uint32_t(2)}) {
    CHECK(NightRowStampAllowed(rows, 0, w));
    CHECK(NightRowStampAllowed(rows, 3, w));
    // An id with no installed row is not this function's to refuse.
    CHECK(NightRowStampAllowed(rows, 4, w));
    CHECK(NightRowStampAllowed({}, 0, w));
  }
void stamp_opaque_row_own_key_only() {
  const auto rows = Installed();
  const uint32_t kSlots = 0x0002'0000, kRanges = 0x4000'0000;
  // D9. Rows 1 ([P, a]) and 2 ([a, P, b]): an opaque entry first or not.
  // The word constructing with the row's own early key, whatever its
  // validity bits and its set of fields.
  CHECK(NightRowStampAllowed(rows, 1, CtorWord(2)));
  CHECK(NightRowStampAllowed(rows, 1, CtorWord(2) | kSlots | kRanges | 3));
  CHECK(NightRowStampAllowed(rows, 2, CtorWord(3)));
  // Keyless.
  CHECK(!NightRowStampAllowed(rows, 1, CtorWord(0)));
  CHECK(!NightRowStampAllowed(rows, 2, CtorWord(0) | kSlots));
  // Another row's key: a prefix's ([a, b] is not one, [a] would be; the
  // predicate does not look), and the neighbour's.
  CHECK(!NightRowStampAllowed(rows, 2, CtorWord(1)));
  CHECK(!NightRowStampAllowed(rows, 1, CtorWord(3)));
  CHECK(!NightRowStampAllowed(rows, 2, CtorWord(2)));
  // A stamped word: of another row, of the row itself, and one whose
  // key-field bits spell the own key without the sentinel.
  CHECK(!NightRowStampAllowed(rows, 2, 1 | kSlots));
  CHECK(!NightRowStampAllowed(rows, 1, 2 | kSlots));
  CHECK(!NightRowStampAllowed(rows, 1, CtorWord(2) & 0x7FFF'FFFF));
  // The key is twelve bits: RANGES (bit 30) above it is not part of it.
  CHECK(!NightRowStampAllowed(rows, 1, CtorWord(0) | kRanges));
}
void stamp_opaque_row_unrepresentable_key() {
  // A row whose id has no early key (D10: id + 1 does not fit twelve bits):
  // no word may take it, and a key equal to id + 1 modulo the field does not.
  std::vector<std::vector<uint32_t>> rows(0x1002, std::vector<uint32_t>{0});
  rows[0x0FFF] = {kLayoutOpaque | 0, 0};
  rows[0x1001] = {kLayoutOpaque | 0, 0};
  CHECK(!NightRowStampAllowed(rows, 0x0FFF, CtorWord(0)));
  CHECK(!NightRowStampAllowed(rows, 0x0FFF, CtorWord(0xFFF)));
  CHECK(!NightRowStampAllowed(rows, 0x1001, CtorWord(2)));
  // The named row beside them is not refused.
  CHECK(NightRowStampAllowed(rows, 0x1000, CtorWord(0)));
}
```

      `EXPECTED` goes from 104 to 105 (one case replaced, one added; measured: `105
      passed`). **Predicted red:** `stamp_opaque_row_own_key_only` fails at its first
      `CHECK` (the stub refuses every opaque row); `stamp_opaque_row_unrepresentable_key`
      passes on the stub and **must be shown red on mutant D3** (measured: D3 fails this
      case and nothing else; the comparison is on the unmasked `layoutId + 1`).
- [ ] **Step 4: red (D9, night tests).** `private-stamp-matrix.js`: rows b, d, e, f of
      1a's six routes, each with the word asserted before the hook call (as a separate
      assertion with its own message, so that a failed precondition cannot be read as a
      refused stamp) and the slot count checked. `private-stamp-keyless.js`: rows a and
      c. **Measured on the prototype, AOT lane: all six outcomes as the table says**
      (`fx/matrix.js`, golden `fx/out/`):

      | # | Helper | Target | Receiver before the call | Observed | Kind | How the receiver is made (measured) |
      |---|---|---|---|---|---|---|
      | a | stamp (4 args) | `[P, a]` | constructing, key 0, two properties (`80000000` after its adds) | word unchanged | negative | **a function constructor that has a row, reached through a polymorphic `new` site**: `function mk(K, i) { return new K(i) }` called with two different constructors gives the object `c0030000` (constructing, key 0); two adds from a probe at the top of the constructor leave `80000000` |
      | b | stamp | `[P, a]` | constructing, key of `[P, a]`, set `0b11`, SLOTS | stamped `[P, a]`, SLOTS | positive control | `class C { #p = 0; constructor(i) { probe(this); this.a = i } }`: the probe runs **before** `this.a`, adds `a` itself with `Object.defineProperty`, checks the word and calls the hook |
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

      **The keyless receiver and the tiers (review round 1: no unsupported runner
      directive).** The runner has no pipeline-skip directive and rejects unknown ones.
      Measured: the keyless constructing receiver exists in the strict AOT tier and
      under `--pipeline mir --mir-stress 3`; under `--pipeline baseline` the same object
      has word 0. So a and c live in their own file, which reads the receiver's word and
      runs both rows when it is `constructing && key === 0`, runs neither when it is
      exactly 0, and **fails on any third state**. Its weakness, stated: a regression
      that made the word 0 in the AOT tier too would skip the rows silently. What covers
      it: mutants D4a and D4b are **required kills in the strict AOT tier at execution**
      (measured on the prototype: D4a is killed by a and only a), which shows the rows
      ran there; follow-up 11 (a pipeline marker for tests) would let the file assert it.
      Rows b, d, e, f hold in every tier as written.

      **Red at this commit, for D9:** b and d, in every compiled tier. Their
      preconditions hold since Step 2 (SLOTS, set `0b11`), so what fails is the stamp
      itself, refused by 1a's blanket rule (measured as mutant D4). a, c, e, f pass and
      are killed only by their mutants. **And the three stamped-receiver rows added to
      `private-add-check.js` in this step are red under `--pipeline baseline` only**
      (the object is still constructing there, measured above) and green in the MIR
      pipelines; record the baseline tier's failing run for them. Commit red.
- [ ] **Step 5: implement** D9 (header, two call sites, the comments).
- [ ] **Step 6:** `python3 scripts/test-layout-table.py` (105); the three night tests
      (`private-add-check.js` now with all its rows) in
      both lanes; all night tests in the four tiers; fmt, clippy.
- [ ] Commit `feat: opaque rows stamp on their own key`.

**Mutants (measured on the prototype; run each again in `build-p1b` on the branch).**

| # | Mutant | Killed by (measured) |
|---|---|---|
| D1 | `NightRowStampAllowed` returns true for every row | C++ (2 cases fail); matrix a, c, e, f |
| D2 | the predicate omits the sentinel test | **C++ only** ("own key's bits without the sentinel"); the matrix is unchanged: no JavaScript receiver has a row's key bits without the sentinel |
| D3 | the key comparison masks `layoutId + 1` to 12 bits | C++ `stamp_opaque_row_unrepresentable_key` only |
| D4 | 1a's blanket refusal kept (the stub) | C++ own-key case; matrix b, d |
| D4a | call site: `night_runtime_ctor_stamp` does not ask | row a, and only a. **Required kill in the strict AOT tier** |
| D4b | call site: `night_runtime_ctor_restamp` does not ask | rows c, e, f. **Required kill; c in the strict AOT tier** |
| D4c | call site: the helpers pass `0` instead of `w0` | matrix b, d |
| D5 | D6 also accepts "some extension row has an opaque entry at this slot" (the spec's control, `:1112`) | `private-add-check.js`, "past the own row of a stamped word": the object stays eligible |
| D6m | D6 sets `pos` for any private add inside the row (drops the opaque test) | **killed, required** (revision 2 recorded it as a survivor: wrong). `r3/fx/mutants-3.log`: on the public row the word becomes `800f0001` (SLOTS kept, field bit 0 set for a property the row does not have) against `800d0000`; on `[P, a]` it becomes `800b0003` against `80090001`. Rows "foreign private on a public row" and "after the own private" |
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

      **TYPES assertions live in this task** (review round 1, Astra M5): every TYPES bit
      that Task 5's fixtures masked out is asserted here, in `private-vouch.js`, on the
      same shapes: the constructing word after the inlined define, the finished `[P, a]`
      and `[a, P, b]` objects, and the D6m receivers, whose word keeps **TYPES without
      SLOTS** (`800d0000`). That state is not new: at the base a vouched
      `Object.defineProperty` of an unpredicted name on a constructing typed object gives
      it (`r3/fx/tws.js` on `build-prk`: `80070000` to `80050000`, finished `00010001`).
      The spec (6.4, and "not audited" in its section 10) asks whether any reader takes
      TYPES as licence for a by-slot read. **Read for this plan, runtime and compiler
      (review round 2, Codex: revision 3 missed the compiler's spelling of the bit,
      `CLASS_WORD_SHALLOW`).** A reading, not a test; the fixture pins the word, not
      the absence of a reader.

      *Where a TYPES-only claim can arise: reuse, not production* (corrected in
      revision 5 and again in revision 6: review rounds 3 and 4). Two things have to be
      kept apart: the run-time **word** with TYPES and without SLOTS, which exists
      (measured above), and a MIR **claim** of that shape, `Ty::Obj(keys, true, false)`.

      *No producer of the claim was found on the builder's paths.* Every place that
      makes a `Ty::Obj`:
      - the `this` guard of a constructor: `Ty::Obj(keys, types, true)`
        (`build/guards.rs:219-221`);
      - a published `this` after its last field: `(t, true)` (`build/ctors.rs:335`);
      - the method-call receiver guard: `(gt, gs) = (types, true)` for a typed receiver
        and `(false, false)` otherwise (`build/props.rs:855-858`, `:876`); revision 4
        named this guard as the producer, which it cannot be;
      - `proven_recv`'s re-guard: `Ty::Obj(keys, t, site.slotted)`
        (`build/elems.rs:146-151`), taken for a hinted receiver (`t` false) or for a
        receiver without SLOTS at a slotted site (`slotted` true), so `(false, _)` or
        `(_, true)`;
      - the entry type of an inlined callee and a call's receiver type, which pass on
        the caller's flags (`build/entry.rs:355`, `build/op_calls.rs:132`); the meet of
        two slots and the join of two claims, which AND each flag
        (`mir/build.rs:173`, `mir/types.rs:515-523`) and so cannot make `(true, false)`
        from inputs that are not already that;
      - `guard.ctor`, `new_this.init`, `init_field`, `publish_layout` and escape
        analysis: `slots: true` (`GuardCtor` at `mir/ops/signature.rs:418-430`,
        `NewThisInit` at `:1002-1032`, `InitField` at `:1135`, `PublishLayout` at
        `:1171`, `mir/pea.rs:544-550`).
      The typed-site guard `guard_layout_or` (`build/guards.rs:278-303`) would make the
      claim from a site with `types: true, slotted: false`, and `GuardLayout { keys,
      types, slots, closed }` tests exactly the bits asked for
      (`lower/inst_construct.rs:159-176`); but the only site with `slotted: false` is the
      named site, and a named site never reaches that guard (next paragraph). So the
      claim is **representable** (the type says it is meant: "`SLOTS` ... independent of
      `types` (a type claim holds by name); an access with a slot prediction needs it,
      one without reads through an IC", `mir/types.rs:486-498`) and no reachable
      producer of it was found in the builder. This is a reading of the producers
      listed, not a proof that none exists elsewhere.

      *The named site consumes a claim; it does not produce one* (review round 4,
      Codex: revision 5 called it the producer). `named_site` applies only to a receiver
      that is already `Ty::Obj(keys, true, _)`, takes the receiver's own key range and
      returns `TypedSite { types: true, slotted: false, .. }` (`build/props.rs:696-748`;
      a slotted site sets `slotted: true`, `:788`). Both property callers try
      `proven_recv` before any guard (the get at `build/props.rs:288-292`, the store at
      `:424-432`), and for a named site it always returns the existing receiver: the key
      range is the receiver's, and `slots || !site.slotted` holds because the site is
      not slotted (`build/elems.rs:123-147`). So the access reuses whatever claim the
      receiver has, with or without SLOTS, and emits no guard. If a TYPES-only claim
      did reach it, this is where it would be consumed, and safely:
      - the access lowers through the inline cache: `field_op` keeps the slot only
        with the SLOTS claim (`slot.filter(|_| claim.slots)`, `lower/props.rs:277`, in
        `:249-277`), and a named field has no slot prediction in any case;
      - a later access at a **slotted** site on the same receiver does not reuse a
        claim without SLOTS: `proven_recv` then emits a fresh `GuardLayout { types: t,
        slots: true }` (`build/elems.rs:146-158`), which a word without SLOTS fails;
      - a slot op is not formed from it: `slot_of` begins `o.layout.filter(|c|
        c.slots)?` (`mir/ops/signature.rs:268`);
      - a constructor's `this` is never such a value: `GuardCtor` asks for
        `CLASS_WORD_SLOTS`, plus `CLASS_WORD_SHALLOW` when typed
        (`lower/inst_construct.rs:199-212`).

      So the lowering conclusion does not depend on whether the claim has a producer:
      a by-slot access needs the SLOTS claim. That claim is either established by a
      guard on an existing word (`guard.ctor`, or the re-guard of an existing receiver
      at a slotted site), which tests the word's SLOTS bit and so rejects a
      TYPES-without-SLOTS word, or carried by construction: `new_this.init` gives a
      constructor's `this` `slots: true` on a successful allocation, `new_object`
      separately gives a fresh literal object `slots: true` with no field yet
      initialized (`signature.rs:1211-1227`), and
      `publish_layout` carries that proof into the published value and keeps the SLOTS
      bit in the word (`wasm/mir/build/ctors.rs:334`, `wasm/mir/lower/inst_construct.rs:226-247`; round 5,
      Codex and Astra). Neither route yields a by-slot access on a word whose SLOTS bit
      is clear.

      *Every consumer of the claim, and where a by-slot access requires SLOTS* (every
      use of `CLASS_WORD_SHALLOW` under `compiler/src` and of `kWordTypes` under
      `runtime/` is a guard mask, a keep mask, a writer or a row below; the baseline
      tier reads neither: review round 3, Claude).

      | Consumer | What it does with TYPES alone | Where SLOTS is required for the slot |
      |---|---|---|
      | `load_field`/`store_field` lowering (`lower/props.rs:249-287`) | finds the slot through the site's inline cache, by name; the value is of the field's claimed type | `slot.filter(\|_\| claim.slots)` at `:277`: the direct load or store is taken only with the SLOTS claim |
      | `load_slot`/`store_slot` (`mir/ops/signature.rs:1086-1112`, lowering `lower/inst_fields.rs:14-33`) | not formed | `slot_of` begins `o.layout.filter(\|c\| c.slots)?` (`signature.rs:265-283`); loop promotion (`mir/promote.rs:52-69`) only rewrites existing slot ops |
      | `load_field`'s result type (`signature.rs:1071-1085`) | the field's claim, by name | no slot involved |
      | `named_site` (`build/props.rs:696-701`) | a typed access by name through the IC | no slot involved |
      | escape analysis (`mir/pea.rs:546`) and `ctor_layout`'s typed flag (`build/ctors.rs:200`) | read the alloc word's TYPES bit to type a virtual or constructing object | their slot accesses are `load_slot`/`store_slot` or `init_field`, under SLOTS or the constructing state |
      | the keep masks passed to helpers (`lower/inst_calls.rs:121`, `lower/props.rs:729`, `lower/inst_construct.rs:208`, `:236`, `mir/stamp.rs:40`, `:166`) | masks of bits to keep in `w0 & keepBits`, not claims | SLOTS is in the mask and survives only if the word has it |
      | the guard-miss census (`lower/guards.rs:59`) | reads the TYPES bit of the word to classify a miss | no slot read |
      | the store choke `drop_types` (`lower/stamps.rs:314-349`) | clears the bit on a store that breaks the claim | no slot read; it is the writer that keeps the by-name claim true |
      | runtime: `DefineKeepsTypes`, `DemotedForMir`, the census traces | decide whether a define or store keeps or drops TYPES | no slot read |

      So each by-slot read or write in compiled code is conditioned on the SLOTS claim or
      on the constructing state, and a TYPES-only word reaches typed access **by name**
      only. What TYPES-without-SLOTS then relies on is that each named field still holds
      a value of its claimed type; a foreign private add does not touch a public field's
      value, and the store choke guards every later store. Not audited: the baseline
      tier's inline caches beyond what `docs/BASELINE.md` says of them, and any reader
      outside `compiler/src/wasm` and `runtime/`.

      `private-ctor-path.js`: the end-to-end acceptance, checked by the census in
      Verification, and here by the word: `class Priv { #x = 0; #y = 1; constructor(a, b)
      { this.a = a; this.b = b; } }`; after 300 constructions in the AOT lane the last
      object is stamped (not constructing), `id` nonzero and equal for two instances, and
      **it has SLOTS and CLOSED as the public twin `Pub` has, and TYPES whenever `Pub`
      has TYPES** (measured in the AOT tier: `000b0002`, id 2, SLOTS, TYPES, CLOSED; base
      `00000002`). The same for a private-last class and for `[a, P, b]`. A privates-only
      class has word 0 before and after (the privates-only rule): assert that, as the
      test of the rule end to end. The TYPES assertion is an implication and not an
      equality because under `--pipeline baseline` Priv is `SLOTS TYPES CLOSED` while Pub
      is `SLOTS CLOSED` (measured; revision 2's "neither class has TYPES there" was
      wrong).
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
      `JS_ValueToId`), never on the scanner's prediction (spec section 7).

      **Why its own predicate and not `PlainStore` (review round 1, Claude L4; rebutted
      with a measurement).** `PlainStore` (`NightRuntime.cpp:2373-2406`) owns "a plain
      *set* runs no JS", and for that it walks the prototype chain (a setter or a proxy
      up the chain matters to a set). A *define* consults no prototype, so the vouch's
      statement is a different one: "a define that adds an own data property to an
      extensible plain object runs no JS". Built on `PlainStore`
      (`id.isPrivateName() && PlainStore(o, id) && lookupPure(id).isNothing()`) the
      fixtures are unchanged, but every private define pays the walk. **Measured again in revision 4 with the log
      kept** (review round 2, Claude L3; `1b-step0/r4/timing4-variant-plainstore.log`
      against the control `timing4-variant-gold.log`, six passes each, median of
      bests): Priv 481.0 ns against 407.2, P2 349.6 against 290.6, W3priv 455.9 against
      398.6, so **about 29 to 37 ns per define** (revision 3 wrote "about 28" from a run
      whose log was not kept). The two runs are unpaired; the base build's drift between
      them is under 2% (Measurement). So the four conditions stay as the define's own
      predicate, with this comment at the site; the owner table names it. The spec's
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
| V3 | drop `isExtensible()` | **survives**: a non-extensible object has no class word to lose, so the word cannot show it. A stated coverage limit, acceptable only with Step 1's reading of the pinned engine path. The condition stays: it is the statement of what that path was read for |
| V4 | drop the `lookupPure` condition | **survives**, as predicted (a second define throws before the helper). Stays for the same reason; open choice 6 touches its cost |

## Task 7: reader fixtures and the per-loop mutants (tests only)

**Files:** `tests/jit-test/night/private-readers.js` (the two extension loops),
`private-readers-own-add.js`, `private-readers-own-table.js` (the two own-row loops),
`private-no-prefill.js`. This task carries items 2, 3 and 4 of "What 1b must add" of 1a's
plan. All four per-loop fixtures are built and each kills its mutant (measured). Revision
2 said the two own-row ones could not be built; "Own-row loops" below says what was wrong.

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
Each committed file must begin the same way (`nightTestLane()` first) and hold **one
private-bearing row family only**, so that its private id has `k = 0` and the alias is
`nightTestLane`; that is why the own-row fixtures are separate files. Each re-proves its
alias by its mutant going red. Known weakness, to record in the file's header: a later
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

**Own-row loops: two fixtures (measured; review round 1, Codex H2 and Astra H3).**
Revision 2 argued that an own-row mutant needs an empty opaque slot, that no such state
occurs, and that the mutants are therefore equivalent. The argument was unsound: neither
loop needs a hole. The own-row *search* of the add check runs for every add on a receiver
with a row, and the own-row loop of the slot table contributes pairs for every table of
that row. Both fixtures use a two-phase class whose stamped row is `[P, a]`:

- *Add check, own-row search* (`private-readers-own-add.js`, mutant L4).
  `class C4 { #p = 0; constructor(i, f) { this.a = i; if (f) this.init(); } init() { this.b
  = 1; } }`: rows `[P, a]` (stamped) and the extension `[P, a, b]`. On a finished
  `new C4(1, false)`, define the alias: it lands at slot 2, inside the extension bound.
  (The mechanisms in these two items are the reviewers' derivations from the code; the
  outcomes are measured.) Correct: no row predicts it there, SLOTS is kept and the word goes
  **advance-ineligible**. Mutant: the own row's opaque entry at position 0 reads as the
  alias, a false own-row match at `pos 0` with `slot 2`: **SLOTS cleared** (`00000001`).
  Controls on siblings: `b` stays eligible (the extension search runs), `zz` goes
  ineligible with SLOTS kept (so the alias line differs from the mutant's by SLOTS, not
  by eligibility).
- *Slot table, own-row loop* (`private-readers-own-table.js`, mutant L3).
  `class C5 { #q = 0; constructor(i, f) { this.a = i; if (f) this.init(); } init() { this.b
  = 1; this.nightTestLane = 2; } }`: the extension `[P, a, b, alias]` predicts the alias
  at slot 3. On a finished `new C5(1, false)`, define the alias **first**: the table
  places it at slot 3 and the word stays SLOTS, **eligible**; then `b` at slot 2. Mutant:
  the own-row loop adds the pair (alias, 0) first, which shadows the extension's (alias,
  3): the alias is not placed at 3 and the word goes **advance-ineligible**. Control: a
  sibling with `b` first, then the alias.

Measured (`r3/fx/own3.js`, `own4.js`, goldens, `mutants-3.log`), strict AOT and
`--pipeline baseline` alike: L4 changes `own4`'s alias line and nothing else in it; L3
changes `own3` and leaves `own4` unchanged; L4 also changes `own3` (SLOTS cleared on all
three lines: the false match fires there too), which is allowed, since both are own-row
loops; L1 and L2 leave both own-row files unchanged and still kill only their own lines of
`private-readers.js`. So each mutant has a fixture that it alone turns red in the way the
table states, and no extension mutant is killed by an own-row fixture or the reverse.

**Prefill (item 2 of 1a's list; review round 1, Codex M4: adopted in part).** The request
was a `[P, a]` program with a real prefill candidate, a positive control and a mutant that
emits the forbidden prefill. **No such candidate can be written**, measured and read:
`ctor_formal_prefix` (`build.rs:396`) recognises a constructor whose body starts, right
after `FunctionThis; SetLocal; Pop`, with `GetLocal; GetArg; SetProp`; a class with a
private field has its inlined private defines there first, so it is never a candidate. A
mutant that turns the prefill's opaque stop into a panic is never reached, on any fixture
(`r3/compiler-mutants/cmut.PF`: identical output, no panic), with
`class PrivA { #p = 0; constructor(a) { this.a = a; this.b = 1; } }` called through
`function mkPriv(i) { return new PrivA(i); }` 20000 times beside public twins, where the
dump has exactly one `new_this.init`. So:

- `private-no-prefill.js` holds PrivA and `mkPriv` alone, with `mir-lacks=new_this.init`.
  It is a guard for the day the candidate rule is widened past the private defines, and
  the plan says so in the file's header: today it cannot go red by removing the stop
  alone. The mutant that would turn it red needs two changes (recognition past
  `InitHiddenElem`, and the stop removed); it was not run.
- The positive control that the directive can see a prefill at all is the existing
  `tests/jit-test/night/mir-new-this-init.js` (`mir-has=new_this.init`, the public
  shape).
- The runtime's side stays 1a's `NightPrefillRow` cases.

- [ ] Write the four files; run in both lanes and the four tiers (green).
- [ ] Run the four mutants, one build each, and record which fixture killed which:

| # | Mutant (`ids[entry & 0x7FFF_FFFF]` instead of `LayoutRowKey`) | Measured on the prototype |
|---|---|---|
| L1 | slot table, extension loop | killed by "slot table, extension loop" of `private-readers.js` only (the alias is placed at slot 1: advance-ineligible) |
| L2 | add check, extension search | killed by "add check, extension search" of `private-readers.js` only (the alias stays eligible) |
| L3 | slot table, own-row loop | **killed** by `private-readers-own-table.js` (alias first: advance-ineligible against eligible) |
| L4 | add check, own-row search | **killed** by `private-readers-own-add.js` (SLOTS cleared against SLOTS kept, advance-ineligible) |

      An own-row fixture going red for an extension mutant, or the reverse, does not count
      (1a's rule); none does.
- [ ] Commit `test: opaque entries in the four reader loops of the slot table and the add check`.

## Verification (maps to AGENTS.md "Verification")

Run at the head, in `build-p1b`, with `build-prk` as the base. State for each line what it
would print if the claim were false (org.md "Done means verified"), and read executed and
passed totals, not exit codes alone.

1. `cargo fmt --all -- --check`; `cargo check --workspace --locked`;
   `cargo test --workspace --locked` (base totals from Task 0, plus this plan's tests: 5
   in `scan.rs`, 2 in `stamp.rs`, 16 in `emit.rs` (13 rows of Task 3's table and the
   three row-mask tests), 1 in `nightmonkey/src/main.rs`; report the exact new totals);
   `cargo clippy --workspace --all-targets --locked -- -D warnings`. The disk fits them
   now ("Disk"). Measured so far: the `night-compiler` lib tests on the prototype, 152 at
   the base plus the 8 that exist (160 passed, 0 failed), and the snapshot tool's new
   test; clippy and the workspace total not run.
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

   Each prints `night tests: N passed, 0 failed`. Base: 148. Measured on prototype v3
   and again on v5 (`r4/v5-base148-*.log`; the six files written for revision 4:
   `v5-new-*.log`): 148 passed, 0 failed in all four (the AOT lane takes about 1m40s). Head:
   148 plus the 17 new files (File structure), 165 in every tier, zero failed. **The
   baseline tier matters here more than in 1a:** in it the first stamp is the runtime
   helper, so D9's own-key route is what stamps every private-row object.
   `--strict-coverage` may reject a new file whose functions do not all compile; fix the
   file, not the option.
5. **Engine tests, both lanes.**
   - *Full jit-tests* (`scripts/run-jit-tests.sh "$R/testsrc" "$B" -- --format=automation`,
     and with `NIGHT_INPROCESS_OFF=1`; `R` is the engine release directory `build-prk` was
     configured with: read `SPIDERMONKEY_DIST` in
     `/home/user/nm-engine/build-prk/CMakeCache.txt`; count `^TEST-PASS` and
     `^TEST-UNEXPECTED` lines and read the runner's summary): base totals from a run of
     `build-prk` in the same session (1a's record on its own build: 14297 AOT, 14453
     interpreter; about 45 and 5 minutes); the same executed totals, zero unexpected. A
     lane whose executed total is lower than the base's fails even with exit 0. **Not run
     for this plan.**
   - *The `fields` and `class` directories of jit-tests*, run for this plan on the
     prototype and on the base, both lanes: AOT 139 passed, 0 failed; interpreter 141
     passed, 0 failed; identical on the two builds (`r3/jit-subset-*.log`). Repeat at the
     head; it is the quick check, not a replacement for the full run.
   - *Scoped jstests* (`AGENTS.md`, "For affected language semantics"): the private-field
     and class-field directories of `js/src/tests` (`non262/PrivateName`,
     `test262/language/expressions/class/elements`,
     `test262/language/statements/class/elements` and the `fields-*` ones), both lanes,
     base and head with equal executed totals. **Not runnable today:** the local engine
     release has no jstests sources; fetching them is a download the coordinator has to
     approve (Task 0). Until then this line is open and the PR says so.
6. **Strict no-change gate, pref forced off: the base's corpus and the protected
   programs.** The script is `/home/user/nm-logs/1b-plan/r5/nochange-1b-r5.sh OLD NEW OUT
   MODE MANIFEST EXPECT [NOMIR [TABLES]]` (evidence, attached to the PR; not committed,
   because no lane of the repository has a base build). **Before any program runs** it
   requires `MANIFEST` and `EXPECT` to exist and `NOMIR` and `TABLES`, when named, to be
   readable files, and exits 2 otherwise (review round 3, Codex: revision 4's script
   went on with an unreadable `TABLES` as if it were empty). It then runs every manifest
   program on both builds and requires, per program:
   - the program to exist (the manifest is made from the base commit: `git ls-tree -r
     --name-only 3681f78 -- tests/jit-test | grep '\.js$' | LC_ALL=C sort`, 148 lines,
     `r3/manifest-3681f78.txt`), exit 0 and a nonempty facts dump on both sides;
   - byte-equal facts apart from `private_inits`, whose lines must be exactly those
     `EXPECT` lists for the program (a missing, extra or changed line fails);
   - **byte-equal program output, verbatim** (stdout, captured apart from the MIR
     text: nothing in it is masked);
   - byte-equal MIR text (`--dump-mir`, stderr) and an equal MIR function count. **One
     token of the MIR text is masked first**: `method.load vN <address>` prints the
     run-time address of a method cell, which differs between two builds of different
     code (measured on `night/mir-method-fuse`: 75909704 against 74336856, stable from
     run to run). The substitution applies only to a line that is that instruction
     (`^ +(vN = )?method\.load vN <number>,`; review round 3, Codex: revision 4's was
     unanchored and ran over output and MIR together). The script writes `CELL` and
     prints how many it masked; nothing else is normalized. Without the mask the gate
     fails on that one program (`r4/gate4-off.first-run-unmasked.log`). The mask hides
     the address and with it the order of cells; comparing the two sides' addresses up
     to one constant offset would keep the order (review round 3, Claude; not done,
     follow-up 14);
   - **at least one MIR function on each side, unless the program is listed in `NOMIR`**;
     a listed program that does compile fails too, so the list cannot go stale. For
     this manifest the list is empty;
   - and over the whole run: every table named in `TABLES` has a row in some old dump
     (the script prints each table's first contributor), and the effective pref cohorts
     are printed (forced off, own `true`, own `false`).

   **Measured, `build-prk` against prototype v5, `off`** (`r5/full-off.log`; the same
   line as revision 4's runs on v4 and v5): status 0, `148 of 148 manifest programs, 148
   equal, 0 failed; pref cohorts: forced off 146, own true 2, own false 0; 5074 MIR
   functions compared (29 method-cell addresses masked), 0 programs with none;
   private_inits: 2 found, 2 expected; 0 required tables uncovered`. The two expected
   lines are `night/mir-misc-ops private_inits 121:25` and `night/mir-rare-ops
   private_inits 55:30` (the two tests that set the pref themselves).

   **The spec's gate design (`:1171-1205`), part by part** (what is not taken is spec
   delta 19). **Every control below was run again in revision 5 and its log ends with
   `gate status N`, the script's own exit status** written by the driver from `$?` with
   no pipe after the script (review round 3, Claude L1: revision 4 recorded `cut`'s
   status for R5, and no status for ten controls). Logs: `r5/<name>.log`.

   | Spec | Here, measured on prototype v5 | Log, status |
   |---|---|---|
   | the programs the rule protects, pref off, among them the regression class with a probe that it is still stamped | `private-facts-prefoff.js` (Task 3 Step 5), with `manifest-protected.txt` and `expect-protected.tsv`: 1 of 1 equal, 68 MIR functions, `private_inits: 10 found, 10 expected`. The file's own assertion: the regression class's objects are stamped with the validity bits of the public twin. Its row at the base, pref off, is `[a]`, not the spec's `[a, b]` (delta 19) | `protected`, 0 |
   | both field orders with the pref off, base and derived | in the same file (`Base1`/`Der1`, `Base2`/`Der2`) | the same |
   | the benchmark corpora | the engine release's `v8-v5` programs (Verification 7) | `v8v5-six-off`, 0 |
   | table-union coverage of 14 named tables, each with its contributor | 12 have a contributor in the 148-program manifest; the script names it (`ctor_layouts`, `ctor_layout_masks`, `ctor_stamps`, `ctor_nslots`, `ctor_publish`, `this_layouts`: `night/mir-construct-callee-moves`; `deleg_restamps`: `night/mir-ctor-types`; `deleg_inits`: `night/mir-arguments`; `local_restamp`: `night/mir-method-fuse`; `class_layout_masks`, `class_layout_types`, `lit_stamps`: `night/mir-forin-shape-cache`). **`construct_site_keys`: covered in the snapshot-tool lane**, below. **`class_layout_typed_masks`: no contributor found at `3681f78`**, below (13 of 14 covered). With both in `TABLES` for the in-process manifest the gate exits 1 naming both | `full-off`, 0; `tables-uncovered`, 1 |
   | a clean pair | `build-prk` against itself on the protected manifest, expecting no `private_inits` | `clean-pair`, 0 |
   | three doctored after-dumps of the regression class | `NOCHANGE_DOCTOR="PROGRAM\|facts or out\|SED"` edits the new side's dump before the comparison and fails if the edit changed nothing. The class's `ctor_layouts`, `ctor_nslots` and `ctor_layout_masks` lines: each `facts differ`. One MIR line (`init_field v21, v68 a` to `b`): `MIR differs`. The spec names the class as the contributor of `deleg_restamps`; it has no such line, so that control is a doctored `deleg_restamps 48` line of `night/mir-stamps` | `doctor-row`, `doctor-nslots`, `doctor-mask`, `doctor-mir`, `doctor-deleg`: 1 each |
   | a run against a build with the revision-8 behaviour | mutant R5 built in `build-p1b`, the protected manifest: `FAIL night/private-facts-prefoff: facts differ: < ctor_nslots 136 = 1` | `mutant-R5-gate`, 1 |
   | a program with no MIR | no such program can be written (`var x = 1;` compiles 22 self-hosted functions), so the branch is driven by a doctored comparison (review round 3, Codex): `NOCHANGE_DOCTOR="PROGRAM\|nomir\|"` empties the MIR text of **both** sides of one program (it refuses if either had none to remove); the unlisted program then fails with `no MIR function (0 old, 0 new) and not listed in NOMIR`. The inverse branch: a listed program that compiles fails | `doctor-nomir`, 1; `nomir-listed`, 1; `nomir-stale`, 1; `nomir-unlisted` (the control: unlisted and compiling), 0 |
   | (not in the spec) unreadable coverage inputs | a `TABLES` path that does not exist, and a `NOMIR` path that does not exist: `nochange: cannot read ...`, before any program runs | `unreadable-tables`, 2; `unreadable-nomir`, 2 |
   | (not in the spec) `EXPECT` is exact | the protected manifest with an empty `EXPECT`: `private_inits differ from EXPECT` | `clean-pair-prot`, 1 |

   **`construct_site_keys`** (review round 3, Codex, Astra and a Claude nit: revision
   4's one attempt, `fx/tabs.js`, had direct writes in the shared constructor, which the
   producer skips, so it was no evidence). The producer, `resolve_shared_ctor_sites`
   (`likelier/heap.rs:783-960`), wants a constructor script with no direct write and a
   delegation (`this.<init>.apply`), a callee the snapshot resolves to one function with
   a `.prototype` holding the init member, and at least two distinct prototypes for the
   constructor. `r5/fx/shared-ctor.js` is that shape (a `Class.create` with two
   prototypes). **In the snapshot-tool lane it has the rows** (`construct_site_keys
   45:13 = 1`, `48:18 = 2`) on both builds, and so does `check-raytrace.js` of the
   benchmark manifest (four rows). **In the in-process lane it has none**, and neither
   have `night/mir-apply-wrapper.js` (the corpus program with the idiom) nor
   `check-raytrace.js` there; which precondition fails in that lane was not established
   (the resolver is "the snapshot pre-solve", `likelier/mod.rs:206`; follow-up 15). So
   the table is covered by a second evidence script,
   `/home/user/nm-logs/1b-plan/r6/toollane-1b-r6.sh OLD NEW OUT TABLES PROGRAM...`: each
   program is built by `<build>/bin/nightmonkey --shell <build>/bin/js PROGRAM
   --dump-facts`, both builds must exit 0 with a nonempty dump, **the dumps must be
   byte-equal with nothing set aside, a `private_inits` line on either build fails the
   program, and the run fails unless the total of such lines is zero** (review round 4,
   Astra: revision 5's script stripped the lines, counted them and left the count out of
   its exit condition, so a spurious row would have passed; no program of this lane's
   manifest has a private field, so none is expected), and every table in `TABLES`
   needs a contributor. **Measured again with the r6 script** (`r6/toollane-v8v5.log`,
   status 0): `8 programs, 8 equal, 0 failed; private_inits lines: 0 (must be 0); 0
   required tables uncovered`, `table construct_site_keys: check-raytrace`. **Red
   controls, each log ending with the script's status:**
   - one unexpected row and nothing else: `check-raytrace.js` with
     `r6/fx/only-private-row.js` (a privates-only class, whose dumps differ by the one
     line `private_inits 20:21`): `FAIL only-private-row: the new build wrote 1
     private_inits lines ...; facts differ: > private_inits 20:21 = %00234.4`, status 1
     (`r6/toollane-one-unexpected-row.log`). **The r5 script on the same input exits
     0** (`2 equal, 0 failed; private_inits on the new build: 1`;
     `r6/toollane-r5-script-same-input.log`): the defect, reproduced;
   - the eight programs with `r6/fx/one-private.js` (a private field in a class with a
     public field, whose row changes too): status 1
     (`r6/toollane-unexpected-private.log`);
   - a table without a contributor: the twelve in-process tables required of
     `shared-ctor.js` alone, status 1 naming the six it lacks (run with the r5
     script, whose table check is unchanged; `r5/toollane-uncovered.log`).
   This lane compares facts only (it produces no MIR text).

   **`class_layout_typed_masks`: the specific precondition that fails.** The dump
   prints the line only when a field's `typed_prims` differs from its `prims`
   (`dump.rs:141`). `emit_class_rows` (`emit.rs:2868-2905`) sets the typed mask of a
   position to `class_view_prims(key_class[key], name)` only where the row's own mask is
   empty and the position has a covered typed read; and the row's own mask is
   `class_view_prims(class, name)` of the class `add_row` was given (`emit.rs:1576-1586`).
   `key_class` is set in two places, both with that same class: constructor keys
   (`:1201-1205`, `class_lookup_fn(f)`, as `assign_ctor_key` passes) and shared-constructor
   rows (`:1455-1463`); extension and literal rows have no `key_class` and are skipped.
   There is one `class_view_prims` (`:3081`), a function of the solver's cells. So "row
   mask empty and class view numeric" asks one function for two different answers on
   the same class and name; it can hold only if the cells change between `add_row` and
   `emit_class_rows`, which was not seen. **Tried:** three fixtures with a field written
   `null` or `undefined` and then a number, read hot in typed code (`r5/fx/tm1.js` to
   `tm3.js`, both lanes): the row masks are already nonempty and no line appears. **No
   dump of this revision has the line**: the 148 night programs, the v8-v5
   programs (six in-process, seven in the snapshot-tool lane), the fixtures. This is a reading, not a proof, and the table
   stays uncovered: **whether to accept that is the user's** (open choice 10); nothing
   in 1b writes or reads the table.

   The `private_inits` branch was shown red in revision 3 (a wrong site, a missing line
   and an extra line; `r3/gate3-neg-*.log`) and again here (`clean-pair-prot`). Mutant
   S5 was not run again under this script; the doctored dumps and R5 are the controls of
   its facts and MIR branches. Rerun all of it at the head, each with its status. If
   the claim were false the script prints `FAIL night/<name>` with the differing table
   or file and exits nonzero.

   **What the 148-program run does not show.** With 146 of 148 programs forced off and
   no base test having an inlinable private field in a base class, the old corpus says
   little about the changed path; the protected programs above are the pref-off
   evidence, and `private-facts-mixed.js` (Verification 7) the pref-on evidence.
7. **Facts-change-expected gate, default pref, and the benchmark manifest.** The same
   script, `default`. **Measured** (`r5/full-default.log`): status 0, `148 equal, 0
   failed; forced off 0, own true 2, own false 0; 5071 MIR functions compared (31
   method-cell addresses masked); private_inits: 2 found, 2 expected`. For the old
   corpus that is equality: **no program of the corpus changes**, and the PR description
   says so. The changed rows are shown by
   `/home/user/nm-logs/1b-plan/r5/facts-diff-expect.sh` (unchanged from revision 4) on
   `private-facts-mixed.js` (Task 3 Step 5): 33 changed lines, byte-equal to the
   expected diff (`fde-control.log`, status 0), and red on its wrong-slot and wrong-mask
   controls (`fde-neg-*.log`, status 1 each). The tool takes the program's path
   relative to the working directory; given an absolute path the shell cannot open the
   doubled path and the tool fails with `the old run exited 3` (`fde-neg-abspath.log`,
   status 1; first met by accident in revision 4, `r4/v5-recheck.log`): an unopenable
   program is a failure, not an empty diff. Attach the expected diff to the PR
   description: it is the list of changes the spec asks for (`:292-294`).

   **The benchmark manifest** (review round 3, Astra: revision 4 dropped the spec's
   facts diff "on the benchmark corpora" because the repository vendors none; the
   engine release has one, and `tools/v8v5-long.sh` already builds on it). The seven
   programs `js/src/jit-test/tests/v8-v5/check-{crypto,deltablue,earley-boyer,raytrace,
   regexp,richards,splay}.js` of the engine release's test sources
   (`NIGHT_FIREFOX_TESTS`; here `/home/user/nm-engine/rel/testsrc`), copied unchanged.
   **Run, base against prototype v5:**

   | Lane | Programs | Result |
   |---|---|---|
   | in-process, `off` and `default` (the gate script; `v8v5-six-off.log`, `v8v5-six-default.log`) | six | status 0 in each mode: `6 equal, 0 failed; 864 MIR functions compared (180 method-cell addresses masked); private_inits: 0 found, 0 expected`. Facts, output and MIR equal. The dumps have 31 constructor rows (crypto 6, deltablue 6, earley-boyer 12, richards 7) |
   | snapshot tool (`r6/toollane-v8v5.log`; each source with `function main() {}` appended, which the tool requires) | seven, and `shared-ctor.js` | status 0: `8 equal, 0 failed; private_inits lines: 0 (must be 0)` (the r6 script, Verification 6); facts lines per program 3270, 1323, 3709, 1754, 1106, 813, 301 |

   **Exclusions and prerequisites, recorded:** `check-splay.js` is out of the in-process
   manifest: it calls `gczeal()`, a testing function the night shell does not have, and
   exits 3 on both builds, in the interpreter too (`v8v5-off.log`: the seven-program
   run, status 1 for that reason alone). In the tool lane its top level throws the same
   error, the tool still exits 0, and the compared dump is of the program up to the
   throw. `check-earley-boyer.js` carries `skip-if: getBuildConfiguration("wasi")`, a
   directive of the engine's own harness; it runs here and is kept. `check-crypto.js`
   is marked `slow` there and runs in under a minute here. **What this corpus is evidence
   of:** none of the seven has a private field, so it is a second no-change corpus
   (constructor rows, delegation and the `Class.create` idiom unchanged), not evidence
   about the changed path. Rerun both lanes at the head.
8. **Snapshot round trip.** `scripts/snapshot-roundtrip.sh` with `build-p1b`. **Measured:**
   it passes (status 0) on the prototype and on the base when `WASMTIME` points at the
   local binary (`WASMTIME=/home/user/nm-tools/wasmtime-v45.0.0-x86_64-linux/wasmtime`;
   `r3/snapshot/rt-p1b.log`, `rt-prk.log`); the `rm` guard does not stop the script
   itself, only its unit tests. **Both restores are required**, as the script has them:
   the raw snapshot and the AOT module, each with the expected output. Revision 2's
   hand-run fallback checked one path and is withdrawn. **What this does and does not
   establish, as two separate pieces of evidence:** (i) the round trip's output is right
   in both restores, for a fixture whose `Box` class has a private row in the facts
   (check `ctor_layouts` holds a private id for it); (ii) "the tool stamped no heap
   object with a private row" is unit-tested only: 1a's `private_rows_are_never_stamped`
   and this plan's `rows_of_private_field_classes_are_never_stamped`, on the row shapes
   1b's producer mints (Task 3 Step 6; both red with the tool's filter removed), and
   nothing else: the snapshot flow's shell has no `nightClassWord` (tried: status 134),
   so the serialized `Box`'s word is **not observed end to end**. Say that plainly in
   the PR.
9. **Mutants.** Every table above, per sample: the tests that failed and the first
   diagnostic. **Required kills** (measured on the prototype): D1 to D5, D4a to D4c, D6m,
   D7, V1, V2, L1 to L4, C3, C4, N3 (the one-condition form), N5, R2, R5, R7, S1 to S6, and
   the snapshot tool's filter mutant. D6m and R5 each have a second killer since
   revision 4 (`private-fallback.js`). S6 is killed by the unit test
   `private_define_is_on_this_with_an_aliased_key` only: no program can kill it (no
   non-`this` `InitHiddenElem` exists in emitted bytecode; nine programs compared in
   revision 3). **Survivors, with their disposition:** V3 and V4 (the word cannot show
   them; Task 6); R1 at program level (unit fixture only); R3 (redundant, not a mutant);
   N4 alone (the condition it removes is a `debug_assert!`, Task 4); the prefill mutant
   PF (never reached, Task 7). Predicted and still to run: C1, C2, R4, R6, R8, N1, N2.
   Any other survivor is a finding.

### Measurement (decision b; reported apart from everything above)

Not a gate. The harness for the head is `/home/user/nm-logs/1b-step0/r4/` (review round
2: revision 3's harness could not run the headline programs, recorded blank build
identities and accepted a log with other cells than the ones asked for):

- `stage4.sh` puts the complete program list into `progs/` and writes `progs.sha256`: E,
  Q, P2, Pub, Priv, PubSum and PrivSum are copied from the Step 0 set (`../progs`); the
  shape programs W1, W3pub, W3priv, W3lead, P5pub, P5priv, Lpub and Lpriv are generated;
- `time4.sh TAG PASSES [PROG...]` (no program: all fifteen) refuses a `progs/` that does
  not match the hashes. It writes, at the start and again at the end, the hashes of what
  each build actually runs with no override in the environment (the wrapper
  `bin/inproc-shell.sh`, the shell `bin/js-inproc` it loads and the runner
  `bin/wasm-jit-runner` it starts), the hash of every program and the requested matrix.
  Both builds run in the same passes, the build order alternating from pass to pass and
  the program order rotating; warm-up 5 x 20000, 7 reps, N 2,000,000; every cell records
  its exit status and `/proc/loadavg`;
- `analyze4.py LOG PASSES PROG...` prints no table unless the log's matrix is the one
  named on its command line, every (pass, program, build) cell is there exactly once with
  status 0 and no other cell is, the identities are present, unchanged from start to end
  and different between the two builds, and every program has its hash. Each rejection
  was shown on a synthetic log. It prints, per pass, Priv/Pub and PrivSum/PubSum with
  their median and range, and the paired differences used below.

At the head: `bash stage4.sh` once, `bash time4.sh head 6`, then `python3 analyze4.py
timing4-head.log 6` with the fifteen names. A log is never edited: if a pass was
disturbed (a best far from the other five, as PubSum in pass 2 of run 4), say so beside
the range or run again under a new tag. Keep the raw logs with the PR's evidence (the
prototype's are kept: `timing4-run1.log`, `analysis4-run1.log`, run 3's under `../r3/`,
revision 2's under `/home/user/nm-logs/1b-step0/`).

Report, in a section of the PR description titled as a measurement, not as verification:
the run-4 table re-measured at the head, Priv/Pub and PrivSum/PubSum on both builds with
the range over passes, and the census of every timed private shape.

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

**Run 3 (revision 3; six passes, 96 cells accepted by the analyzer; median of bests, ns
per construction).** Added because revision 2's per-define number came from P2, which has
no class word at the head (review round 1, Claude L3):

| Program | Class | base | prototype | |
|---|---|---|---|---|
| W1 | `{ z = 0 }` | 119.8 | 120.6 | |
| W3pub | `{ z = 0; x = 0; y = -1 }` | 126.5 | 127.5 | |
| W3priv | `{ z = 0; #x = 0; #y = -1 }` | 392.1 | 400.6 | **+2%: no gain** |
| W3lead | `{ #x = 0; #y = -1; z = 0 }` | 431.2 | 399.4 | -7% |
| TPpub (P5pub in run 4) | `{ x = 0; constructor() { this.init() } }` | 144.1 | 143.1 | |
| TPpriv (P5priv in run 4) | `{ #x = 0; constructor() { this.init() } }`: the **rowless P5 shape**, not the shape of follow-up 4 (review round 2, Claude L2) | 257.9 | 265.7 | **+3%** |
| P2 | privates only | 282.5 | 291.3 | +3% |
| Q | two public fields | 125.5 | 125.0 | |

Paired by pass: W3priv - W3pub is 263.4 ns at the base (range 244.7 to 278.5) and 272.8
on the prototype (266.8 to 300.9); TPpriv - TPpub is 113.6 and 122.4.

**Run 4 (revision 4; six passes, 180 cells accepted by `analyze4.py`; prototype v4;
`timing4-run1.log`, `analysis4-run1.log`).** Build identities (shell): base
`f5c3466a4a2340f4`, prototype `38856cba0b66d51f`. Median of bests, ns per construction;
"exits" is the number of MIR exits taken per construction, base then prototype, from
the census of the same programs (`census4/`):

| Program | Class | base | prototype v4 | | exits |
|---|---|---|---|---|---|
| E | empty | 109.2 | 107.2 | | |
| Q | two public fields | 122.5 | 122.7 | | |
| Pub | `{ x = 0; y = -1; constructor(a, b) {...} }` | 135.8 | 132.1 | | |
| Priv | `{ #x = 0; #y = -1; constructor(a, b) {...} }` | 684.2 | 409.6 | **-40%** | 1, 0 |
| PubSum | Pub, and the loop calls a method that reads the four fields | 140.6 | 136.2 | | |
| PrivSum | Priv, likewise | 821.2 | 514.3 | **-37%** | two sites, 0 (revision 2's census) |
| P2 | privates only | 284.7 | 290.9 | +2% | 0, 0 |
| W1 | `{ z = 0 }` | 121.0 | 119.7 | | |
| W3pub | `{ z = 0; x = 0; y = -1 }` | 126.9 | 125.7 | | |
| W3priv | `{ z = 0; #x = 0; #y = -1 }` | 383.9 | 405.2 | **+6%** | 0, 0 |
| W3lead | `{ #x = 0; #y = -1; z = 0 }` | 437.6 | 395.9 | -10% | 1, 0 |
| P5pub | `{ x = 0; constructor() { this.init() } }` | 142.8 | 143.1 | | |
| P5priv | `{ #x = 0; constructor() { this.init() } }` (rowless) | 257.6 | 263.4 | +2% | 0, 0 |
| Lpub | `{ x = 1; y = 2; constructor() { this.init() } }` | 149.2 | 148.6 | | |
| Lpriv | `{ x = 1; #y = 2; constructor() { this.init() } }` (follow-up 4's shape) | 299.6 | 304.7 | +2% | 0, **1** (v5: 0) |

Per pass: **Priv/Pub** 5.01 at the base (range 4.66 to 5.19) and **3.11 on the prototype**
(2.99 to 3.22); **PrivSum/PubSum** 5.82 (3.21 to 5.90) and **3.79** (2.89 to 3.87). The low
ends of the PrivSum/PubSum ranges are one disturbed pass (PubSum's best in pass 2 was
255.5 at the base and 177.9 on the prototype, against 140 and 136 in the other five);
the ratios of the medians are 5.84 and 3.78. Paired by pass, prototype minus base:
Priv -275.2 ns (-284.9 to -263.9), PrivSum -305.9, W3lead -39.4 (-178.1 to -22.3),
W3priv **+20.8** (9.1 to 92.3; +14.5 in the control run of the variants below, +8.5 in
run 3), P2 +6.5 (-48.5 to 9.6), P5priv +5.9 (-13.3 to 10.1), Lpriv +6.3 (0.1 to 15.6).

**What the numbers show, shape by shape** (review round 2, Codex: the exit explanation
was stated for shapes that had not been censused; they are censused now).

- *The base exits on every construction and 1b does not*: Priv, PrivSum, W3lead (a
  public write after a private define). These are the gains: 40%, 37%, 10%.
- *Neither build exits*: W3priv (privates last), P2 (privates only), P5priv (rowless,
  with an init method). 1b is slower here, by 6 to 21 ns per construction: 2% on P2 and
  P5priv, with ranges that include zero, and 4 to 6% on W3priv in two runs, with ranges
  that do not. Nothing was profiled; what 1b adds on this path is the vouch's lookup on
  every private define and, for W3priv, the row with two opaque slots.
- ***Lpriv: the prototype exits on every construction where the base does not.*** A
  finding of this revision, from the census; the timing (+2%) does not show it. The
  cause is in the builder and is fixed in Task 4 ("The hint after `publish_this`"):
  with the fix the census reads 0 exits taken, and Lpriv measures 281.1 ns against 294.5 at the base, **-14.2 ns paired (-17.1 to -10.6): 5% faster than the base, where v4 was 2% slower**
  (`timing4-fix5.log`, `analysis4-fix5.log`, 96 cells; the other programs of that run
  are close to run 4: Priv 407.5, Pub 130.9, W3priv 391.6 (+13.1 paired, 4.6 to 15.5), P5priv 262.6 (+9.0, 5.6 to 62.2)).
  In that run the prototype is 0 to 3.3 ns **faster** than the base on the public
  programs (Pub -3.3, P5pub -3.2, W3pub -0.6, Lpub 0.0), so the small private penalties
  (W3priv, P5priv) are if anything understated by a build-wide offset of that size
  (review round 3, Claude).
- *Per field.* Two private fields cost, against two public ones on an object with a
  class word (W3priv - W3pub), 256.8 ns at the base and 279.6 on the prototype: about
  130 to 140 per field, on both builds. One private against one public is 113 and 120
  on the rowless P5 pair and 152 and 157 on the L pair; P2 - E is 175 and 184 for two.

**A stub, as a hypothesis aid and not as attribution** (review round 2, Claude L2;
`timing4-variant-checkstub.log`, against the control `timing4-variant-gold.log` run
after it). With the define's `CheckPrivateField` helper returning "absent" at once (a
scratch edit, wrong for a double initialization, which the timed programs do not do),
Priv goes from 407.2 to 368.5, P2 from 290.6 to 256.8 and W3priv from 398.6 to 352.9:
**about 17 to 23 ns per private field is the body of that helper** (the
`canAddPrivateElement` hook and the own-property lookup). The variant runs are not
paired with their control (the stub build and the control ran one after the other, not
in the same passes); the base build's medians across the three runs (Priv 674.5 to
679.5, Pub 134.1 to 135.6) put the drift between runs under 2% (review round 3,
Claude), small against a 34 to 46 ns difference and not small against a few ns. The call itself stays. The
other helper, `initelem`, was not stubbed: without the define the object has other
slots and the constructor takes another path, so the number would measure something
else. So of the roughly 130 ns per field, about a sixth is known to be the presence
check's body; the rest (two helper calls, the environment reads of the private name,
the define with its shape change and add hook) is not split.

**What they do not show.** Revision 2 said "about 280 ns of Priv's 412 are the two generic
defines" and "the rest is in the engine's add path for an object that carries a class
word", and sized slice 2 by it. **That attribution is a hypothesis, not a measurement**:
nothing was profiled, and a difference between two programs does not say where the time
is spent (the define helper, the add hook, the slot table, shape changes, or the private
brand check that follows). V4 and D7 moved a define by about 5 ns each, which rules out
only those two pieces; the `NightShapeForAdd`/slot-table path for an object that keeps
SLOTS was not isolated. The derived expectation of 2.14x to 2.30x was wrong; the measured
ratio is 3.08x (`411.9 / 133.9`, a ratio of medians of per-pass bests). Whether an inline
define (slice 2) recovers most of the difference is open until someone profiles it
(follow-up 7). The user's decision on slices 2 and 3 should rest on the tables, not on
the attribution. Run 4 repeats the ratio: 3.11 per pass, 3.10 as a ratio of medians.

**Census, on the prototype** (`--mir-exit-census --block-census`, `tools/census-check.py`;
`census-check.log`): Priv: `690 exit sites, 0 taken (0 allowed)` with **no** `--allow-exit`
(the base needs `--allow-exit 48:48` and fails without it, "taken 14100000 times");
`publish_layout` 14,100,000, `init_field` 28,200,000, `js.rt.checkprivatefield` 28,200,000,
equal to the constructions and twice them. PrivSum: 0 taken exits with no allowance (the
base needs `--allow-exit 48:48 --allow-exit 45:0`); `publish_layout` 14,100,000.
(`js.rt.initelem` reads 28,200,007: 7 from the harness, as at the base.) The stamp op to
count is `publish_layout` for Priv (public fields last) and `ctor.publish` for a
private-last class. Run 4 censused W3priv, W3lead, P5priv, Lpriv, P2 and Priv on both
builds (`1b-step0/r4/census4/`; the counts are in the run-4 table) and Lpriv again on
prototype v5 (`census5/`). Repeat at the head **for every timed private shape**: Priv,
PrivSum, W3priv, W3lead, P2, P5priv and Lpriv must each read `0 taken` with no
`--allow-exit`. If a constructor exits where the base's does not, or still exits where
1b is meant to remove the exit, 1b has not done its job, whatever the timing says: that
is a correctness-of-purpose failure to report before anything else. Lpriv on prototype
v4 was such a failure, and the timing did not show it.

The user decides slices 2 and 3 from the head's numbers.

## Estimates

Method: the final prototype's `git diff --numstat` against `3681f78` for production
files (`r4/proto-v5-with-unit-tests.patch`, all of it compiled and run; test modules and
the scratch debug print subtracted), plus the lines this plan adds that the prototype did
not have.

| Area | Added | Removed | Source |
|---|---|---|---|
| `scan.rs` | about 94 | 16 | prototype v4 (with `Admit`, `admit_this_event` and `private_define_on_this`) |
| `facts.rs`, `dump.rs` | 10 | 0 | prototype |
| `emit.rs` | about 49 (+ 1) | 5 | prototype with the privates-only rule and the `add_row` rule (+ the cap count) |
| `build/ctors.rs`, `op_objects.rs` | 62 (+ about 2) | 11 | prototype v5, with the hint removal in `publish_this` (+ the `debug_assert!` form) |
| `mir/stamp.rs`, `wasm/mod.rs`, `translate.rs` (field) | 20 | 2 | prototype |
| `NightLayoutTable.h`, `NightRuntime.cpp` | 33 (+ about 4) | 10 | prototype, compiled (+ the comment on the vouch's own predicate) |
| **Production total** | **about 274** | **about 44** | of the added lines roughly 172 are code, the rest comments |
| Tests: Rust | about 385 | | 192 written (scan 95, emit 63, the snapshot tool 34), the rest planned |
| Tests: C++ | about 50 | 14 | written |
| Tests: night tests (17 files) | about 900 | | planned; fixtures for most exist in the evidence directories (the four of revision 4: 235 lines, written and run) |

**Against the spec:** 185-245 production lines, 6 tasks. Planned: about 274 added, 7
tasks. **About 29 lines over the spec's upper estimate** (revision 2: about 230; the
growth is the testable `admit_this_event`, the `add_row` rule and, in revision 4, the
pure `private_define_on_this` that S6's unit test needs and the hint removal in
`publish_this`), far from the 2x flag (490 lines). **One task over the spec's count** (Task 7 is tests only), at org.md's limit of 7
and not over it; Task 5 has two red/green pairs inside one task, and revision 4 added
steps to Tasks 1 and 3, no task. The test-to-code ratio is high (about 5:1) because the
behavioural surface is the class word under six stamp routes, the add check and four
reader loops; each fixture has a named mutant or, for `private-semantics.js`, is the
spec's own list. Review round 1 added six night-test files, each for a mutant that had
no killer; round 2 added two (`private-semantics.js`, `private-fallback.js`) and two
unit tests, all four named by spec section 8. Nothing was added beyond that list.
**Revision 5 changes no count:** no production line (the `debug_assert!` reads the cache
instead of calling `ctor_layout`, two comment lines more), no task, no file; the pin is
one line in each pref-on night test, and the N5 directive stays one line of
`private-rows-facts.js`.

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
   has no compiler half. Open choice 4.
4. **Runtime predicate:** `NightRowStampAllowed(rows, layoutId, word)`, pure, per-call scan;
   the spec has `(cx, layoutId, word)` and `hasOpaque` at install (`:591-593`).
5. **Scanner operand rule:** only the define's `CheckPrivateField` keeps its operands
   (Task 1). The spec anticipated the problem (`:272-275`) and not the rule.
6. **`private_inits` appears in pref-off facts** for initializer functions; the strict gate
   excepts that one table.
7. **D6 leaves the extension search running** for a private key (it cannot match); the
   spec's wording reads as if it were skipped. No behavioural difference.
8. **Reader fixtures: no delta any more.** All four per-loop fixtures are built and kill
   their mutants, and the spec's "foreign private lands on a public slot" case (6.4) has
   its fixture (Tasks 5, 7). Revision 2 claimed otherwise. What remains uncovered by a
   program: V3, V4, S6 (unit test only), R1 at program level, N4 (now an assertion)
   and the prefill guard's mutant PF.
9. **Open question 7 of 1a** needs no code: an opaque slot counts as initialized through
   the hint and `guard.ctor` (measured).
10. **Seven tasks**, the spec has six.
11. **Measured, no longer derived:** the runtime half (revision 2) and the reviewers'
    routes (revision 3). What is still unrun is listed under "What was measured".
12. **A privates-only constructor gets no row** (Task 3), also when its only public names
    come from a two-phase delegate (then `ctor_nslots` still counts the privates). The
    spec gives it `[P, Q]`. Measured reason: +31% construction time with the row, nothing
    gained in slice 1. **The user's decision: open choice 3.**
13. **The spec's Step 0 arithmetic underestimates slice 1's remaining cost**: programs
    with private fields on class-word objects are slower per field than P2 suggested, on
    both builds (Measurement). Slice 1 gives 3.08x, not about 2.2x, and nothing where the
    base had no exit. Nothing in 1b's design changes; the slices 2/3 decision does.
14. **Two fixtures of the spec are replaced or dropped on measurement:** the non-extensible
    vouch case (no word to observe), and the matrix's keyless receiver, which exists only
    in the MIR pipeline (Task 5; rows a and c have their own file).
15. **The receiver rule of the scanner** (Task 1): `init_hidden_elem` pushes the receiver's
    entry back for every `InitHiddenElem`, also pref-off and in derived classes. Listed
    because it touches programs the spec calls unchanged; measured to change no fact but
    `private_inits` and no MIR (`private-facts-prefoff.js`).
16. **"An opaque entry carries no claim" is owned by `LayoutPlan::add_row`**, for row masks
    and so for group **and region** tables; the spec and 1a's hand-over name the group
    tables and `emit_class_rows` (Task 3).
17. **The hint advances on name equality alone**; the spec's second condition (the entry
    is opaque) is the same fact and becomes a debug assertion (Task 4).

18. **Spec section 8's test list** is carried by the files named in "Spec section 8: where
    each item is". Not carried as the spec words them: the JavaScript fixtures that need
    a restamp to a private-bearing target (delta 2: none is emitted; the unit test and
    matrix rows e and f stand in); a row for a privates-only class (delta 12); "inlined
    at its `new` site" for the fallback variants (delta 23: no such variant can exist);
    the snapshot tool's test uses
    hand-written rows of the measured shapes, not rows obtained by compiling a program.
19. **The spec's pref-off gate** (`:1171-1205`) is implemented by the evidence scripts of
    Verification 6, with these differences: `construct_site_keys` has no contributor in
    the in-process lane and is covered in the snapshot-tool lane by a second script;
    **`class_layout_typed_masks` is not covered**: no contributor was found at
    `3681f78` (by reading, the row mask and the typed mask are the same function of the
    same class and name, unless the solver's cells change between the two reads;
    Verification 6 has the citation and what was tried), which is a reduction
    of the spec's table-union requirement that the user is asked to accept (open choice
    10); the regression class's row with the pref off is `[a]` at the base, not `[a,
    b]`, and it has no `deleg_restamps` line, so the probe asserts "stamped as its
    public twin" and the doctored `deleg_restamps` control uses another program; one
    run-time address in the MIR text is masked; "a program with no MIR" is a doctored
    comparison, because no such program can be written; the scripts are evidence and
    are not committed.
20. **The fallback fixture's oracle is reduced for the unresolved variants.** The spec
    has `private-fallback.js` "assert the constructing sentinel first". In the default
    MIR pipeline the unresolved variants are already published at the probe (`00010002`,
    `00010001`: an id, TYPES, SLOTS clear; at the base `00000002`, `00000001`), and
    constructing in the baseline and stress pipelines (`80090000`, `80050000`). The file
    asserts: SLOTS clear always; field bit 0 clear where the word is constructing; and
    where it is not constructing, that the variant is an unresolved one and the word
    has a nonzero id. It does not pin the words per pipeline, which a test cannot tell
    apart; Task 3 Step 6 records them by tier.
21. **The benchmark corpus is the engine release's `v8-v5` programs**, not a corpus of
    this repository (it vendors none): seven programs, compared before and after in two
    lanes with `check-splay.js` excluded from the in-process one (Verification 7). None
    has a private field, so the corpus shows no change and says nothing about the
    changed path.

22. **`publish_this` removes a complete hint** (Task 4 Step 3). The spec's section 5 has the
    note and not this consequence of it: a row whose last entry is private leaves a
    complete, unpublished hint, which the base never has.

23. **No fallback variant is "inlined at its `new` site"** (spec `:1081-1085`): a class
    constructor is never inlined at `3681f78` (Task 3 Step 6, with the code and the
    `--viz` evidence), so the hint always enters through the standalone guard and the
    `Ty::Ctor` entry the spec wants covered is unreachable for a class with a private
    field. The fixture keeps four standalone variants (open choice 11).
24. **The benchmark is not a `tools/` script and is best of 7, not best of 5** (spec
    `:1210`). The harness (`stage4.sh`, `time4.sh`, `analyze4.py` in
    `/home/user/nm-logs/1b-step0/r4/`) compares two builds, which no lane of the
    repository has, so it is kept as evidence with its logs; it takes 7 repetitions per
    cell and reports the median over passes of per-pass bests (Measurement). Committing
    it under `tools/` is open choice 12.

**Three of these change what the approved spec promises and are the user's to decide, not
this plan's:** 1 (the pref is on by default: default programs change), 2 (no restamp to a
private-bearing target) and 12 (privates-only classes stay rowless). The plan is written
for the proposed answer to each and says under "Open choices" what the other answer
costs. Execution should not start before the user has answered them. **Three more are
reductions of what spec section 8 and its gate ask for, where what is asked was not
found reachable or is impractical, and need the user's approval rather than a decision between designs:** 19
(`class_layout_typed_masks` uncovered), 23 (no inlined variant) and 24 (the benchmark
harness as evidence); open choices 10 to 12.

## What of 1a's hand-over is carried where

| 1a item | Here |
|---|---|
| "What 1b must add" 1: the six-route stamp matrix, negative and positive, word and slot preconditions, named controls | Task 5, `private-stamp-matrix.js`, mutants D1 to D4c |
| 2: prefill | Task 7: `private-no-prefill.js`; no `[P, a]` prefill candidate can exist today (measured), so it is a guard, with the reason; runtime side stays 1a's cases |
| 3: slot table, two fixtures, fixed add order, stated observation | Task 7: extension fixture with observation (iii) and the own-row fixture `private-readers-own-table.js` |
| 4: add check, two fixtures | Task 7: extension fixture with its positive control and the own-row fixture `private-readers-own-add.js` |
| four per-loop mutants | Task 7 table L1 to L4: all four killed, each by its own fixture (measured on the prototype) |
| Open question 1 | the three rows above |
| 2: signature and storage of `NightRowStampAllowed` | Task 5, spec delta 4 |
| 3: `stamp::own_key_only`, twin test | Task 2, spec delta 3 |
| 4: group and region tables, no mask at an opaque position | Task 3: the rule at `LayoutPlan::add_row`, the common producer of both tables' masks, three unit tests, mutant R7 (measured). Both `group_tables` and `region_tables` exist at `3681f78` |
| 5: Step 0 rerun and the user's decision | "Step 0 and the user's decision" and "Measurement" |
| 6: `emit.rs:1048` | not done, reason in Non-goals (#88 stays open) |
| 7: a layout with an opaque slot cannot publish | Task 4, answered by measurement, no code |

## Spec section 8: where each item is

The jit-tests spec section 8 asks of 1b (`:1068-1130`), each checked against the
interpreter (review round 2, Claude H1: revision 3 carried none of the language-level
ones and listed no delta). "Run" means run on the prototype and on the base build in the
four tiers, the interpreter among them (`r4/night-new-*.log`; the five files written so
far ran again in revision 5 with the pref pinned, `r5/night-*.log`). Every pref-on file
pins the pref (Global constraints).

| Spec item | File | State |
|---|---|---|
| field orders: privates only, private then public, public then private, private last; the benchmark class | results: `private-semantics.js`; words: `private-ctor-path.js` (Task 6), `private-add-check.js` (Task 5) | results run; words measured in revision 2 |
| derived over base in both declaration orders, pref on | `private-semantics.js` (`DerPFirst`, `DerPLast`, `DerOverA`) | run |
| the same with the pref off, and the regression class | `private-facts-prefoff.js` (results, the word of the regression class; facts through the gate) | run (Verification 6) |
| pref-on fallbacks: resolved and unresolved `helper.call(this)`, with the `apply_sites`/`apply_targets` proof | `private-fallback.js`; the facts proof with the gate tools (Task 3 Step 6) | **standalone variants: run. Inlined variants: do not exist** (delta 23, open choice 11). Oracle reduced for the unresolved variants (delta 20) |
| own opaque slot: SLOTS and the field's set bit, read right after the define | `private-add-check.js`, the "own row, first" rows (Task 5) | measured in revision 2; killed by D6m |
| invisibility (`Object.keys`, `Reflect.ownKeys`, `for-in`, `JSON.stringify`, `getOwnPropertySymbols`) and the public order | `private-semantics.js` | run |
| a class body evaluated twice (cross `#x in`, cross getter throws) | `private-semantics.js` (`make()`); it is the program-level guard of "occupancy, not identity": two classes, one row, two private names | run |
| `Reflect.construct(A1, [], N)` and `(A2, [], N)` with the same `N` on one warmed site | `private-semantics.js` (`rc`) | run |
| double initialization throws, with a side-effect counter that must not move | `private-semantics.js` (`D`, `D2`) | run |
| a base that returns another object | `private-semantics.js` (`RBase`/`RDer`) | run |
| finding 6: a foreign private before the first typed public store, then typed reads, hot | results: `private-semantics.js` (`St`/`Typed`); the word: the D6m rows of `private-add-check.js` (Task 5) | run; D6m killed |
| 17-field caps (the 17th private; a private among the first 16) | results: `private-semantics.js` (`C17a`, `C17b`); the row: the `cap` unit test (Task 3) | results run; the unit test is planned |
| `this["#x"]` beside `#x` | `private-semantics.js` (`Both`) | run |
| frozen and non-extensible receivers, a `Proxy`-returning base | `private-semantics.js` (`F`) | run |
| a private later written with another type | `private-semantics.js` (`Ch`) | run |
| the stamp matrix, the add check, the reader loops, the keyless receiver | Tasks 5 and 7 (unchanged from revision 3) | measured in revisions 2 and 3 |
| D9 fixtures that need a restamp to a private-bearing row | none: delta 2; `no_restamp_to_an_own_key_only_target` (Task 2), matrix rows e and f (Task 5) | open choice 1 |
| unit test of the snapshot tool's stamping routine (`:1068-1075`) | `nightmonkey/src/main.rs`, `rows_of_private_field_classes_are_never_stamped` (Task 3 Step 6) | written, run, red on its mutant; delta 18 |

No engine jit-test or existing night test is relied on for an item of this list; the
`fields` and `class` directories of the engine's jit-tests ran equal on both builds
(Verification 5) and are additional.

## Open choices for the user

The first three change what the approved spec promises (spec deltas 2, 1 and 12). **They
are open: this plan proposes an answer and does not decide them.**

1. **Restamp to a target with a private id: emit none (proposed), or the spec's own-key
   inline arm.** The alternative costs about 15 lines in `lower/stamps.rs` and the runtime
   helper call on its slow path, restores the spec's large JavaScript fixture (`:1113`),
   and changes no reachable outcome by the spec's own analysis (`:635-649`). All three
   reviewers found "none" reasonable and asked that it stay an explicit decision.
2. **The pref is on by default in the pinned engine** (delta 1), so default programs with
   inlinable private fields in a base class change rows, which the approved spec did not
   say. Accept that as the premise (proposed; it is what makes slice 1 do anything by
   default), and update the spec's text (`:268-275`, `:292-294`) in a separate doc change;
   or restrict 1b to an explicit pref.
3. **Privates-only classes keep no row (proposed, delta 12), or get `[P, Q]` as the spec
   says.** With the row: 286 to 374 ns per construction and no reader that benefits. With
   the rule, P2 and P5-like classes are as at the base plus `private_inits` (P5 also two
   more preallocated slots). Run 4 has both rowless shapes: P2 +2%, P5priv +2%, zero
   exits on either build. If slice 2 later inlines the define, the row becomes useful
   and the condition is one line to remove, with the measurement repeated.
4. **First stamp through `ctor.publish` (planned), or an `own_key_only` input to
   `ctor.stamp`'s lowering.** The planned form adds no lowering code; the census names
   `ctor.publish` for private-last classes.
5. **`hasOpaque` at install (spec) or the per-call scan (planned).**
6. **Vouch only when the word has TYPES.** The vouch's `lookupPure` runs for every private
   define, also on objects with no class word (P2: about +9 ns, 3%). Testing the word's
   TYPES bit first would skip it; `DefineKeepsTypes` gates on `kWordTypes` first, so
   there is precedent (`NightRuntime.cpp:2431-2434`). Not measured, not planned: it adds
   a fifth condition to the security-relevant test. Two reviewers said to keep it out.
7. **D9 also compares `nFields` with the row's length** for an opaque-bearing row ("What
   a key proves", point 6). About 2 lines and one C++ case. Not planned: both values are
   compiler output, the mismatch is not reachable from a guest or the test hook, and
   org.md's KISS rule argues against a path for a state that cannot occur; its security
   clause argues for it if compiled code is to be distrusted at this boundary. Say which.
8. **The engine-free extraction of the reader loops** (1a's open choice 2) is no longer
   needed for coverage: all four loops have program fixtures. Offered only if the user
   wants them unit-tested independently of the atom order (follow-up 3).

9. **The complete hint of a private-last row: ended where `publish_this` stamps
   (planned, Task 4 Step 3, 11 lines), or never created, by publishing at the note**
   (guard, then `publish_layout`, as a public last field does). The second gives the
   call after it a known published `this`, as at the base, and moves the first stamp of
   every private-last class to `publish_layout`, which changes what Tasks 2 and 3
   assert. Measured for the planned form only: zero exits, and the L shape 5% faster
   than the base.

10. **Accept 13 of the spec's 14 tables as the facts gate's coverage (proposed), or
    hold the gate until `class_layout_typed_masks` has a contributor.** Measured: 12
    tables have a contributor in the in-process manifest and `construct_site_keys` has
    one in the snapshot-tool lane; for `class_layout_typed_masks` **no contributor was
    found at `3681f78`**: no dump of this plan has the line (the 148 night programs, the
    six v8-v5 programs in-process and seven in the snapshot-tool lane, three fixtures written for it). The reason
    offered is a reading, with its qualification (Verification 6): the line needs a
    row mask and a typed mask that differ, both are `class_view_prims` of the same
    class and name, so they can differ only if the solver's cells change between
    `add_row` and `emit_class_rows`, and whether they can was not settled. 1b neither
    writes nor reads the table. Accepting does not endorse "unreachable": it accepts
    the measured coverage; follow-up 16 asks whether the line is dead code.
11. **The fallback fixture has standalone variants only** (delta 23). The spec's
    inlined variants cannot be built, because class constructors are not inlined.
    Proposed: accept, and keep the two `try`/`catch` variants as body variations (they
    cost nothing and their words differ); or drop them as redundant.
12. **The timing harness stays evidence (proposed), or is committed under `tools/`** as
    the spec words it (delta 24). Committed, it would be about 250 lines of shell and
    Python that no lane can run without a second build; as evidence it is attached to
    the PR with its logs. Best of 7 against the spec's best of 5 is not offered as a
    choice: more repetitions per cell, same statistic.

Closed since revision 2: the own-row reader question (built and killed) and the
slot-reporting test hook (not needed).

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
   emitted) and in the matrix (rows e and f refuse). Timed in run 4 (Lpriv against
   Lpub): one such private costs about 150 ns over a public field at the base, about
   134 on prototype v5. A speed cost on `constructor() { this.init() }` classes that have a private
   field; the follow-up the spec names (admit a word whose row covers the target's opaque
   positions).
5. (Closed in revision 2: V2 has its fixture, Task 6.)
6. #88 and #89 stay as filed.
7. **Programs with private fields are about 135 ns per field slower than their public
   twins on objects with a class word, on the base and on 1b alike**, against about 80 on
   word-0 objects (Measurement, run 3). Not profiled; where the time goes is unknown. It
   bounds what slice 1 can give and is the first thing to look at before slice 2 is
   sized. Related: 1b is slower where the base had no exit: 2% on P2 and P5priv, 4 to
    6% on W3priv (run 4). A stub puts 17 to 23 ns per field in the presence check's
    body; the rest is not split (Measurement).
8. **The keyless constructing word needs a polymorphic `new` site in the MIR pipeline**
   (Task 5). 1a's matrix text assumed a rowless constructor gives one; `test-hooks.js` and
   1a's plan could say how such a receiver is made.
9. (Closed in revision 3: the disk fits the Rust gates.)
10. **Occupancy is not identity**: a `new` site predicted for class C that runs another
    callee gives that callee's object C's key, and a foreign private then fills C's
    opaque slot with SLOTS kept (Task 5, "What a key proves"). Harmless in slice 1 (no
    reader, no claim, no stamp); slice 2 must not read an opaque slot on the strength of
    the row alone.
11. **Tests cannot tell the pipeline** (`nightTestLane()` says the lane only), so
    `private-stamp-keyless.js` decides by the receiver's word. A pipeline marker for
    tests, or a runner directive that restricts a file to a pipeline, would let it assert
    its precondition.
12. **Scoped jstests need the jstests sources** in the local engine release (Task 0,
    Verification 5).
13. **TYPES without SLOTS** exists at the base (Task 6) and the spec lists the audit of
    its readers as not done; this plan traced the one reachable producer (the
    typed-by-name site) to its consumers by reading (Task 6, with where each by-slot
    read requires SLOTS) and tested none.
14. **The MIR dump prints a run-time address** (`method.load vN <address>`), so two
    builds' dumps of one program differ in that token; the gate masks it
    (Verification 6). A dump that printed the cell's index would need no mask.
15. **`construct_site_keys` never appears in the in-process lane**, not for the
    `Class.create` idiom of `night/mir-apply-wrapper.js` and not for `check-raytrace.js`,
    which has four rows in the snapshot-tool lane. Which precondition of
    `resolve_shared_ctor_sites` fails there was not established; if the lane is meant
    to have the rows, that is a defect of the base.
16. **`class_layout_typed_masks` has no contributor found** (Verification 6, open choice 10):
    either the typed-tier mask of `emit_class_rows` is dead code, or its intended input
    is not the one `add_row` already used.
17. **A facts corpus in the repository.** The benchmark manifest is the engine release's
    `v8-v5` directory (delta 21); `check-splay.js` needs `gczeal`, which the night shell
    lacks.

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
  open choice 8; follow-ups 7 to 9; spec deltas 13 and 14. (Open-choice numbers in this
  entry are revision 2's; revision 3 renumbered them.)
- Size: production about 230 added (was about 235), 7 tasks: unchanged against the flag.

**Revision 3 (2026-12-12): plan review round 1.** Three reviewers read revision 2
(`baea238`) against `3681f78`: Claude, Codex and Astra, each **CHANGES REQUIRED**. Every
finding was checked against the base, and every route a finding named was run on the
prototype before it was answered. Dispositions: **fixed**, **adopted in part** (with what
was not taken and why), **rebutted** (with the evidence).

### Plan review round 1

| Finding | Disposition | What was done, and the evidence |
|---|---|---|
| **Astra H1**: region tables exist; the mask fix came after both tables were built and consumed | fixed | the rule is in `LayoutPlan::add_row`, the common producer; unit tests on `add_row`, `prefix_masks` and `table_slot_fact` with a positive public mask and a negative private position; red on R7 (Task 3). In part: `add_region_tables` itself is not driven by a test, only its inputs and its reader |
| **Claude H1, Codex H1, Astra H2**: D6m is reachable | fixed | three routes run (`r3/fx/d6m.js`, `mis.js`), both pipelines; D6m killed on the public row and on `[P, a]`; a required kill (Task 5) |
| **Claude H1**: a `new` site predicted as C, called with F | fixed | run in both pipelines, identical; F's `this` carries C's key with an empty opaque slot and is never stamped; G's private fills C's opaque slot. Written up as "What a key proves", follow-up 10 |
| **Codex H2, Astra H3**: the L3/L4 equivalence argument is unsound | fixed | both fixtures built with the routes named; L3 and L4 killed, L1/L2 unaffected (Task 7). The engine-free template option was not needed |
| N3, N4 (shared finding 3) | fixed | N3 alone and N4 alone survive, both together are killed by the F2 fixture; the two conditions are one fact, so one becomes a `debug_assert!` and N3 is a required kill (Task 4). The `debug_assert!` form itself is not compiled yet |
| the spec's "foreign private first" case | fixed | reachable through the misprediction route (G under T's key: SLOTS cleared); a row of `private-add-check.js` |
| **Codex M3**: D9 provenance contract | fixed | "What a key proves": what a matching word proves and does not, which mismatches are rejected and tested, which are trusted compiler output; `nFields` against the row length is open choice 7, tried from the hook (`prov.js`: not reachable) |
| **Claude M1, Codex M4**: Task 1's legacy-cap test cannot pass | fixed | replaced by four tests with primary events below 64 for the total-cap half; green on the prototype, each red on its mutant S1 to S4; `Admit` derives `Debug, PartialEq` |
| **Codex M4**: S6 needs a direct `private_inits` site assertion incl. a non-`this` receiver | adopted in part | the unit test of `init_hidden_elem` asserts the site table directly for a `this` and a non-`this` receiver (Task 1). **(Round 2: no such test existed in revision 3; see "Plan review round 2".)** No program can kill S6: measured over nine programs with exact rows, slots and `private_inits`; recorded as a survivor with the reason |
| **Codex M4**: the restamp decision tested through the emission callers, not `lowered_restamp` | adopted in part | MIR callers: `mir-lacks=restamp`, red at the base and on C3 (measured). Baseline callers: no observable (a restamp emitted there is refused by the runtime, the word is the same); unit test of the shared function and reading (Task 2) |
| **Codex M4**: C3/C4 with a private-last class without a delegate | fixed | `private-rows-last.js`; C3 and C4 both killed (measured) |
| **Codex M4**: R1's fixture, R3 | fixed | `private_on_both_sides`; R1 measured to survive every program; R3 recorded as redundant |
| **Astra M5, Codex M4**: assertions in the commit where the behaviour lands; TYPES in Task 6 | fixed | Task 3 cites no `guard.ctor` count; Task 5 masks TYPES and has two red/green pairs; TYPES assertions and the TYPES-without-SLOTS reading are in Task 6 |
| **Claude L1**: `mir-lacks=ctor.stamp` probably passes at the base | **rebutted** | measured: the base dump of that class has one `ctor.stamp`, two `restamp`, one `publish_layout` (`r3/compiler-mutants/lred.js`); all three directives are red at the base |
| **Claude L2**: matrix b, d red on a precondition, not on D9 | fixed | D6 lands first inside Task 5; preconditions asserted separately |
| **Codex M4**: baseline matrix selection without an unsupported directive | fixed | rows a and c in `private-stamp-keyless.js`, selected by the observed word, any third state fails; weakness stated, D4a/D4b required kills in the strict AOT tier, follow-up 11 |
| **Codex M4**: prefill with a real `[P, a]` candidate, a positive control, a mutant | adopted in part | no such candidate can exist (`ctor_formal_prefix`; the PF mutant is never reached, measured). The file is a guard, labelled as one; positive control is the existing `mir-new-this-init.js`; the two-change mutant was not run |
| **Claude M2, Codex M5, Astra M4**: the facts gates | fixed | manifest from `3681f78`, pref cohorts, exact `private_inits`, per-program MIR; green in both modes, red on three tampered expectations; new fixtures compared separately on both builds with committed expected diffs (pref-off and mixed). In part: the wrong-slot and wrong-mask negative controls of the expected-diff comparison are specified, not yet run |
| the `init_hidden_elem` receiver change as a listed delta with a pref-off fixture | fixed | spec delta 15; `private-facts-prefoff.js`, measured (three `private_inits` lines, MIR byte-equal) |
| **Claude M3, Codex M7**: disk for cargo test and clippy | fixed | 9.4 GB free; the unit-test target is 0.6 GB (measured). Clippy and the workspace total are still unrun and listed so |
| **Claude M4, Codex M7**: jit-tests never ran on 1b code | adopted in part | `fields` and `class` run in both lanes on both builds: equal, zero failed. The full run is still Task 0 and Verification 5. Scoped jstests are specified, and blocked on sources that need a download |
| **Astra M6, Codex M7**: the snapshot fallback | fixed | the script runs and passes on both builds; both restores required; the `Box` stamp is stated as unit-tested only, not observed |
| **Claude M5**: privates-only with a two-phase delegate | fixed | measured: no row, `ctor_nslots` 1 to 3; test row, expected facts change, open choice 3 |
| **Claude L3, Codex low, Astra M7**: timing | fixed | run 3 re-measures the per-field cost on class-word objects and adds a two-phase class; whole-program differences stated; the attribution is marked an unprofiled hypothesis; analyzer validates cells, pairing and exit status; build order alternates; logs kept |
| **Claude L4**: the vouch duplicates `PlainStore`'s policy | **rebutted** | built and timed: fixtures equal, about 28 ns slower per define (the prototype-chain walk a define does not need; round 2: 29 to 37 ns in a run with a kept log). The define keeps its own predicate, with the reason at the site and in the owner table (Task 6) |
| **Claude L5**: `heap.rs:787-789` | fixed | Task 1 states it is unchanged and why |
| **Claude L6**: stale references | fixed | `proto-v1`, the `Installed()` comment and cases (the compiled ones are pasted), the D10 step (answered by `lower/stamps.rs:20-22`) |
| **Claude nit**: `expand_ctor_row` drops the cap count | fixed | one line and an assertion in `cap` |
| **Claude nit**: open choice 8's precedent | fixed | noted in open choice 6 |
| **Codex low**: baseline first-stamp ownership | fixed | the owner table says the baseline first stamp is the runtime's |
| **Codex low**: a common suppression rule inside `emit_class_rows` | adopted in part | the common rule is at `add_row`, earlier than proposed, because the region tables are consumed before `emit_class_rows` (Astra H1) |
| **Codex M6, Astra low**: the user's disposition on the spec changes; 14 deltas | fixed | the three that change the approved premise are marked as the user's (spec deltas, open choices 1 to 3), not decided here. The count is 17 everywhere it is stated |
| **Codex nit**: size and fixture counts | fixed | about 255 added, 43 removed, 7 tasks, 15 night-test files, the same numbers in Global constraints, File structure, Verification 4 and Estimates |
| V3, V4 survivors (Codex low, Astra low) | fixed | kept as stated coverage limits, tied to Task 6 Step 1's reading of the pinned engine path |

Size after the round: production about 255 added (was about 230), 43 removed; 7 tasks
(unchanged); night-test files 15 (were 7). Below the 2x flag.

**Revision 4 (2026-12-12): plan review round 2.** The same three reviewers read revision
3 (`cc5c201`) against `3681f78`, each **CHANGES REQUIRED**. All three accepted round 1's
dispositions (the row-mask owner, D6m, L3 and L4, N3 and N4, the vouch's own predicate),
the size, and D6 as occupancy for slice 1. Every finding below was checked against the
base before it was answered; what it named that can run was run on the prototype
(evidence: `/home/user/nm-logs/1b-plan/r4/`, `/home/user/nm-logs/1b-step0/r4/`).

### Plan review round 2

| Finding | Disposition | What was done, and the evidence |
|---|---|---|
| **Codex High, Astra 1** (and a Claude nit): a stamp's guarantees need a live SLOTS bit; "any other add clears SLOTS" is too wide | fixed | confirmed in the code: the helpers and the exact inline arm write the id with `w0 & keepBits` (`NightRuntime.cpp:5634-5642`, `lower/stamps.rs:87-91`); the add check returns at once for a slot at or past the extension bound (`:7784-7787`). "What a key proves", points 2 and 4, now state the contract as the stamp **and** SLOTS, with the measured stamped-without-SLOTS words (`00010003`, `00010002`). Wording only; D9 is unchanged |
| **Claude H1**: spec section 8's jit-test list and the snapshot tool's unit test are not carried, with no delta | fixed, four items in part | two new night tests, written and run in the four tiers on both builds, equal to the interpreter: `private-semantics.js` (Task 1 Step 0; class evaluated twice and `Reflect.construct` with one `N` among its cases) and `private-fallback.js` (Task 3 Step 6); the pref-off orders in `private-facts-prefoff.js`; the tool's unit test written, run, red on its mutant. Every item is mapped in "Spec section 8: where each item is". In part (deltas 18, 20): no restamp fixtures, no privates-only row, the unresolved fallback is not constructing at the probe, "inlined at its `new` site" is not established, the tool's test uses hand-written rows |
| **Claude M1**: the spec's gate design replaced without a delta; one field order pref off | adopted in part | implemented and run: the protected programs with both field orders and the regression class, the clean pair, doctored row, slot count, mask, MIR and `deleg_restamps` dumps (each red), a build with the revision-8 behaviour (red), table-union coverage with contributors (Verification 6). Not taken, delta 19: 2 of the 14 tables have no contributor anywhere; the regression class's pref-off row is `[a]` at the base; S5 was not rerun under the new script (the doctored dumps and R5 exercise the same branches) |
| **Claude M2**: the expected-diff comparison has no tool | fixed | `r4/facts-diff-expect.sh`, evidence beside the gate script, not committed (no lane has a base build); it normalizes nothing, and why; run: control exit 0 with 33 lines, wrong-slot and wrong-mask each exit 1 naming the line (Task 3 Step 5) |
| **Claude M3**: Task 5's red/green accounting in the baseline tier | fixed | measured with 1a's blanket refusal restored (D4): under `--pipeline baseline` the receivers stay constructing (`800a0007`, `80070003`), so the three stamped-receiver rows moved to Step 4's red set, red in that tier only, green from Step 5 (Task 5) |
| **Claude M4, Codex M, Astra 2**: S6 is said to have a unit test that does not exist | fixed | the test is written: the handler's decision is the pure `private_define_on_this(obj, key)`, tested for `this`, a non-`this` receiver and a non-aliased key; green on the prototype, red on S6 (`left: Some((SourceObjectId(9), EnvSlot(4))), right: None`; `r4/s6-unit-mutant.log`). It is a test of the decision, not of the handler on bytecode; the site map it feeds is asserted by the program fixtures. Counted: 5 tests in `scan.rs`; S6 is a required kill; about 8 more production lines |
| **Claude L1, Codex M, Astra 3**: the head timing cannot be run as written; blank build identities; no ratio; unexpected cells accepted | fixed | `1b-step0/r4/`: `stage4.sh` stages all fifteen programs with their hashes; `time4.sh` records, at the start and the end, the hashes of the wrapper, the shell and the runner each build actually runs, and the requested matrix; `analyze4.py` rejects a log that differs from the requested matrix in any cell, a blank or changed identity, equal shells on the two builds, a missing program hash or a nonzero status (ten synthetic logs, each rejected with its reason; the control accepted), and prints Priv/Pub and PrivSum/PubSum per pass. Run 4 was made with it (Measurement) |
| **Codex M**: scope the exit explanation to the censused shapes or census the others | fixed, and it found a defect | W3priv, W3lead, P5priv, Lpriv, P2 and Priv were censused on both builds and the explanation is stated per shape (Measurement, run 4). **The L shape exits on every construction on prototype v4 and not at the base**: the note leaves a complete hint that `publish_this` did not end. Fixed in prototype v5 (Task 4 Step 3, 11 lines), red on v4 by a MIR directive and by the census, and the night tests, gates and earlier fixtures were run again on v5 |
| **Claude L2**: TPpriv is the P5 shape, not follow-up 4's; nothing splits the per-field cost | adopted in part | relabelled P5priv/P5pub; an `L`-shaped pair (`Lpub`, `Lpriv`) added for follow-up 4's shape; a scratch stub of the define's `CheckPrivateField` body timed as a hypothesis aid (Measurement). A stub of `initelem` was not made: skipping the define changes the object's slots and so the path being measured |
| **Claude L3**: the `PlainStore` number has no log | fixed | built and timed again with the r4 harness, logs kept (`timing4-variant-plainstore.log`, `timing4-variant-gold.log`; Task 6) |
| **Claude L4, Astra 3**: P2's 4% attributed to the vouch as fact | fixed | stated as likely, with V4's measured size (Task 3) |
| **Claude L5**: the benchmark corpora are not named | fixed | there is none in the repository; the step is dropped as spec delta 21, and Verification 7 says what stands in |
| **Codex M**: TYPES-without-SLOTS audit misses `CLASS_WORD_SHALLOW`, `GuardLayout`, the call-receiver claims | fixed, by reading | the table in Task 6 traces each reachable TYPES-only claim to its consumers and cites where each by-slot read requires SLOTS (the slot is dropped unless `claim.slots`, `lower/props.rs:277`, and the others listed there). Nothing was tested; follow-up 13 says so |
| **Codex M**: a program with no MIR function passes the facts gate | fixed | the script fails such a program unless it is listed, and fails a listed program that compiles. Only the second branch could be shown red: no program without MIR can be made (`var x = 1;` compiles 22 functions) |
| **Claude nit**: "open choice 7" for the privates-only rule | fixed | it is open choice 3 |
| **Claude nit**: `y = -1` against `y = 1` | fixed | the Measurement tables write the programs as generated |
| **Claude nit**: `test_stamp_in` does not exist; `translate.rs` tests | fixed | named as a new helper of the test module; File structure says `translate.rs` only gains the field |
| **Claude nit**: spec delta 8's uncovered list | fixed | names R1 at program level, N4 and PF |
| **Claude nit**: the `debug_assert!` also asserts `ctor_layout(key).is_some()` | fixed | the comment cites the producer that checked it (`build/guards.rs:181-186`; Task 4) |
| **Claude nit**: `r3/dis2.js` has no kept output | fixed | `r4/dis2.out` |

Found while doing this, not by a reviewer: the L-shape exit above (spec delta 22, mutant
N5); the MIR dump prints a run-time address, which
made the gate fail on one program after the prototype was rebuilt (masked, follow-up 14);
two facts tables have no contributor in the corpus (follow-up 15).

Size after the round: production about 274 added (was about 255), 44 removed; 7 tasks
(unchanged; three steps added, to Tasks 1, 3 and 4); night-test files 17 (were 15); two
unit tests more. Below the 2x flag (490 lines), and the added tests are the ones spec section
8 lists.

### Plan review round 3

Three reviewers read revision 4 (`71fafb7`): Claude **APPROVED with nits**, Codex and
Astra **CHANGES REQUIRED** with medium and low findings only. All three accept the
`publish_this` fix of Task 4 Step 3, the stamp-and-SLOTS contract, S6's unit test, the
r4 timing harness and the size. Every finding was checked against `3681f78`; what could
run was run on prototype v5 (`/home/user/nm-logs/1b-plan/r5/`).

| Finding | Disposition | What was done, and the evidence |
|---|---|---|
| **Codex M, Astra 1**: the TYPES-without-SLOTS audit cites a producer that cannot produce the claim | fixed, by reading; **corrected again in round 4** | confirmed: the method receiver guard gives `(types, true)` or `(false, false)` (`build/props.rs:855-858`). Revision 5 then named `named_site` as the producer, which was also wrong: it consumes an existing claim (round 4). The lowering trace holds as written: the IC fallback of `field_op` (`lower/props.rs:277`), the re-guard of `proven_recv` at a slotted site (`build/elems.rs:123-158`), `slot_of` (`signature.rs:268`) and `GuardCtor` (`inst_construct.rs:199-212`) |
| **Claude nit**: the audit's "every consumer" omits the guard-miss census and `drop_types` | fixed | two rows added (`lower/guards.rs:59`, `lower/stamps.rs:314-349`); neither reads a slot |
| **Codex M, Astra 2, Claude nit**: delta 19 drops two tables after a fixture that could not reach either producer | fixed for one table; the other is an approval item | `construct_site_keys`: a delegation-only `Class.create` fixture with two prototypes has the rows in the snapshot-tool lane, and so has `check-raytrace.js`; a second gate script compares that lane (status 0, contributor printed; red control status 1). In the in-process lane the idiom yields no row, for `mir-apply-wrapper.js` and raytrace alike; the reason is not established (follow-up 15). `class_layout_typed_masks`: three targeted fixtures in both lanes and every other dump have no line; the failed precondition is that the row mask and the typed mask are `class_view_prims` of the same class and name (Verification 6). Not proven by a test: open choice 10 |
| **Astra 3**: delta 21 drops the benchmark facts comparison although the engine release has `v8-v5` | fixed | the seven `check-*.js` programs are the benchmark manifest. Run now, base against prototype v5: in-process, six programs, `off` and `default`, status 0, 864 MIR functions, facts, output and MIR equal; snapshot tool, seven programs, status 0, facts equal. Excluded in-process: `check-splay.js` (`gczeal` is not defined in the night shell; exits 3 on both builds). None has a private field, which Verification 7 says |
| **Codex M**: the gate does not fail closed on missing coverage inputs; the zero-MIR branch has no control | fixed | `nochange-1b-r5.sh` checks `NOMIR` and `TABLES` before the corpus (status 2 for each, run); `NOCHANGE_DOCTOR="PROGRAM\|nomir\|"` empties both sides' MIR and the unlisted program fails (`doctor-nomir.log`, status 1) |
| **Codex low**: the address mask runs over output and MIR together, unanchored | fixed | stdout is captured apart and compared verbatim; the mask is anchored to the `method.load` instruction line of the MIR text. Same counts as revision 4 (29 and 31 masked; 5074 and 5071 functions) |
| **Codex M**: section 8 reductions are not explicit: the inlined fallback variant; delta 20's oracle | fixed, and a finding | **no class constructor is inlined at `3681f78`** (three conditions in the code; `--viz` frame notes show generic `construct` ops and no instruction of the constructor's script in any caller, also with the `new` sites moved into MIR-compiled functions, which revision 4's fixture did not have). The variant cannot exist: delta 23, open choice 11. Delta 20 states the oracle exactly; the file now also requires "unresolved and a nonzero id" where the word is not constructing; the words are pinned by tier in Task 3 Step 6 |
| **Claude L1**: R5's logged status is `cut`'s; ten controls have no status | fixed | every control rerun with the script's own status appended to its log (the driver reads `$?` with no pipe): R5 status 1, the five doctored dumps 1, `doctor-nomir` 1, `nomir-listed` and `nomir-stale` 1, `nomir-unlisted` 0, the clean pair 0, `tables-uncovered` 1, unreadable inputs 2, the expected-diff control 0 and its negatives 1 (Verification 6 and 7) |
| **Claude L2**: the pref-on night tests do not pin the pref | fixed | a Global constraint; the pin is in the five written files and in the files the plan shows. Rerun: four tiers green on the prototype; on the base all but `private-rows-facts.js`, which is red there by design; the expected diff unchanged (33 lines) |
| **Claude L3, Codex low**: N5's directive can pass vacuously; record the red run on the file that will land | fixed | `mir-lacks=L0, 2` in `private-rows-facts.js`: red on prototype v4 with that message only, the dump shows the guard after the publish in L's constructor; green on v5; a control at the base (Task 4 Step 3). The census stays the behavioural check |
| **Claude L4**: the Owners table lacks `publish_this` ending the complete hint | fixed | a row added; the note's row says "advances" |
| **Claude L5**: the benchmark tool is not under `tools/` and uses best of 7 | listed | spec delta 24, open choice 12 |
| **Claude nit**: `publish_this` is `build/ctors.rs:34-58` | fixed | |
| **Claude nit**: the `debug_assert!` calls `ctor_layout`, which fills a cache | fixed | a pure read: `self.ctor_layouts.get(&key).is_some_and(Option::is_some)` (the field is `ctor_layouts`, `mir/build.rs:1138`) |
| **Claude nit**: the mask could keep cell order by checking one constant offset | not taken | said in Verification 6 and follow-up 14 |
| **Claude nit**: "own opaque slot" is not in the section 8 map | fixed | a row added |
| **Claude nit**: the expected-diff tool's first failure on an absolute path | fixed | recorded as a control (`fde-neg-abspath.log`, status 1; Verification 7) |
| **Claude nit**: timing caveats (unpaired variants, base drift under 2%; the prototype is 0 to 3.3 ns faster on public programs) | fixed | said where the stub and `PlainStore` numbers are quoted and beside the fix5 numbers |

Found while doing this, not by a reviewer: revision 4's `private-fallback.js` had its
`new` sites in the global script, which never reaches the MIR tier, so it could not have
shown an inlined constructor even if one existed (the file is reworked; R5 and D6m still
kill it); `check-raytrace.js` contributes `construct_site_keys` in the tool lane with no
fixture needed.

Size after the round: production about 274 added, 44 removed (unchanged); 7 tasks
(unchanged); 17 night-test files (unchanged). Spec deltas 23 and 24 are new; open choices
10 to 12 are new and are approvals of reductions, not design decisions.

### Plan review round 4

A delta review of revision 5 (`3fbf0cc`): Codex and Astra **CHANGES REQUIRED**, three
small items; every other round-3 disposition was accepted. Evidence:
`/home/user/nm-logs/1b-plan/r6/`.

| Finding | Disposition | What was done, and the evidence |
|---|---|---|
| **Codex**: Task 6's trace calls `named_site` the producer of a TYPES-only claim; it consumes one | fixed, by reading | confirmed: `named_site` requires `Ty::Obj(keys, true, _)`, inherits the receiver's key range and is not slotted (`build/props.rs:696-748`); both property callers try `proven_recv` first (`:288-292`, `:424-432`), which returns the existing receiver for such a site (`build/elems.rs:123-147`), so no guard is emitted and `guard_layout_or` is not reached with a named site. The audit now separates the two: every maker of a `Ty::Obj` is listed with the flags it can give, none gives `(true, false)`, so the claim is representable with no producer found; the named site is where one would be reused. The `field_op`/`slot_of`/`GuardCtor` conclusion is kept and stated as independent of the producer question. The round-3 disposition is corrected in place |
| **Astra Medium**: the snapshot-tool gate strips `private_inits` and leaves their count out of its exit condition | fixed, run | `toollane-1b-r6.sh`: dumps compared whole; a `private_inits` line on either build fails the program and a nonzero total fails the run. Passing run again: status 0 (8 equal, 0 lines). Red controls: one unexpected row and no other difference, status 1, where the r5 script on the same input exits 0; a private field whose row also changes, status 1 (Verification 6) |
| **Codex nit, Astra Low**: the table summary and open choice 10 state unreachability categorically | fixed | both say "no contributor found at `3681f78`"; choice 10 is the acceptance of 13-of-14 coverage and carries Verification 6's qualification (the cells could change between the two reads; not settled); delta 19, follow-up 16 and "What was measured" reworded the same way |

Size after the round: unchanged (production about 274 added, 44 removed; 7 tasks; 17
night-test files). No delta and no open choice is new.

### Plan review round 5 (revision 6, `d220405`): Codex CHANGES REQUIRED, Astra APPROVED with nits

Both found the round-4 items resolved. Shared finding: Task 6's conclusion said a SLOTS
claim comes only from a guard; `new_this.init` and `publish_layout` also carry it by
construction (`signature.rs:1002-1032`, `wasm/mir/build/ctors.rs:334`). Fixed by the coordinator in
revision 7 (wording only): the conclusion names both routes, and the signature citations
name `GuardCtor`, `NewThisInit`, `InitField` and `PublishLayout` at their own lines. Astra
nit: open choice 10's lane counts corrected to six in-process and seven snapshot-tool.
Codex delta on revision 7 (`1e0e85b`): resolved; asked that Verification 6 carry the same
lane counts and that `new_object` be stated apart from `new_this.init`, with the lowering
citation extended to the word store. Done in revision 8.
