# PR 1a: the representation of a private row entry — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-1a` (branch `pr-1a`).

Revision 4 (after plan review round 3 of revision 3, `91cd4e5`: Claude APPROVED with nits,
Codex and Astra CHANGES REQUIRED with low findings only; "Plan review round 3" at the end. It
changes the gate's documented line and the slot-table fixture contract for 1b; no production
code of the plan changes). Revision 3 was written after plan review round 2 of revision 2, `a395095`: Codex and Astra CHANGES
REQUIRED, Claude APPROVED with nits; "Plan review round 2" at the end. It changed the fixture
contracts handed to 1b, the no-change gate's invocation and controls, and the record; **no
production code of the plan changes**). Revision 2 was written
after plan review round 1 (Codex, Astra and Claude, all CHANGES REQUIRED; every
finding and what was done with it is in "Plan review round 1" at the end). Revision 1 is
`12cbe59`.

**Goal:** Everything that lets a constructor's layout row hold a private field, **with no
producer**: nothing in this PR creates a private id, so no program compiles or runs
differently. After it:

1. the compiler has one prefix relation over rows (`row_is_prefix`), and the comparisons of
   two rows call it (five of six; the sixth stays in its standard-library form, on evidence:
   Task 1);
2. `Names` can hold a private id (`intern_private`, `is_private`), and such an id can never
   become an atom;
3. a MIR layout can mark a slot opaque (`Layout.opaque`, `define_field`, `define_opaque`,
   bare `priv` in the text), and all three writers of a layout go through that one rule;
4. the layout table's wire has a second legal entry, `0x8000_0000 | k`; the runtime's parser
   accepts exactly the well-formed ones, and the readers never take one for a name; the ABI
   version is 14;
5. **the runtime's two stamp helpers refuse a target row that has an opaque entry** (new in
   revision 2; the user's decision of 2026-12-10, spec delta 1);
6. the compiler writes that entry for a private id;
7. a private id's entry carries no claim, and the snapshot tool never stamps a row that has
   one.

**Spec:** `docs/superpowers/specs/2026-12-08-private-name-ctor-layouts-design.md`: D1 to D5
(`:57-61`); D2 in full and the no-claim rule (`:111-123`); `Layout` and its three writers
(`:300-319`); the wire and the prefix relation (`:357-378`); the parser's opaque rules
(`:436-437`, `:1026-1027`); ABI (`:509-513`); the reader rules (`:515-528`); the snapshot
tool (`:734-742`); the unit tests (`:895-898`, `:901`, `:902-908`, `:972-974`, `:1007-1011`,
`:1068-1070`); the 1a row of section 9 (`:1237`: 6 tasks, 170-210 production lines) and
"1a changes no behaviour" (`:1247-1248`). Issue: YurtOS/nightmonkey#53. Stack: 4/5 (H #84,
K #85, T #87 merged; then 1a, 1b).

**Base:** `origin/yurt` at `16e0ccc`. Every `file:line` below was read in that tree.

**Tech stack:** Rust (`compiler/`, `nightmonkey/src/main.rs`), C++ (`runtime/`), one fixture
directory, one pinned count in a script. **ABI 13 -> 14** (`runtime/NightRegistration.h:33`;
`compiler/build.rs` and `snapshot/build.rs` scrape it, so no Rust constant is edited).

**Everything below was prototyped again for revision 2** in a scratch clone of `16e0ccc`
(never in this worktree) and built into `/home/user/nm-engine/build-p1a` (deleted afterwards).
The numbers quoted are measured there unless a line says "derived" or "not measured". The
code blocks are that prototype; the executing agent re-creates them test-first and
re-measures every predicted output. Logs: `/home/user/nm-logs/1a-r1-*.log`.

## Step 0 (spec `:1217-1230`): provisional, and it gates 1b

**Decided by the user on 2026-12-10:** Step 0 gates **1b's plan**, not 1a. The numbers below
are accepted as provisional. Before 1b's plan is written there is (a) a cleaner rerun of the
measurement and (b) the user's decision on slices 2 and 3 (the spec's open question 1,
`:1373-1374`). Neither is work for this PR.

For the record, the spec's literal order was missed before this plan existed: it puts Step 0
"before any code" (`:1217`), and three PRs of code (H, K, T) merged without it. That is
reported here; the user's decision above is what replaces the spec's order, not this plan.

Step 0 needs no code. It was run once for revision 1 on `/home/user/nm-engine/build-prt`
(tree-identical to `16e0ccc`), in-process lane, default pipeline, with
`--setpref=experimental.inline_simple_field_initializers=true`; each program is one class,
`function run(n) { var o; for (var i = 0; i < n; i++) o = new C(); return o; }`, a warm-up of
20,000 and then the best of 7 runs of 2,000,000 constructions (`dateNow()`), the whole thing
twice (log: `/home/user/nm-logs/1a-step0.log`):

| Class | ns per construction (pass 1, pass 2) |
|---|---|
| `class E {}` | 136.0, 139.3 |
| `class Q { x = 0; y = -1 }` | 147.9, 156.0 |
| `class P2 { #x = 0; #y = -1 }` | 317.6, 319.2 |

`P2 - Q` is 163 to 170 ns; `Q - E` is 12 to 17 ns. By the spec's formula
(`Priv_after_slice1 ~= Pub + (P2 - Q)`, `:1220`), a class whose public construction costs what
`Q` costs here would be at about 2.1x after slice 1, and one at the spec's "about 200 ns"
(`:1226`) at about 1.8x. **Provisional reading: slice 1 alone is far from a 1.25x gate**, as
the spec expected (`:1226-1228`).

**Why these numbers are provisional, not a result:**

- One machine (4 cores), one engine revision, wasmtime's JIT under `wasm-jit-runner`, two
  passes.
- **The spec's census condition is not met.** It asks for zero exits (`:1221-1224`). In all
  three programs no exit of the *constructor* is taken, but one exit of the harness is: a
  `Continue` exit of `run` itself (pc 30, the loop), 4,856 times out of 160,000 iterations in
  the census run, the same count in `E`, `Q` and `P2`. Because it is taken equally in the
  three classes it cancels in both differences **as a count**. Equal counts are not proof of
  equal cost: what the exit costs may depend on the frame it leaves, which differs between
  the three programs. The rerun needs a harness with no exit in the timed loop.
- What was checked in the MIR, on the same programs with 20,000 constructions per run: `Q`
  has two `init_field` ops; `P2`'s constructor has two `js.rt.checkprivatefield` +
  `js.rt.initelem` pairs and no `init_field`.

## Scope

- The seven pieces above with their tests, two wire fixtures, and the pinned count of
  layout-table cases.
- Two refactors that carry no private-name behaviour and are needed so the rule has one owner:
  the prefix comparisons (Task 1) and the three layout writers (Task 3).

## Non-goals (do not plan or build any of this here)

- **No producer.** No scanner change, no `WritePrivate` event, no `private_inits`, no
  `expand_ctor_row` change, no `ctor_note_private_add` (1b). `intern_private` has no caller
  outside tests when this PR merges.
- No add-check rule (D6), no vouched define (1b). `NightAddPropCheck` gets the accessor, not a
  rule.
- **Not the stamp rule D9.** 1a's stamp helpers refuse *every* target row with an opaque
  entry (delta 1); D9, which admits a word constructing with the row's own key, is 1b and
  relaxes this refusal at the same place.
- No jit-test with a private field's row: no program can have one yet. See "What 1a tests of
  the runtime, and what it cannot".
- No change to `NightStoreConforms` or `DefineKeepsTypes` (spec `:527-528`: they compare names
  and never match an opaque entry).
- No compiler-side stamp refusal (the compiled inline stamps; see Task 4 "Every writer of a
  class word" and open question 1).
- No pref-off facts manifest (1b, spec `:1171-1195`).
- No hosted CI dispatch.

## Global constraints

- **No behaviour change for compiler-produced programs.** No test in this PR runs a program
  whose behaviour differs. The evidence is in Verification: for every night test, the facts
  dump and the `--dump-mir` text are equal before and after; both lanes of the night tests and
  the full jit-tests pass; the snapshot flow works at ABI 14. `js` is **not** byte-identical
  to the base (the runtime and the ABI word change). Three guarantees are kept apart in this
  plan (Codex's closing remark): *unchanged behaviour for what the compiler produces* (the
  gates), *safe decoding of a table with opaque entries* (the parser and the readers), and *no
  stamp for such a table's opaque rows* (the helpers' refusal).
- **Readers and the stamp refusal before the parser.** The commit that lets
  `NightParseLayoutTable` accept an opaque entry comes after the commit that makes every
  reader safe for one and makes both stamp helpers refuse such a row (Task 4, commits 2
  and 3). No commit has a parser that accepts what a reader would index the atom table with
  or what a helper would stamp.
- **Runtime before compiler.** Task 4 (the runtime accepts the entry) lands before Task 5 (the
  compiler writes it). Both are in one PR and one ABI version; the order matters only for
  bisecting.
- **Every commit passes `cargo clippy --workspace --all-targets --locked -- -D warnings`** and
  `cargo fmt --all -- --check`, red commits included: a stub that warns is rewritten, not
  allowed. Measured: at Task 1's first commit (where revision 1 would have failed), at
  Task 3's red commit (the `night-compiler` package), and at the head. The executing agent
  runs both at every commit.
- **Red test first.** Each task commits its failing tests, runs them, records the output, then
  commits the change. Two kinds of red are kept apart:
  - *feature absent*: the tests fail because the behaviour is not there yet. Where the tests
    need a new name to compile, the red commit adds it as a stub that is named in the task
    (a stub is the smallest body that compiles and is wrong). A red must fail **in the code
    under test**: the writer tests seed a `Layout` directly, so none of them stops in the MIR
    parser or in the arrangement of its own input;
  - *controls*: the finished check is run against a wrong implementation (a mutant) and must
    report the failure for the stated reason.
  **Task 1 has no feature-absent red**: it is a refactor with no behaviour to add. It commits
  characterization tests that are green at the base's behaviour, then the refactor, and shows
  with mutants that they can fail (org.md "Red test first" names fixes and features; K's plan
  did the same for its refactor).
- **Mutants are re-run at execution and reported per sample**: for each mutant, the tests
  that failed and the first diagnostic. The tables below hold the prototype's results
  (`/home/user/nm-logs/1a-r1-mutants-rust.log`, `1a-r1-mutants-cpp.log`,
  `1a-r1-mutants-callsite.log`); every row was run, none is derived.
- **Scratch edits never reach a commit.** A mutant is applied to one file, built, run, and
  undone with `git checkout -- <file>` before anything else is done. Before every commit,
  `git status --porcelain` and `git diff --stat` are read and show only the task's files.
- **One owner each** (table below).
- **Hosted CI budget.** `AGENTS.md` links no gates document (searched: no link, and no file
  under `docs/` that sets a budget). This plan dispatches no hosted CI; the PR's own checks
  run on the one push that org.md "Review before you push" allows.
- **Disk.** This machine had 5.0 GB free. Measured: a debug `cargo test --workspace` target
  with the settings below is 2.3 GB; a CMake build directory is about 1.9 GB. Do the Rust
  work with `export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`,
  delete the `target` directory before the CMake build, and check `df -h /home/user` before
  each. One run directory of the no-change gate is about 160 MB.
- **Environment trap (this session's machine).** An `rm` guard is first on `PATH` and refuses
  `rm` called from a script (`rm: command not found`, status 127). At `16e0ccc`,
  `python3 -m unittest discover -s scripts/tests` therefore reports `Ran 234 tests ... FAILED
  (failures=22, skipped=10)`, all 22 in `test_snapshot_roundtrip.py`. That is the base's result
  here, not this PR's (1a adds no script test); hosted CI has `rm`. Do not work around the
  guard.
- **Process note.** `docs/agents/org.md` is an older copy of the org rules than
  `/home/user/yurtos-rules/org.md` (spec open question 5, `:1379-1381`). Nothing in this plan
  depends on a rule the two state differently.

## Pieces (checked against `16e0ccc`)

| # | Piece | Where it goes | What is there today |
|---|---|---|---|
| 1 | prefix relation | `row_is_prefix` in `compiler/src/wasm/mir/stamp.rs` (beside `early_key`); `EnvLayout::ext_len` in `compiler/src/wasm/mod.rs`; callers `mod.rs:201-212` (serialized bound), `:1290-1300` (`ext_bound_of`), `:1307-1315` (prefix keys), `nightmonkey/src/main.rs:407-419` (the tool's copy of the bound), `compiler/src/likelier/emit.rs:812` (the row builder; `:1048` is left, Task 1) | six inline comparisons; the serializer's and the tool's bound are the same eleven lines twice |
| 2 | private ids | `compiler/src/ids.rs:430-472` (`Names`); `AtomTable::intern`, `compiler/src/wasm/translate.rs:878-888` | one namespace, every id resolvable by its text |
| 3 | opaque slots in MIR | `compiler/src/mir/module.rs:23-36` (`Layout`); writers `compiler/src/wasm/mir/build/ctors.rs:137-184` (`make_ctor_layout`), `compiler/src/wasm/mir/build/props.rs:802-811` (typed site), `compiler/src/wasm/mir/inline.rs:246-256` (merge); text `compiler/src/mir/print.rs:739-749`, `compiler/src/mir/parse.rs:803-844` | each writer matches on `fields[slot]` itself; `hole` is the only undescribed slot; `priv: val` is a legal field named `priv` |
| 4 | wire, runtime side | `runtime/NightLayoutTable.h:74` (`LayoutRowIsPrefix`), `:254-270` (the check list), `:335-338` (the atom-id test); `runtime/NightRegistration.h:33` (ABI 13) | an entry is an atom id below the atom count |
| 5 | readers | `runtime/NightRuntime.cpp`: `AtomIdChecked` `:1326`, `FillConstructCellFinal` `:7284-7310` (one caller), `night_runtime_new_this_init` `:7321-7345`, `NightSlotTableFor` `:7562-7600`, `NightAddPropCheck` `:7765-7800`; unchanged: `NightStoreConforms` `:2306`, `DefineKeepsTypes` `:2417` | every row entry indexes `RtNames(cx).ids` |
| 6 | stamp helpers | `runtime/NightRuntime.cpp`: `night_runtime_ctor_stamp` `:5638-5657`, `night_runtime_ctor_restamp` `:5663-5698` | they check the word's key and the object's slot span, never what the target row holds |
| 7 | wire, compiler side | `serialize_layout_table`, `compiler/src/wasm/mod.rs:189-226` | `atoms.intern(name)` for every field |
| 8 | claims | `emit_class_rows`, `compiler/src/likelier/emit.rs:2868-2940`, the one place that builds `ClassFieldFacts` (`compiler/src/facts.rs:152`) | claims from the row's masks, ranges and the class view |
| 9 | snapshot tool | `nightmonkey/src/main.rs:402-436` (`row_of`), `:501-527` (the match), no test in the crate | rows matched to heap objects by the text of their names |
| 10 | C++ cases | `tests/runtime/layout_table_test.cpp` (90 cases), `scripts/test-layout-table.py:14` (`EXPECTED = 90`), run hosted by `engine-release.yml` "Layout table unit tests" | |

## Owners (org.md "Single owner for every invariant")

| Invariant | Owner | Everyone else |
|---|---|---|
| "Row `a` is a prefix of row `b`" in the compiler | `row_is_prefix` (`wasm/mir/stamp.rs`) | five of the six comparisons of two `NameId` rows call it and keep only their own conditions; `likelier/emit.rs:1048` keeps `longest.starts_with(a)`, the same relation in its standard-library form, because no gate can tell a wrong call there (Task 1, mutant K3) (the snapshot tool's `chars.starts_with(base)` compares the property names of heap objects as text, not rows of ids; `StampRows` owns it) |
| "The longest row this row is a prefix of" (the add-check bound) | `EnvLayout::ext_len` (`wasm/mod.rs`) | the serializer and the snapshot tool call it; `ext_bound_of` (dead output, see Task 1) keeps its own expression around `row_is_prefix` |
| The same relation over wire values | `LayoutRowIsPrefix` (`NightLayoutTable.h:74`, from H), unchanged | the parser's bound recomputation is the independent check that the two agree (D5) |
| Which `NameId`s are private | `Names` (`intern_private`, `is_private`) | everyone asks `is_private`; nobody inspects the text |
| "A private id is never an atom" | the assertion in `AtomTable::intern` | the serializer and `make_ctor_layout` branch on `is_private` before they would intern |
| What two descriptions of one layout slot agree on, and how many slots can be opaque | `Layout::define_field` / `define_opaque` (`mir/module.rs`) | `make_ctor_layout` (through `describe_row`), the typed-site writer and the inliner's merge call them and act on `false`; the MIR parser calls `define_opaque` for a `priv` slot (its cap) and appends a named field or `hole` directly, always to a fresh slot, so there is no description to agree with |
| The text of an opaque slot | `print.rs` (writer) and `parse.rs` (reader), tied by `priv_roundtrips` | |
| What an entry of the layout table may be (trust boundary: module bytes to runtime) | `NightParseLayoutTable` | readers index without further checks (spec `:517`) |
| "Is this entry opaque", "what key does it name" | `LayoutEntryIsOpaque` (`NightLayoutTable.h`) and `LayoutRowKey` (`NightRuntime.cpp`) | the reader sites; none tests the bit itself |
| Which installed row a named prefill may fill | `NightPrefillRow` (`NightLayoutTable.h`) | `night_runtime_new_this_init` takes its row from it and from nowhere else |
| Which installed rows the stamp helpers may publish | `NightRowStampAllowed` (`NightLayoutTable.h`) | `night_runtime_ctor_stamp` and `night_runtime_ctor_restamp` ask it once each, after the word's own gates and before anything is written; `nightTestStamp` reaches a stamp only through the two helpers |
| The wire value of a private id | `serialize_layout_table` | the fixture `tests/fixtures/layout-wire/private-rows.inc` ties it to the parser |
| "An opaque entry carries no claim" | `emit_class_rows` (spec `:118-123`) | the serializer asserts it and does not repair it; the parser rejects a nonzero claim word |
| Which rows the snapshot tool may stamp | `StampRows` (`nightmonkey/src/main.rs`) | the stamping loop asks `pick` |
| The ABI version | `NightAotAbiVersion` | scraped by `compiler/build.rs` and `snapshot/build.rs` |

## File structure

| File | Task | Kind |
|---|---|---|
| `compiler/src/wasm/mir/stamp.rs`, `compiler/src/wasm/mod.rs`, `compiler/src/likelier/emit.rs`, `nightmonkey/src/main.rs` (the bound) | 1 | production (refactor) |
| `compiler/src/wasm/mir/stamp.rs` and `compiler/src/wasm/translate.rs` (tests and helpers), `tests/fixtures/layout-wire/named-rows.inc` (new), `tests/runtime/layout_table_test.cpp`, `scripts/test-layout-table.py` | 1 | test |
| `compiler/src/ids.rs`, `compiler/src/wasm/translate.rs` (`AtomTable::intern`) | 2 | production |
| `compiler/src/ids.rs` (test module, new), `compiler/src/wasm/translate.rs` (one test) | 2 | test |
| `compiler/src/mir/module.rs`, `mir/print.rs`, `mir/parse.rs`, `wasm/mir/build.rs`, `wasm/mir/build/ctors.rs`, `wasm/mir/build/props.rs`, `wasm/mir/inline.rs` | 3 | production |
| `compiler/src/mir/module.rs`, `mir/ops.rs`, `mir/tests/mod.rs`, `wasm/mir/build/ctors.rs`, `wasm/mir/inline.rs`, `wasm/translate.rs` (tests) | 3 | test |
| `runtime/NightLayoutTable.h`, `runtime/NightRuntime.cpp`, `runtime/NightRegistration.h` | 4 | production |
| `tests/runtime/layout_table_test.cpp`, `tests/fixtures/layout-wire/private-rows.inc` (new), `scripts/test-layout-table.py` | 4 | test |
| `compiler/src/wasm/mod.rs` (`serialize_layout_table`, `LAYOUT_OPAQUE`) | 5 | production |
| `compiler/src/wasm/translate.rs` (two tests) | 5 | test |
| `compiler/src/likelier/emit.rs` (`emit_class_rows`), `nightmonkey/src/main.rs` (`StampRows`) | 6 | production |
| `compiler/src/likelier/emit.rs` (test module, new), `nightmonkey/src/main.rs` (test module, new) | 6 | test |

Six tasks, the spec's six (`:1237`), in the spec's order except that the runtime half of the
wire (Task 4) comes before the compiler half (Task 5). The stamp refusal is part of Task 4.

## What 1a tests of the runtime, and what it cannot

Nothing produces a private id, so no compiled module carries an opaque entry, and no shell
hook can install a table (`nightTestStamp`, `shell/nightshell.cpp:152-201`, selects among the
rows the module installed; `NightInstalledLayoutRow` only reads). So no test of this PR can
run the engine on an installed opaque row. Revision 1 concluded from that that the readers
"cannot be tested in 1a"; the reviewers were right that this conflated *programs* with
*runtime decisions*. Revision 2 tests every decision that can be taken out of the engine
without adding test-only code to a production path, and says exactly what is left.

| Runtime decision | In 1a | What a test of 1a can fail on |
|---|---|---|
| the parser's three rules for an opaque entry | `NightParseLayoutTable`, on bytes | nine cases, mutants P1 to P6 and P9 |
| which installed row a named prefill fills, and that it never crosses an opaque entry | the pure `NightPrefillRow(rows, stampWord, n)`, which `night_runtime_new_this_init` uses for its whole row decision (the three lines that were inline there move into it) | two cases on a synthetic installed table and synthetic stamp words: the request is refused (null, which the caller turns into its existing "not prefilled" return 2) for `[P, a]` at n = 1 and 2 and for `[a, P, b]` at n = 2 and 3, and granted for the named prefix; mutants S1 to S3 |
| which installed rows a stamp helper may publish | the pure `NightRowStampAllowed(rows, layoutId)`, asked by both helpers | two cases on the same synthetic table; mutants S4 to S6 |
| a helper that does not ask `NightRowStampAllowed`, or asks it about another row | **not killable in 1a** | nothing: the helpers need a `JSObject` and an installed table |
| `NightSlotTableFor` adds no (jsid, slot) pair for an opaque entry | **not killable in 1a** | nothing |
| `NightAddPropCheck`'s two name searches never match an opaque entry | **not killable in 1a** | nothing |
| `FillConstructCellFinal` leaves the cell unarmed on an opaque entry | unreachable through its one caller (which has already refused the row) | nothing; kept because the spec names the function (`:520-525`), now as one test inside its existing loop |

For the three "not killable" rows 1a shows only that the edited functions still do what they
did for named rows (night tests and the full jit-tests, both lanes) and that the hunks match
spec 6.2a line by line. Extracting the slot-table build and the two searches into engine-free
templates would make them unit-testable now; it moves about 30 lines of `NightRuntime.cpp`
into the header for a test's sake, and this plan does not do it (open choice 2).

**What 1b must add** (listed so that 1b's plan picks it up; not work for this PR). Each
fixture is a pref-on program plus `nightTestStamp` / `nightClassWord`, and each must be shown
to fail on its mutant:

1. *Stamp helpers: a matrix of six routes, in two kinds* (round 2, Codex and Astra: revision 2
   asked for "one fixture per route, each failing when the helper does not ask", which the
   own-key routes cannot do). 1b replaces 1a's blanket refusal with D9 at the same line: a
   stamp of an opaque row is allowed only for a word that is constructing with the row's own
   key (spec `:572-574`). So a helper that skips the predicate behaves exactly like a correct
   one on the own-key routes. The matrix therefore has **negative delegation cases**, whose
   mutant is "this helper does not ask the predicate" and which must go red on it, and
   **positive controls**, whose mutant is "1a's blanket refusal is still there" (the helper
   refuses every opaque row) and which pass with or without the predicate:

   | # | Helper | Target row | The receiver's word before the call | D9's answer | Kind | Goes red on |
   |---|---|---|---|---|---|---|
   | a | `night_runtime_ctor_stamp` | `[P, a]` | constructing, key 0 | refused: the word is unchanged | negative | the first-stamp helper does not ask |
   | b | `night_runtime_ctor_stamp` | `[P, a]` | constructing, key of `[P, a]` | stamped `[P, a]` | positive control | the blanket refusal kept in the first-stamp helper |
   | c | `night_runtime_ctor_restamp` | `[P, a]` | constructing, key 0 | refused | negative | the restamp helper does not ask |
   | d | `night_runtime_ctor_restamp` | `[P, a]` | constructing, key of `[P, a]` | stamped `[P, a]` | positive control | the blanket refusal kept in the restamp helper |
   | e | `night_runtime_ctor_restamp` | `[a, P, b]`, prefix argument the id + 1 of the installed row `[a]` | constructing, key of `[a]` | refused | negative | the restamp helper does not ask |
   | f | `night_runtime_ctor_restamp` | `[a, P, b]`, the same prefix argument | stamped `[a]`, advance-eligible | refused | negative | the restamp helper does not ask |

   Each helper has its own keyless negative case (a, c), so a guard missing from one helper
   cannot hide behind the other's. For e and f the installed strict prefix is named: `[a]`
   under `[a, P, b]` (the spec's D9 shape, `:618-634`); the fixture asserts from the facts dump
   that both rows are installed and that `nightTestStamp` accepts `[a]` as a proper prefix of
   the target. **Before every hook call** the fixture reads the word (`nightClassWord`) and
   asserts the state in the fourth column (constructing or stamped, the key or the id, and for
   f that it is not advance-ineligible), and asserts that the object's slots cover the target
   row's field count; otherwise an earlier gate of the helper (`NightRuntime.cpp:5645-5653`,
   `:5673-5694`: the word's own tests and `NightSlotsCovered`) can produce the expected
   refusal and the predicate is never reached. For the negative cases the same call on a
   **named** target of the same shape is the control that the route itself stamps: for a and
   c a two-field named row such as `[c, a]` (keyless first stamp and keyless restamp), for e
   and f `[a]` under `[a, c, b]` (round 3, Claude nit: revision 3 named only the second).
2. *Prefill.* An ordinary `[P, a]` program **never asks the runtime for the crossing
   prefill**: `ctor_prefill` stops at the first opaque position and emits none when the named
   prefix is empty (`ctors.rs:478-504` with Task 3's hunk). So a green program proves the
   compiler's refusal, not the runtime's. 1b tests the compiler's refusal with the program
   (`mir-lacks` on the prefill) and relies on 1a's `NightPrefillRow` cases for the runtime's.
3. *Slot table, two fixtures, one per loop* (round 2, Codex and Astra; the order of the adds
   and the observation, round 3, all three reviewers). `NightSlotTableFor` reads rows in two
   loops: the receiver's own row (`NightRuntime.cpp:7575-7577` at `16e0ccc`) and, for every
   installed row that extends it, the entries past the receiver's row (`:7578-7595`).
   Revision 2's shapes, `[P, a]` with extension `[P, a, b]`, put the opaque entry in the
   own-row loop only: the extension loop visits slot 2 alone, which is `b`.

   **What the table decides, and so what a fixture can see.** The slot table has one reader,
   the engine's placement hook `NightShapeForAdd` (`:7650-7685`). It is not consulted by a
   read or a write of an existing property, so "a by-name read reaches slot 1" (revision 3)
   tests nothing about it. And the hook places a name only when the word has SLOTS, the
   table's slot is a fixed slot and **differs from the object's current slot span**
   (`:7671-7674`); at the span the engine's own add puts the property there anyway. So an
   alias added while the span equals the opaque slot lands in that slot with or without the
   mutant. Each fixture therefore fixes the order of the adds so that the opaque slot is a
   hole below the span when the alias arrives:
   - *Extension:* a receiver keyed or stamped `[a]` with SLOTS (span 1), `[a, P, b]`
     installed, at least three fixed slots. **Add `b` first**: the table places it at slot 2
     and leaves slot 1 empty, which is also the evidence that the loop went on past the opaque
     entry and still resolves `b` at slot 2. **Then add the alias.** Correct code has no pair
     for it and the engine puts it at the span (slot 3); the mutant has the pair (alias, 1)
     and places it in slot 1.
   - *Own row:* a receiver constructing with the key of `[P, a]`, SLOTS set, span 0. **Add
     `a` first** (the table places it at slot 1, slot 0 stays empty), **then the alias.**
     Correct code puts it at the span (slot 2); the mutant places it in slot 0.

   **How the placement is observed** (the shell has `nightClassWord` and `nightTestStamp`
   only, no slot reader; 1b's plan picks one and shows it red on the mutant): (i) a direct
   lookup assertion, if 1b adds a test hook that reports a property's slot (works for both
   fixtures); (ii) **own-row fixture only:** slot coverage as a later own-key hook stamp of
   `[P, a]` sees it: with the hole still open the stamp is refused, with the mutant's filled
   slot it is admitted. It cannot serve the extension fixture: the receiver carries `[a]`'s
   key or stamp, and cases e and f refuse a stamp of the opaque `[a, P, b]` from it whether or
   not the hole is filled (round 4, Codex and Astra); (iii) **extension fixture, stamped `[a]`
   receiver that starts advance-eligible:** the word after the alias's add. Derived from
   `NightAddPropCheck` at `16e0ccc` and not run: the bound for `[a]` is 3, so correct code's
   add at slot 3 takes the `slot >= extLen` fast path (`:7759-7765`) and the object stays
   advance-eligible, while the mutant's add at slot 1 is inside the bound, matches no row,
   and sets advance-ineligible (`:7804-7806`). On a receiver *constructing* with `[a]`'s key the
   mutant's add instead clears SLOTS (`:7816-7817`); a fixture on that route asserts the SLOTS
   difference, not eligibility.

   **The alias.** Both fixtures have to establish it: they make the name that is atom `k` of
   the module a public property used by the test, and assert through `--dump-mir` or the atom
   order that it is that atom. **It must differ from every name in the rows involved** (`a`,
   `b`): the hook takes the table's first match, so if atom `k` were `a` the pair (`a`, 0)
   would hide the mutant's pair. Spelling the private name's dump text (`#7.2`) proves
   nothing: that text is never an atom.
4. *Add check, two fixtures, one per search.* `NightAddPropCheck` has the same two loops
   (own row `:7767-7772`, extensions `:7776-7793`).
   - *Own row:* on an object constructing with the key of `[P, a]`, defining the public
     property that is atom `k` must not be found at position 0.
   - *Extension:* on an object stamped `[a]` (a named row; revision 2 asked for "a stamped
     named prefix" of `[P, a]`, which has no nonempty named prefix), with `[a, P, b]`
     installed, defining the alias so that it lands in slot 1, a fixed slot (the hook clears
     on a dynamic slot whatever the search says: `clear = !ext || slot >= nfixed`). The
     extension search must not find it at position 1: the object becomes advance-ineligible
     as for any unpredicted name. The fixture asserts the stamp, SLOTS and eligibility before
     the add, and has a positive control that the search runs for this receiver: with a third
     installed row `[a, c]`, a sibling object that gets `c` at slot 1 stays eligible.

   **Mutants for 3 and 4: four, one per loop**, each "this loop reads
   `ids[entry & 0x7FFF_FFFF]` instead of calling `LayoutRowKey`": the slot table's own-row
   loop, the slot table's extension loop, the add check's own-row search, the add check's
   extension search. Each must be killed by its own fixture; the plan of 1b records which
   fixture killed which mutant, and an own-row fixture going red does not count as coverage
   of an extension loop. (Revision 2's single mutant, in `LayoutRowKey` itself, breaks all
   four loops at once and so cannot show that.)

---

### Task 1: one prefix relation for layout rows

**Files:** `compiler/src/wasm/mir/stamp.rs`, `compiler/src/wasm/mod.rs`,
`compiler/src/likelier/emit.rs`, `nightmonkey/src/main.rs`, `compiler/src/wasm/translate.rs`
(tests), `tests/fixtures/layout-wire/named-rows.inc`, `tests/runtime/layout_table_test.cpp`,
`scripts/test-layout-table.py`.

**What changes.** One function, `row_is_prefix`, and one method, `EnvLayout::ext_len`; five of
the six comparisons of two rows call them. The spec asks for `row_is_prefix` at four sites
(`:366-372`). Revision 2, after review:

- `ext_len` is a method of `EnvLayout` taking a `LayoutKey` (delta 3). The serializer and the
  snapshot tool computed the same bound with the same eleven lines; both now call the method,
  so the tool's bound cannot drift from the serializer's.
- `is_prefix_key` is gone (Astra 7): the prefix-key site keeps its own three conditions inline
  around `row_is_prefix`, as the spec has it (`:371-372`).
- Of the two comparisons in the row builder, which revision 1 left alone, `likelier/emit.rs:812`
  calls `row_is_prefix` (Claude L2: one line, no behaviour change, and a gate kills its
  mutant); `:1048` is left as it is, for the reason under "The call sites" below. `likelier`
  already depends on `crate::wasm` (`likelier/scan.rs:355`).

**Commit 1 (characterization tests; green at the base's behaviour):**
`test: characterize the layout rows' prefix relation and bound`. It adds `row_is_prefix` and
`EnvLayout::ext_len` (not yet called by the five sites), `#[cfg_attr(test, derive(Default))]`
on `EnvLayout` (test builds only, so a test can build a table from hand-made rows; delta 5),
and the tests. Production part of the commit:

```diff
--- a/compiler/src/wasm/mir/stamp.rs
+++ b/compiler/src/wasm/mir/stamp.rs
@@ -5,7 +5,7 @@
 //! word MIR's would.

 use super::abi::*;
-use crate::ids::{ScriptId, Site};
+use crate::ids::{NameId, ScriptId, Site};
 use crate::wasm::translate::{StampCtorIn, TranslateCtx};

 /// The early key of layout `layout_id`: what a class word carries in its
@@ -18,6 +18,14 @@ pub fn early_key(layout_id: u32) -> Option<u32> {
     (layout_id < EARLY_KEY_MAX).then(|| layout_id + 1)
 }

+/// Whether row `a` is a prefix of row `b`. Not strict: a row is its own
+/// prefix, and the empty row is a prefix of every row. The compiler's one
+/// prefix relation over layout rows (D5); `LayoutRowIsPrefix`
+/// (runtime/NightLayoutTable.h) is the same definition over wire values.
+pub fn row_is_prefix(a: &[NameId], b: &[NameId]) -> bool {
+    a.len() <= b.len() && b[..a.len()] == *a
+}
+
 /// The construct-time allocation word for a resolved `new` site:
 /// sentinel + early key + all three validity bits seeded optimistically
 /// -- construction's checked stores maintain them and the ctor-exit stamp
--- a/compiler/src/wasm/mod.rs
+++ b/compiler/src/wasm/mod.rs
@@ -934,6 +934,7 @@ pub fn resolve_helpers(
 /// Analysis-prepass outputs plus the derived pre-translation address blocks:
 /// the likely-facts inputs and tx maps the translator consumes, and every
 /// baked base address (`HelperBases` derives from these).
+#[cfg_attr(test, derive(Default))]
 pub struct EnvLayout {
     pub syn_gname_names: Vec<NameId>,
     pub syn_gnames: HashMap<NameId, u32>,
@@ -1011,6 +1012,19 @@ pub struct EnvLayout {
 }

 impl EnvLayout {
+    /// The length of the longest row that layout `key`'s row is a prefix
+    /// of, itself included: the add-check bound, in fields.
+    pub fn ext_len(&self, key: LayoutKey) -> usize {
+        let fields = &self.likely_class_layouts[&key];
+        self.layout_ctors
+            .iter()
+            .map(|e| &self.likely_class_layouts[e])
+            .filter(|ef| mir::stamp::row_is_prefix(fields, ef))
+            .map(Vec::len)
+            .max()
+            .unwrap_or(fields.len())
+    }
+
     pub fn helper_bases(&self) -> HelperBases {
         HelperBases {
             global_slots_base: self.global_slots_base,
```

`ext_len` uses `row_is_prefix` and is `pub` on a `pub` type, so nothing in this commit is dead
code: `cargo clippy --workspace --all-targets --locked -- -D warnings` exits 0 at this commit
(measured; this is Claude L4, where revision 1's three free functions had no caller until
commit 2). No re-export is needed for that: the tool calls `env.ext_len`, and `likelier` names
`crate::wasm::mir::stamp::row_is_prefix` directly.

The tests:

`compiler/src/wasm/mir/stamp.rs` (added):

```rust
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
```

`compiler/src/wasm/translate.rs` (added):

```rust
    /// The words of a layout-wire fixture (`tests/fixtures/layout-wire/`):
    /// a C array body, which `tests/runtime/layout_table_test.cpp` includes
    /// and hands to the runtime's parser.
    fn wire_fixture(text: &str) -> Vec<u32> {
        text.lines()
            .map(|l| l.split("//").next().unwrap())
            .flat_map(|l| l.split(','))
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| match w.strip_prefix("0x") {
                Some(h) => u32::from_str_radix(h, 16),
                None => w.parse(),
            })
            .map(|w| w.expect("a fixture word"))
            .collect()
    }

    /// A layout environment whose table is `rows`, in layout id order.
    fn env_of(rows: &[Vec<NameId>]) -> crate::wasm::EnvLayout {
        let mut env = crate::wasm::EnvLayout {
            layout_mode: 2 | crate::wasm::LAYOUT_ANY_TYPES,
            ..Default::default()
        };
        for (i, row) in rows.iter().enumerate() {
            let key = crate::ids::LayoutKey::new(u32::try_from(i).unwrap());
            env.layout_ctors.push(key);
            env.likely_class_layouts.insert(key, row.clone());
        }
        env
    }

    /// `env`'s layout table serialized as the producers do, as words, with
    /// the atom table it filled.
    fn wire_of(env: &crate::wasm::EnvLayout, names: Names) -> (Vec<u32>, AtomTable) {
        let mut atoms = AtomTable::new(names);
        let bytes = crate::wasm::serialize_layout_table(env, &mut atoms);
        let words = bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        (words, atoms)
    }

    /// The fixture's text for `words`, printed when a wire test fails.
    fn wire_text(words: &[u32]) -> String {
        let mut out = format!("{:#x}, {},\n", words[0], words[1]);
        let mut at = 2;
        while at < words.len() {
            let n = words[at] as usize;
            let row: Vec<String> = words[at..at + 2 + 2 * n]
                .iter()
                .map(|w| format!("{w:#x}"))
                .collect();
            out.push_str(&format!("{},\n", row.join(", ")));
            at += 2 + 2 * n;
        }
        out
    }

    /// The rows of a serialized table: (entries, bound).
    fn wire_rows(words: &[u32]) -> Vec<(Vec<u32>, u32)> {
        let mut rows = vec![];
        let mut at = 2;
        for _ in 0..words[1] {
            let n = words[at] as usize;
            rows.push((words[at + 1..at + 1 + n].to_vec(), words[at + 1 + n]));
            at += 2 + 2 * n;
        }
        assert_eq!(at, words.len());
        rows
    }

    /// The bound of every row of one table (an empty row, two equal rows, a
    /// three-deep chain): `EnvLayout::ext_len`, the serialized bound, and
    /// the fixture the runtime's recomputation accepts
    /// (`wire_named_rows_accepted`, layout_table_test.cpp) agree.
    #[test]
    fn ext_len_and_the_serialized_bound_agree_on_named_rows() {
        let mut names = Names::default();
        let [a, b, c, x, d, e] = ["a", "b", "c", "x", "d", "e"].map(|n| names.intern_str(n));
        let rows: Vec<Vec<NameId>> = vec![
            vec![],
            vec![a],
            vec![a, b],
            vec![a, b, c],
            vec![a, b],
            vec![a, x],
            vec![d],
            vec![d, e],
        ];
        // Per row: the length of the longest row it is a prefix of.
        let want: [usize; 8] = [3, 3, 3, 3, 3, 2, 2, 2];
        let env = env_of(&rows);
        let (words, _) = wire_of(&env, names);
        let wire = wire_rows(&words);
        let mut failures = vec![];
        for (i, &key) in env.layout_ctors.iter().enumerate() {
            let len = env.ext_len(key);
            if len != want[i] {
                failures.push(format!("row {i}: ext_len {len}, want {}", want[i]));
            }
            let bound = FIXED_SLOTS_BASE + 8 * want[i] as u32;
            if wire[i].1 != bound {
                failures.push(format!(
                    "row {i}: serialized bound {}, want {bound}",
                    wire[i].1
                ));
            }
        }
        let fixture = wire_fixture(include_str!(
            "../../../tests/fixtures/layout-wire/named-rows.inc"
        ));
        if words != fixture {
            failures.push(format!(
                "the table is not the fixture:\n{}",
                wire_text(&words)
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
```

`tests/fixtures/layout-wire/named-rows.inc` (added):

```
// A layout table of named rows only: an empty row, two equal rows, a
// three-deep prefix chain. Written by the compiler's serializer
// (ext_len_and_the_serialized_bound_agree_on_named_rows,
// compiler/src/wasm/translate.rs) and accepted by the runtime's parser
// (wire_named_rows_accepted, tests/runtime/layout_table_test.cpp).
0x102, 8,
0x0, 0x28,
0x1, 0x0, 0x28, 0x0,
0x2, 0x0, 0x1, 0x28, 0x0, 0x0,
0x3, 0x0, 0x1, 0x2, 0x28, 0x0, 0x0, 0x0,
0x2, 0x0, 0x1, 0x28, 0x0, 0x0,
0x2, 0x0, 0x3, 0x20, 0x0, 0x0,
0x1, 0x4, 0x20, 0x0,
0x2, 0x4, 0x5, 0x20, 0x0, 0x0,
```

The table is the spec's: an empty row, two equal rows (2 and 4), a three-deep chain
(1, 2, 3). The fixture is the serializer's output for it, written once from the test's own
failure message (`wire_text`) and then checked in; it is a C array body, so the C++ test
includes it and the Rust test parses it with `wire_fixture`.

`tests/runtime/layout_table_test.cpp`, after `parse_rejects_order_atom_before_cells`: this is
"the runtime's recomputation" of the spec's sentence (`:972-974`). The parser recomputes every
bound (`NightLayoutTable.h`, check 7) and accepts the compiler's table only if they are the
compiler's.

```cpp
const uint32_t kWireNamedRows[] = {
#include "tests/fixtures/layout-wire/named-rows.inc"
};
template <size_t N>
Bytes Words(const uint32_t (&w)[N]) {
  Bytes t;
  for (uint32_t v : w) {
    t.u32(v);
  }
  return t;
}
void wire_named_rows_accepted() {
  Bytes t = Words(kWireNamedRows);
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 8, &b, 6));
  CHECK(b.rowCount() == 8);
}
```

`CASE(wire_named_rows_accepted),` after `CASE(parse_rejects_order_atom_before_cells),`;
`scripts/test-layout-table.py`: `EXPECTED = 91`. (The repository root is on the test's include
path, `CMakeLists.txt` `night_engine_target`; measured: it builds.)

Run, and the expected output:

```sh
cargo test --locked -p night-compiler --lib -- row_is_prefix ext_len_and; echo "exit $?"
# test result: ok. 2 passed; 0 failed   (exit 0)
cargo clippy --workspace --all-targets --locked -- -D warnings; echo "exit $?"   # exit 0
python3 scripts/test-layout-table.py "$B"; echo "exit $?"     # layout-table: 91 passed
```

**Commit 2 (the refactor):** `refactor: one prefix relation for layout rows`.

```diff
--- a/compiler/src/likelier/emit.rs
+++ b/compiler/src/likelier/emit.rs
@@ -43,6 +43,7 @@ use crate::ids::{
     ArgIndex, FormalIndex, LayoutKey, Pc, RegionRoot, ScriptId, Site, SlotIndex, VarId,
 };
 use crate::opsem::{Prims, PRIM_DOUBLE, PRIM_INT32, PRIM_NULL, PRIM_UNDEFINED};
+use crate::wasm::mir::stamp::row_is_prefix;
 use rustc_hash::FxHashMap as HashMap;
 use rustc_hash::FxHashSet as HashSet;
 /// cover. A class that has a constructor groups with every other class of
@@ -807,9 +808,8 @@ impl LayoutPlan {
                 continue;
             }
             let mut full = full_rows.expand(f);
-            let mut is_two_phase = full.len() > prefix.len()
-                && full.len() <= LAY_CAP
-                && full[..prefix.len()] == prefix[..];
+            let mut is_two_phase =
+                full.len() > prefix.len() && full.len() <= LAY_CAP && row_is_prefix(&prefix, &full);
             if !is_two_phase {
                 if let Some((row, fillers, adds)) = self.local_fill_row(sv, f, &prefix) {
                     full = row;
--- a/compiler/src/wasm/mod.rs
+++ b/compiler/src/wasm/mod.rs
@@ -200,17 +200,7 @@ pub fn serialize_layout_table(env: &EnvLayout, atoms: &mut translate::AtomTable)
         // The add-check bound (see StampCtorIn::ext_bound): the runtime
         // fills the static bound table (the retired guard cells' region)
         // from this at install.
-        let max_len = env
-            .layout_ctors
-            .iter()
-            .filter(|&&e| {
-                let ef = &env.likely_class_layouts[&e];
-                ef.len() >= fields.len() && ef[..fields.len()] == fields[..]
-            })
-            .map(|&e| env.likely_class_layouts[&e].len())
-            .max()
-            .unwrap_or(fields.len());
-        let bound = translate::FIXED_SLOTS_BASE + 8 * u32::try_from(max_len).unwrap();
+        let bound = translate::FIXED_SLOTS_BASE + 8 * u32::try_from(env.ext_len(ctor)).unwrap();
         out.extend_from_slice(&bound.to_le_bytes());
         // Each field's predicted type (`Claim` bits, 0 = none): what the
         // set helpers check a store against to keep TYPES (§4.6), as a
@@ -1305,10 +1295,7 @@ pub fn layout_env(
         let fields = &likely_class_layouts[&key];
         let max_len = layout_ctors
             .iter()
-            .filter(|&&e| {
-                let ef = &likely_class_layouts[&e];
-                ef.len() >= fields.len() && ef[..fields.len()] == fields[..]
-            })
+            .filter(|&&e| mir::stamp::row_is_prefix(fields, &likely_class_layouts[&e]))
             .map(|&e| facts.classes[&e].fields.len())
             .max()
             .unwrap_or(fields.len());
@@ -1323,7 +1310,9 @@ pub fn layout_env(
                 .filter(|&&p| {
                     p != key && {
                         let pf = &likely_class_layouts[&p];
-                        !pf.is_empty() && pf.len() < fields.len() && fields[..pf.len()] == pf[..]
+                        !pf.is_empty()
+                            && pf.len() < fields.len()
+                            && mir::stamp::row_is_prefix(pf, fields)
                     }
                 })
                 .map(|&p| ctor_layout_id[&p])
--- a/nightmonkey/src/main.rs
+++ b/nightmonkey/src/main.rs
@@ -408,16 +408,7 @@ fn main() -> Result<()> {
         let ext_len: Vec<usize> = env
             .layout_ctors
             .iter()
-            .map(|key| {
-                let fields = &env.likely_class_layouts[key];
-                env.layout_ctors
-                    .iter()
-                    .map(|e| &env.likely_class_layouts[e])
-                    .filter(|ef| ef.len() >= fields.len() && ef[..fields.len()] == fields[..])
-                    .map(Vec::len)
-                    .max()
-                    .unwrap_or(fields.len())
-            })
+            .map(|&key| env.ext_len(key))
             .collect();
         for (lid, key) in env.layout_ctors.iter().enumerate() {
             let fields = &env.likely_class_layouts[key];
```

`ext_bound_of` keeps taking the candidate's length from `facts.classes[&e].fields.len()`; only
its comparison changes. The serializer's bound and the tool's bound are now the same call.

Run: the commands of commit 1 again, same output (the fixture comparison now goes through the
serializer's call of `ext_len`: an unchanged table is the evidence that the serialized bound
did not move), then `cargo test --workspace --locked` with `night-compiler`'s lib line at
`141 passed` (base 139).

**Controls (mutants; all run on the finished prototype):**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| R1 `row_is_prefix`: `<=` to `<` (strict) | `row_is_prefix_is_not_strict` | `row_is_prefix([NameId(1), NameId(2)], [NameId(1), NameId(2)]) is not true` |
| R2 `ext_len`: arguments of `row_is_prefix` swapped | `ext_len_and_the_serialized_bound_agree_on_named_rows`, `private_ids_on_the_wire` (Task 5) | `row 0: ext_len 0, want 3` / `row 0: serialized bound 16, want 40` |
| R3 `ext_len`: `min` for `max` | the same two | `row 0: ext_len 0, want 3` |

**The call sites** (Astra 5, Claude M2, Codex Low 1). The unit tests above exercise the
helper, the method and the serializer's call. They do not exercise the other callers, and
`layout_env` cannot be called on hand-built facts (it runs the analysis from a `Source`). Each
remaining call site therefore has a call-site mutant, and the gate that kills it is named
(`/home/user/nm-logs/1a-r1-mutants-callsite.log`):

| Call site | Mutant | Result |
|---|---|---|
| the prefix keys in `layout_env` (`mod.rs:1307-1315`; they feed `StampCtorIn.prefix_keys`, so every `restamp`'s prefix list and the add predictions) | K1: the arguments of `row_is_prefix` swapped | **killed by the no-change gate**: 7 programs `output or MIR differs` (`define-keeps-types`, `mir-accessors`, `mir-ctor-types`, `mir-hoist-guards` first), `141 equal, 7 failed`, exit 1; **and by the night tests**, AOT lane: `FAIL tests/jit-test/night/mir-stamps.js: the compiled module lacks , 0x400b0000, [L`, `147 passed, 1 failed` |
| the two-phase row test in the row builder (`likelier/emit.rs:812`) | K2: the arguments swapped | **killed by the no-change gate only**: `FAIL mir-stamps: facts differ: diff-facts: FAIL: local_restamp: only-old 0, only-new 1, conflict 0; ... output or MIR differs`, `147 equal, 1 failed`, exit 1. The night tests pass with this mutant (148 passed): the gate is what protects this line |
| `ext_bound_of` (`mod.rs:1290-1300`) | not run | **nothing can observe it.** It fills `StampCtorIn.ext_bound`, which is read nowhere in the repository (`grep -rn ext_bound compiler nightmonkey snapshot`: the field, its writer, and test literals that set it to 0). Open choice 3 |
| the tool's bound (`main.rs:407-419`, now `env.ext_len(key)`) | none possible at the call: its one argument is the key it iterates | its vector feeds only the diagnostic counter `snapshot_stamps_short`; the same method is tested through the serializer (R2, R3) |
| a dropped `p != key` at the prefix keys (Claude M2) | equivalent, not a mutant | `pf.len() < fields.len()` already excludes the row itself |

**One comparison is left as it is, on evidence** (changed during the prototype for
revision 2): `likelier/emit.rs:1048`, `let ordered = |a: &[NameId]| longest.starts_with(a);`
in `local_fill_row`. It is the same relation in its standard-library form. The prototype
routed it through `row_is_prefix` and ran the call-site mutant K3 (arguments swapped): **K3
survived every gate** (no-change gate `148 equal, 0 failed`; night tests 148 passed). No
program of the corpus can tell a wrong call there from a right one, so an edit of that line
would be an unverified edit; the line is not touched. The owners table says so, and 1b, which
changes the row builder and can give it a test, picks it up (open question for 1b, 5).

---

### Task 2: private ids in `Names`, and never an atom

**Files:** `compiler/src/ids.rs`, `compiler/src/wasm/translate.rs`.

**Commit 1 (red):** `test: a private id belongs to its binding and is never an atom`. The
tests, plus stubs so they compile:

```rust
    // STUB (red commit): one namespace.
    pub fn intern_private(&mut self, scope: u32, slot: u32) -> NameId {
        self.intern_str(&format!("#{scope}.{slot}"))
    }
    pub fn is_private(&self, id: NameId) -> bool {
        let _ = id;
        false
    }
```

`compiler/src/ids.rs`, a new test module (spec `:896-897`: stable per binding, distinct across
bindings, distinct from `intern` of its own dump text and of `"#x"`):

```rust
#[cfg(test)]
mod tests {
    use super::*;

    /// A private id belongs to its binding: one id per `(scope, slot)`,
    /// and no text names it, its own dump text included.
    #[test]
    fn private_ids_are_per_binding() {
        let mut names = Names::default();
        let before = names.intern_str("#7.2");
        let x = names.intern_str("#x");
        let p = names.intern_private(7, 2);
        let q = names.intern_private(7, 3);
        let r = names.intern_private(8, 2);
        let mut failures = vec![];
        let mut check = |ok: bool, what: &str| {
            if !ok {
                failures.push(what.to_string());
            }
        };
        check(
            names.intern_private(7, 2) == p,
            "the same binding gives another id",
        );
        check(p != q && p != r && q != r, "two bindings share an id");
        check(
            names.lossy(p) == "#7.2",
            "the dump text is not #<scope>.<slot>",
        );
        check(
            p != before,
            "the dump text, interned before, is the private id",
        );
        check(
            names.intern_str("#7.2") == before,
            "the public name changed its id",
        );
        check(
            names.intern_str("#7.3") != q,
            "the dump text, interned after, is the private id",
        );
        check(
            names.lookup(names.get(r).clone().chars()).is_none(),
            "the dump text resolves",
        );
        check(p != x, "#x is the private id");
        for id in [p, q, r] {
            check(names.is_private(id), "a private id is not private");
        }
        let after = names.intern_str("#7.3");
        for id in [before, after, x] {
            check(!names.is_private(id), "a public id is private");
        }
        check(
            names.is_private(q),
            "interning its text made a private id public",
        );
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
```

`compiler/src/wasm/translate.rs`, in `mod tests`:

```rust
/// A private id never gets an atom id.
#[test]
#[should_panic(expected = "a private name is never an atom")]
fn private_id_is_never_an_atom() {
    let mut names = Names::default();
    let p = names.intern_private(7, 2);
    AtomTable::new(names).intern(p);
}
```

Run and the red output (measured with exactly these stubs, `/home/user/nm-logs/1a-red-task2.log`):

```sh
cargo test --locked -p night-compiler --lib -- private_ids_are_per_binding private_id_is_never; echo "exit $?"
```

```
---- ids::tests::private_ids_are_per_binding stdout ----
the dump text, interned before, is the private id
the dump text, interned after, is the private id
the dump text resolves
a private id is not private
a private id is not private
a private id is not private
interning its text made a private id public
---- wasm::translate::tests::private_id_is_never_an_atom stdout ----
note: test did not panic as expected
test result: FAILED. 0 passed; 2 failed          (exit 101)
```

(The two failure blocks are measured; the totals line is what this filter gives.)

**Commit 2 (green):** `feat: a private namespace in Names; AtomTable refuses its ids`.

```diff
--- a/compiler/src/ids.rs
+++ b/compiler/src/ids.rs
@@ -430,6 +430,11 @@ pub struct NameId(pub u32);
 pub struct Names {
     by_val: std::collections::HashMap<JsString, NameId, rustc_hash::FxBuildHasher>,
     vals: Vec<JsString>,
+    /// The private namespace: a class-scope binding `(scope, slot)` that
+    /// holds a private name -> its id. The id is allocated in `vals`, so it
+    /// is unique across both namespaces, and is never entered in `by_val`:
+    /// no text resolves to it.
+    private: std::collections::HashMap<(u32, u32), NameId, rustc_hash::FxBuildHasher>,
 }

 impl Names {
@@ -450,6 +455,27 @@ impl Names {
         id
     }

+    /// The id of the private name the class-scope binding `(scope, slot)`
+    /// holds: one per binding, whatever symbols it holds at run time. Its
+    /// text (`#<scope>.<slot>`) is for dumps only; it is never an atom and
+    /// never resolves a row entry.
+    pub fn intern_private(&mut self, scope: u32, slot: u32) -> NameId {
+        if let Some(&id) = self.private.get(&(scope, slot)) {
+            return id;
+        }
+        let id = NameId(u32::try_from(self.vals.len()).unwrap());
+        self.vals
+            .push(JsString::from(format!("#{scope}.{slot}").as_str()));
+        self.private.insert((scope, slot), id);
+        id
+    }
+
+    /// Whether `id` is in the private namespace: `by_val` does not hold it
+    /// (a public name with the same text has another id).
+    pub fn is_private(&self, id: NameId) -> bool {
+        self.by_val.get(self.get(id)) != Some(&id)
+    }
+
     pub fn get(&self, id: NameId) -> &JsString {
         &self.vals[id.0 as usize]
     }
```

```diff
--- a/compiler/src/wasm/translate.rs
+++ b/compiler/src/wasm/translate.rs
@@ -879,6 +879,10 @@ impl AtomTable {
         if let Some(&id) = self.atom_of.get(&name) {
             return id;
         }
+        assert!(
+            !self.names.is_private(name),
+            "a private name is never an atom"
+        );
         let id = u32::try_from(self.emitted.len()).unwrap();
         self.atom_of.insert(name, id);
         self.emitted.push(name);
```

`is_private` needs no second set (delta 4): a private id is exactly an id whose own text does
not resolve to it, which is what "not entered in `by_val`" (spec `:113-114`) means. It is one
hash lookup; its callers are the serializer (per row entry), `make_ctor_layout` (per row
entry), `emit_class_rows` (per row entry) and the assertion (per new atom), none of them hot.
The scope and slot are `u32` because the scanner's `CKey::Aliased { scope, slot }` carries
them so (spec `:133-134`); 1b passes them through.

Run: the same command, `2 passed`; lib total `143 passed`.

**Controls (all run):**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| N1 `intern_private` also enters the id in `by_val` | `private_ids_are_per_binding`, `private_id_is_never_an_atom`, and four later tests that use a private id (`opaque_entry_claims_nothing`, `private_id_with_a_claim_is_refused_on_the_wire`, `private_ids_on_the_wire`, `public_name_does_not_resolve_an_opaque_slot`) | `the public name changed its id` / `test did not panic as expected` |
| N2 the map is keyed by slot only (`(0, slot)`) | `private_ids_are_per_binding`, `private_ids_on_the_wire` | `two bindings share an id` |
| N3 `is_private` is "the text does not resolve at all" (`.is_none()`) | `private_ids_are_per_binding`, `public_name_does_not_resolve_an_opaque_slot` | `a private id is not private` |
| N4 the assertion removed | `private_id_is_never_an_atom` | `test did not panic as expected` |

---

### Task 3: an opaque slot in a MIR layout, one rule, three writers, `priv`

**Files:** `compiler/src/mir/module.rs`, `mir/ops.rs` (one test literal), `mir/print.rs`,
`mir/parse.rs`, `mir/tests/mod.rs`, `wasm/mir/build.rs`, `wasm/mir/build/ctors.rs`,
`wasm/mir/build/props.rs`, `wasm/mir/inline.rs`, `wasm/translate.rs` (one test).

**The rule** (spec `:303-307`): at one slot, named and named agree iff equal, opaque and opaque
agree, named and opaque never. Today each of the three writers matches on `fields[slot]`
itself. After this task the match exists once, in `Layout`.

**The text** (changed in revision 2; Astra 2, Codex Low 2). `priv` **alone** is an opaque
slot. `priv: T` stays what it is today: a field named `priv` (`print.rs:47-77` prints that
name bare; `parse.rs:401-409`, `:803-826` read it). The colon tells them apart, so `priv` is
**not** added to the printer's reserved words and no printed atom changes. Revision 1 reserved
the word and its parser rejected `priv: val`; that was a regression in the MIR text and is
gone. The test reads bare `priv`, `priv: val` and `"priv": val`.

**The cap** (Codex Low 2, Claude L1). An opaque slot is a position of a constructor's row, and
a row has at most `LAY_CAP` = 16 entries (`compiler/src/constants.rs:73`, spec `:101`).
`define_opaque` owns that limit; the parser has none of its own and reports `define_opaque`'s
refusal. The reason revision 1 gave was wrong: `FieldSet` is a `u32` (`mir/types.rs:374-394`)
and could hold 32 positions; `WORD_BITS` = 16 is the class word's width, not the set's.

**Commit 1 (red; it also moves the three writers and the parser onto the rule):**
`test: an opaque layout slot, through each writer and the text`. This commit contains the
refactor with the opaque half stubbed off, and the tests. Its production content is the green
diff below **with these six differences**, which are the stubs:

| Where | In the red commit |
|---|---|
| `Layout::define_field` | without `if self.is_opaque(slot) { return false; }` |
| `Layout::define_opaque` | body `let _ = slot; false` |
| `inline.rs`, the merge | without the `if lay.is_opaque(i) { ... continue; }` block and its comment |
| `ctors.rs`, `make_ctor_layout` | without the `if names.is_private(n) { return (None, MType::VAL_TOP); }` |
| `print.rs` | unchanged from the base (the `.enumerate()` comes with the arm, or `i` is unused) |
| `parse.rs` | without the `priv` arm |

`Layout::is_opaque` and the `opaque` field are real in the red commit, so a test can seed an
opaque slot directly. So in the red commit the three writers already call `define_field` (and
`describe_row`) and the parser builds a `Layout` in place, with today's behaviour, and nothing
*becomes* opaque. **The pre-existing tests are the characterization of that refactor**: the
run below must show the 143 tests of Task 2's head passing and exactly the five new ones
failing. A sixth failure is a refactor that changed behaviour: stop.

The tests (spec `:1009-1011`: "opaque bit set, no `FieldDef`", the conflict through each of
the three writers, the round trip).

`compiler/src/mir/module.rs` (added):

```rust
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
```

`compiler/src/mir/ops.rs` (added):

```rust
                opaque: FieldSet::EMPTY,
```

`compiler/src/mir/tests/mod.rs` (added):

```rust
/// An opaque slot is `priv` in the text: apart from an undescribed slot
/// (`hole`) and from a field named "priv" (`priv: T`, bare or quoted, as
/// before), through printer and parser.
#[test]
fn priv_roundtrips() {
    use crate::mir::types::FieldSet;
    let line = "  layout L3 = { priv, a: val{int32}, hole, priv, priv: val }";
    let m = parse_ok(&format!("module {{\n{line}\n}}\n"));
    let l = &m.layouts[&crate::ids::LayoutKey::new(3)];
    let named: Vec<bool> = l.fields.iter().map(Option::is_some).collect();
    assert_eq!(named, [false, true, false, false, true]);
    assert_eq!(l.opaque, FieldSet(0b1001), "the opaque positions");
    let name = |i: usize| m.atoms[l.fields[i].as_ref().unwrap().name].to_string();
    assert_eq!((name(1), name(4)), ("a".to_string(), "priv".to_string()));
    let text = print_module(&m);
    assert!(text.lines().any(|l| l == line), "printed as\n{text}");
    assert_roundtrip(&m);
    // A field named "priv" alone, bare and quoted, is the same named field.
    let bare = parse_ok("module {\n  layout L3 = { priv: val }\n}\n");
    let quoted = parse_ok("module {\n  layout L3 = { \"priv\": val }\n}\n");
    let b = &bare.layouts[&crate::ids::LayoutKey::new(3)];
    assert!(b.fields[0].is_some() && b.opaque == FieldSet::EMPTY);
    assert_eq!(bare, quoted);
    assert_roundtrip(&bare);
    // `hole` and `priv` differ in the module, not only in the text.
    let holes =
        parse_ok("module {\n  layout L3 = { hole, a: val{int32}, hole, hole, priv: val }\n}\n");
    assert_ne!(m, holes);
    // The parser has no cap of its own: `define_opaque`'s (a row's 16
    // entries).
    let wide = |n: usize| {
        format!(
            "module {{\n  layout L3 = {{ {}priv }}\n}}\n",
            "hole, ".repeat(n)
        )
    };
    assert_roundtrip(&parse_ok(&wide(15)));
    let e = parse(&wide(16)).expect_err("priv at slot 16");
    assert!(e.msg.contains("`priv` at slot 16"), "{e}");
}
```

`compiler/src/wasm/mir/build/ctors.rs`, a new test module at the end of the file:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use mir::module::{FieldDef, Layout};
    use mir::types::FieldSet;

    /// A constructor's row goes into the module's layout through the
    /// layout's own rule: an opaque position and a named one never agree,
    /// in either order.
    #[test]
    fn describe_row_opaque_slots() {
        let a = mir::entity::AtomId::from_u32(0);
        let named = |slot: usize| {
            let mut fields = vec![None; slot + 1];
            fields[slot] = Some(FieldDef {
                name: a,
                claim: MType::VAL_TOP,
            });
            Layout {
                fields,
                ..Default::default()
            }
        };
        let opaque = |slot: u32| Layout {
            fields: vec![None; slot as usize + 1],
            opaque: FieldSet(1 << slot),
            ..Default::default()
        };
        let priv_a = [(None, MType::VAL_TOP), (Some(a), MType::VAL_TOP)];
        let only_a = [(Some(a), MType::VAL_TOP)];
        let mut failures = vec![];
        let mut l = Layout::default();
        if !describe_row(&mut l, &priv_a) || !l.is_opaque(0) || l.fields[0].is_some() {
            failures.push(format!("the row [priv, a] on an empty layout: {l:?}"));
        }
        if l.fields.get(1).and_then(|f| f.as_ref()).map(|f| f.name) != Some(a) || l.is_opaque(1) {
            failures.push(format!("the named field of [priv, a]: {l:?}"));
        }
        if !describe_row(&mut l, &priv_a) {
            failures.push("the same row again is refused".to_string());
        }
        if describe_row(&mut opaque(0), &only_a) {
            failures.push("a named field accepted on an opaque slot".to_string());
        }
        if describe_row(&mut named(0), &priv_a) {
            failures.push("opaque accepted on a slot a typed site named".to_string());
        }
        if describe_row(&mut named(2), &priv_a) {
            failures.push("a layout describing more slots than the row accepted".to_string());
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
```

`compiler/src/wasm/mir/inline.rs` (added):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::LayoutKey;
    use crate::mir::module::Layout;
    use crate::mir::types::FieldSet;

    const L3: LayoutKey = LayoutKey::new(3);

    /// A module whose layout L3 has one slot per character of `slots`:
    /// `p` an opaque slot, `-` a hole, any other a field of that name.
    /// Built directly, not through the text parser.
    fn module(slots: &str) -> Module {
        let mut m = Module::default();
        let mut l = Layout::default();
        for (i, c) in slots.chars().enumerate() {
            l.fields.push(match c {
                'p' | '-' => None,
                _ => Some(FieldDef {
                    name: m.intern_atom(&[c as u16]),
                    claim: Type::VAL_TOP,
                }),
            });
            if c == 'p' {
                l.opaque = FieldSet(l.opaque.0 | 1 << i);
            }
        }
        m.layouts.insert(L3, l);
        m
    }

    /// `module`'s argument for `m`'s layout L3.
    fn slots(m: &Module) -> String {
        let l = &m.layouts[&L3];
        (0..l.fields.len())
            .map(|i| match &l.fields[i] {
                Some(f) => m.atoms[f.name].to_string(),
                None if l.is_opaque(i) => "p".to_string(),
                None => "-".to_string(),
            })
            .collect()
    }

    /// Merging a callee's layouts keeps its opaque positions and refuses
    /// a slot one side names and the other has opaque.
    #[test]
    fn merge_opaque_slots() {
        // (caller, callee, the merged layout or the refusal)
        let cases = [
            ("", "pa", Ok("pa")),
            ("-a", "p", Ok("pa")),
            ("p", "pa", Ok("pa")),
            ("pa", "-a", Ok("pa")),
            ("a", "p", Err(())),
            ("p", "a", Err(())),
            ("pa", "pp", Err(())),
        ];
        let mut failures = vec![];
        for (caller, callee, want) in cases {
            let mut mm = module(caller);
            let got = merge_module(&mut mm, &module(callee))
                .map(|_| slots(&mm))
                .map_err(|e| e.to_string());
            let ok = match (&got, want) {
                (Ok(merged), Ok(l)) => merged == l,
                (Err(e), Err(())) => e == "inline: layouts disagree on a field",
                _ => false,
            };
            if !ok {
                failures.push(format!("{{{caller}}} + {{{callee}}}: {got:?}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
```

`compiler/src/wasm/translate.rs` (added):

```rust
        prop_sites: &HashMap<Site, PropSiteIn>,
```

`compiler/src/wasm/translate.rs` (added):

```rust
            prop_sites_in: prop_sites,
```

```diff
--- a/compiler/src/wasm/translate.rs
+++ b/compiler/src/wasm/translate.rs
@@ -6643,7 +6645,8 @@ b0(v0: obj{{Function(s1)}}, v1: val):
         ];
         let mut s = script(code, 0);
         s.gcthings = vec![SourceObjectId::new(0)];
-        let build = |k: u32| built_standalone_ctor(h, &source, &opts, &names, &s, a, k);
+        let none = HashMap::default();
+        let build = |k: u32| built_standalone_ctor(h, &source, &opts, &names, &s, a, k, &none);
         // What is wrong with the build for an unrepresentable `k`.
         let wrong = |k: u32| -> Option<String> {
             let (text, row) = build(k);
```

`compiler/src/wasm/translate.rs` (added):

```rust
    /// A constructor whose row is one private id gets an opaque slot, and
    /// no public store resolves to it: not by its name (the id's dump
    /// text), and not through a typed site that names the slot (the
    /// typed-site writer). The controls are the same build with the public
    /// name in the row, and the same typed site on a layout whose slot 0
    /// nothing describes.
    #[test]
    fn public_name_does_not_resolve_an_opaque_slot() {
        let (_, h) = module_with_helpers();
        let mut names = Names::default();
        let p = names.intern_private(7, 2);
        let text = names.lossy(p);
        let public = names.intern_str(&text);
        let source = Source {
            objects: vec![SourceObject::String(JsString::from(text.as_str()))],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let opts = Options::default();
        // FunctionThis; One; StrictSetProp "#7.2"; Pop; RetRval
        let code = vec![
            op_byte(JSOp::FunctionThis),
            op_byte(JSOp::One),
            op_byte(JSOp::StrictSetProp),
            0,
            0,
            0,
            0,
            op_byte(JSOp::Pop),
            op_byte(JSOp::RetRval),
        ];
        let mut s = script(code, 0);
        s.gcthings = vec![SourceObjectId::new(0)];
        // A typed site at the store (pc 2): slot 0 of layout `id` is the
        // stored name.
        let typed = |id: u32| {
            let mut m = HashMap::default();
            m.insert(
                Site::new(ScriptId::new(0), Pc::new(2)),
                PropSiteIn {
                    cell_addr: 0,
                    slot: 0,
                    layout_id: id,
                    hi_layout_id: id,
                    claim: Claim::NONE,
                    range: None,
                    shallow_possible: false,
                },
            );
            m
        };
        let untyped = HashMap::default();
        let build = |n: NameId, sites: &HashMap<Site, PropSiteIn>| {
            built_standalone_ctor(h, &source, &opts, &names, &s, n, K_OK, sites).0
        };
        // The slots of layout `id` in a printed module.
        let layout = |m: &str, id: u32| {
            let head = format!("layout L{id} = ");
            m.lines()
                .find_map(|l| l.trim().strip_prefix(&head))
                .map(str::to_string)
        };
        let own = K_OK - 1;
        let mut failures = Vec::new();
        let named = build(public, &untyped);
        if !named.contains("init_field") || layout(&named, own).is_none_or(|l| l.contains("priv")) {
            failures.push(format!("control, the public row:\n{named}"));
        }
        let opaque = build(p, &untyped);
        if opaque.contains("init_field") {
            failures.push("the public store is an init_field of the opaque slot".to_string());
        }
        if layout(&opaque, own).as_deref() != Some("{ priv }") {
            failures.push(format!(
                "the layout is {:?}, not {{ priv }}",
                layout(&opaque, own)
            ));
        }
        let elsewhere = build(p, &typed(7));
        if layout(&elsewhere, 7).is_none_or(|l| !l.contains(": val")) {
            failures.push(format!(
                "control, the typed site on a free slot wrote {:?}",
                layout(&elsewhere, 7)
            ));
        }
        let on_opaque = build(p, &typed(own));
        if layout(&on_opaque, own).as_deref() != Some("{ priv }") {
            failures.push(format!(
                "the typed site described the opaque slot: {:?}",
                layout(&on_opaque, own)
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
```

(In `translate.rs`, the existing test helper `built_standalone_ctor` gains a `prop_sites`
parameter, which it passes as `prop_sites_in`: the two one-line additions and the existing
caller's hunk above.)

Which writer each test reaches, and how its input is built (the reviewers' "reds that fail for
the right reason"):

| Test | Writer | Input |
|---|---|---|
| `layout_slot_rule` | the rule itself | `Layout::default()` and the two methods |
| `describe_row_opaque_slots` | 1, `make_ctor_layout`'s row | `Layout` values seeded directly (`opaque: FieldSet(1 << slot)`), no parser |
| `public_name_does_not_resolve_an_opaque_slot` | 1 through a whole build, and **2, the typed site** (new in revision 2; Codex Medium 4, Astra 5) | a standalone constructor whose row is one private id, built twice: with a public store of the id's dump text, and with a typed site (`PropSiteIn`) that names slot 0 of the constructor's own layout. Controls: the same build with the public name in the row (`init_field`), and the same typed site on a layout whose slot 0 nothing describes (it writes `{ ...: val }`) |
| `merge_opaque_slots` | 3, the inliner's merge | two `Module`s built directly by `module("pa")` (one layout slot per character), no parser |
| `priv_roundtrips` | the text | the MIR parser, which is what it tests |

Run and the red output (measured with exactly these stubs, `/home/user/nm-logs/1a-r1-red-task3.log`):

```sh
cargo test --locked --no-fail-fast -p night-compiler --lib; echo "exit $?"
```

```
---- mir::module::tests::layout_slot_rule stdout ----
opaque refused on an undescribed slot
an opaque slot has a FieldDef, or no slot
the opaque bit is not exactly slot 1's
opaque refused on an opaque slot
a named field accepted on an opaque slot
the refused field changed the slot
opaque refused at slot 15
the refused slot 16 exists, or a slot past 15 reads as opaque
---- mir::tests::priv_roundtrips stdout ----
parse error: line 2: expected `:`, found `,`
module {
  layout L3 = { priv, a: val{int32}, hole, priv, priv: val }
}
---- wasm::mir::build::ctors::tests::describe_row_opaque_slots stdout ----
the row [priv, a] on an empty layout: Layout { fields: [None, None], opaque: FieldSet(0), named: [], elements: None, closed: false }
the named field of [priv, a]: Layout { fields: [None, None], opaque: FieldSet(0), named: [], elements: None, closed: false }
the same row again is refused
a named field accepted on an opaque slot
---- wasm::mir::inline::tests::merge_opaque_slots stdout ----
{} + {pa}: Ok("-a")
{-a} + {p}: Ok("-a")
{a} + {p}: Ok("a")
{p} + {a}: Ok("a")
{pa} + {pp}: Ok("pa")
---- wasm::translate::tests::public_name_does_not_resolve_an_opaque_slot stdout ----
the public store is an init_field of the opaque slot
the layout is Some("{ \"#7.2\": val }"), not { priv }
control, the typed site on a free slot wrote None
the typed site described the opaque slot: Some("{ \"#7.2\": val }")
test result: FAILED. 143 passed; 5 failed; 0 ignored          (exit 101)
```

Each red is in the code under test: `describe_row` ran and described nothing as opaque; the
merge ran and dropped or overwrote the opaque positions (`Ok(...)` where the test wants an
error or a `p`); the builder interned the private id's text as an atom; and `priv_roundtrips`
stops in the parser because the parser is what it tests. (`control, the typed site on a free
slot wrote None` is red here because the stubbed builder resolves the store as an `init_field`
of the row, so the typed site is never asked; the control is green in the finished code, where
it shows that the typed-site writer does write when the slot is free.)

**Commit 2 (green):** `feat: Layout.opaque with one slot rule for the three writers; priv in MIR text`.
The whole production diff of the task (commit 1 has all of it but the six stubs):

```diff
--- a/compiler/src/mir/module.rs
+++ b/compiler/src/mir/module.rs
@@ -7,7 +7,7 @@ use std::collections::BTreeMap;
 use crate::ids::{EnvSlot, JsString, LayoutKey, RegionRoot, ScriptId};
 use crate::mir::entity::{AtomId, BindingId, EntityVec, FuseId, NativeId, RegionId, SnapObj};
 use crate::mir::func::Func;
-use crate::mir::types::{KeyRange, ObjKind, Type};
+use crate::mir::types::{FieldSet, KeyRange, ObjKind, Type};
 use crate::opsem::TaKind;

 /// One predicted field of a layout: its name and the type its `TYPES`
@@ -19,10 +19,15 @@ pub struct FieldDef {
 }

 /// A predicted instance layout. Field `i` is fixed slot `i`; a `None`
-/// is a slot the module does not describe (`hole` in the text format).
+/// is a slot the module does not describe (`hole` in the text format),
+/// or, with bit `i` of `opaque`, an opaque one (`priv`).
 #[derive(Clone, PartialEq, Eq, Debug, Default)]
 pub struct Layout {
     pub fields: Vec<Option<FieldDef>>,
+    /// The opaque positions: slot `i` holds a property keyed by some
+    /// private name. Occupancy, never identity: such a slot has no
+    /// `FieldDef`, so no by-name op can reach it.
+    pub opaque: FieldSet,
     /// Typed fields with no slot prediction (`named` in the text format):
     /// a `TYPES` claim by name, whose accesses find the slot by IC.
     pub named: Vec<FieldDef>,
@@ -35,6 +40,48 @@ pub struct Layout {
 }

 impl Layout {
+    /// Describe slot `slot` as the named field `def`. `false` (no slot's
+    /// description changes; `fields` may grow by holes up to `slot`) where
+    /// the slot is opaque or holds another definition. With
+    /// `define_opaque`, the one rule for what two descriptions of a slot
+    /// agree on: named with named iff equal, opaque with opaque, never
+    /// named with opaque.
+    pub fn define_field(&mut self, slot: usize, def: FieldDef) -> bool {
+        if self.fields.len() <= slot {
+            self.fields.resize(slot + 1, None);
+        }
+        if self.is_opaque(slot) {
+            return false;
+        }
+        match &self.fields[slot] {
+            None => self.fields[slot] = Some(def),
+            Some(f) => return *f == def,
+        }
+        true
+    }
+
+    /// Describe slot `slot` as opaque. `false` (no slot's description
+    /// changes) where it holds a named field, or is past the entries a
+    /// constructor's row can have (`LAY_CAP`): only such a row has a
+    /// private name.
+    pub fn define_opaque(&mut self, slot: usize) -> bool {
+        if slot >= crate::constants::LAY_CAP {
+            return false;
+        }
+        if self.fields.len() <= slot {
+            self.fields.resize(slot + 1, None);
+        }
+        if self.fields[slot].is_some() {
+            return false;
+        }
+        self.opaque = self.opaque.with(slot as u32);
+        true
+    }
+
+    pub fn is_opaque(&self, slot: usize) -> bool {
+        u32::try_from(slot).is_ok_and(|i| self.opaque.contains(i))
+    }
+
     pub fn named_field(&self, name: AtomId) -> Option<&FieldDef> {
         self.named.iter().find(|f| f.name == name)
     }
--- a/compiler/src/mir/parse.rs
+++ b/compiler/src/mir/parse.rs
@@ -801,47 +801,43 @@ impl Parser {
                     let k = self.layout_key()?;
                     self.expect_punct("=")?;
                     self.expect_punct("{")?;
-                    let mut fields = vec![];
-                    let mut named = vec![];
+                    let mut l = Layout::default();
                     while !self.eat_punct("}") {
                         if self.eat_word("hole") {
-                            fields.push(None);
+                            l.fields.push(None);
+                        } else if self.at_word("priv")
+                            && !matches!(self.peek_at(1), Some(Tok::Punct(":")))
+                        {
+                            // `priv` alone is an opaque slot; `priv: T` is
+                            // a field named "priv", as before.
+                            self.pos += 1;
+                            if !l.define_opaque(l.fields.len()) {
+                                return self.err(format!(
+                                    "layout L{k}: `priv` at slot {}, past a row's last",
+                                    l.fields.len()
+                                ));
+                            }
                         } else if self.eat_word("named") {
                             let name = self.atom()?;
                             self.expect_punct(":")?;
                             let claim = self.ty()?;
-                            named.push(FieldDef { name, claim });
+                            l.named.push(FieldDef { name, claim });
                         } else {
                             let name = self.atom()?;
                             self.expect_punct(":")?;
                             let claim = self.ty()?;
-                            fields.push(Some(FieldDef { name, claim }));
+                            l.fields.push(Some(FieldDef { name, claim }));
                         }
                         if !self.eat_punct(",") {
                             self.expect_punct("}")?;
                             break;
                         }
                     }
-                    let elements = if self.eat_word("elements") {
-                        Some(RegionRoot::new(self.prefixed("r", "a region root")?))
-                    } else {
-                        None
-                    };
-                    let closed = self.eat_word("closed");
-                    if self
-                        .m
-                        .layouts
-                        .insert(
-                            k,
-                            Layout {
-                                fields,
-                                named,
-                                elements,
-                                closed,
-                            },
-                        )
-                        .is_some()
-                    {
+                    if self.eat_word("elements") {
+                        l.elements = Some(RegionRoot::new(self.prefixed("r", "a region root")?));
+                    }
+                    l.closed = self.eat_word("closed");
+                    if self.m.layouts.insert(k, l).is_some() {
                         return self.err(format!("layout L{k} declared twice"));
                     }
                 }
--- a/compiler/src/mir/print.rs
+++ b/compiler/src/mir/print.rs
@@ -739,12 +739,14 @@ pub fn print_module(m: &Module) -> String {
             let fields: Vec<_> = l
                 .fields
                 .iter()
-                .map(|f| match f {
+                .enumerate()
+                .map(|(i, f)| match f {
                     Some(f) => format!(
                         "{}: {}",
                         atom(Some(m), f.name),
                         type_str_in(Some(m), &f.claim)
                     ),
+                    None if l.is_opaque(i) => "priv".into(),
                     None => "hole".into(),
                 })
                 .chain(l.named.iter().map(|f| {
--- a/compiler/src/wasm/mir/build.rs
+++ b/compiler/src/wasm/mir/build.rs
@@ -1135,7 +1135,7 @@ struct Run<'s, 'a> {
     boxed_as: BTreeMap<mir::Value, mir::Value>,
     /// Each constructed layout's fields and claims, registered in the
     /// module (`ctor_layout`); `None` where the table cannot hold them.
-    ctor_layouts: BTreeMap<u32, Option<std::rc::Rc<Vec<(mir::entity::AtomId, MType)>>>>,
+    ctor_layouts: BTreeMap<u32, Option<std::rc::Rc<Vec<(Option<mir::entity::AtomId>, MType)>>>>,
     /// The state `this` (a `Ctor`) is in at every return seen so far
     /// (`Callee::this_out`): `None` before the first, `Some(None)` once
     /// two disagree or one is anything else.
--- a/compiler/src/wasm/mir/build/ctors.rs
+++ b/compiler/src/wasm/mir/build/ctors.rs
@@ -125,7 +125,7 @@ impl<'s, 'a> Run<'s, 'a> {
     pub(super) fn ctor_layout(
         &mut self,
         key: u32,
-    ) -> Option<std::rc::Rc<Vec<(mir::entity::AtomId, MType)>>> {
+    ) -> Option<std::rc::Rc<Vec<(Option<mir::entity::AtomId>, MType)>>> {
         if let Some(l) = self.ctor_layouts.get(&key) {
             return l.clone();
         }
@@ -134,10 +134,12 @@ impl<'s, 'a> Run<'s, 'a> {
         l
     }

+    /// A private id gives `(None, VAL_TOP)`, an opaque slot: its text is
+    /// never interned as an atom.
     pub(super) fn make_ctor_layout(
         &mut self,
         key: u32,
-    ) -> Option<Vec<(mir::entity::AtomId, MType)>> {
+    ) -> Option<Vec<(Option<mir::entity::AtomId>, MType)>> {
         let ctx = self.s.ctx;
         // A constructor's row, or, for a construct through a shared
         // wrapper (`Class.create`'s), the site's or its init delegate's.
@@ -151,11 +153,14 @@ impl<'s, 'a> Run<'s, 'a> {
         let claims = ctx
             .layout_field_types_in
             .get(&crate::ids::LayoutKey::new(key).stamp());
-        let out: Vec<(mir::entity::AtomId, MType)> = si
+        let out: Vec<(Option<mir::entity::AtomId>, MType)> = si
             .fields
             .iter()
             .map(|&n| {
-                let a = self.mm.intern_atom(names.get(n).chars());
+                if names.is_private(n) {
+                    return (None, MType::VAL_TOP);
+                }
+                let a = Some(self.mm.intern_atom(names.get(n).chars()));
                 let claim = match claims.and_then(|m| m.get(&n)).filter(|c| !c.is_none()) {
                     Some(&c) => MType::val(claim_tags(c)),
                     None => MType::VAL_TOP,
@@ -170,18 +175,7 @@ impl<'s, 'a> Run<'s, 'a> {
             .entry(crate::ids::LayoutKey::new(key))
             .or_default();
         l.closed |= closed;
-        if l.fields.len() > out.len() {
-            return None;
-        }
-        l.fields.resize(out.len(), None);
-        for (i, &(a, claim)) in out.iter().enumerate() {
-            match &l.fields[i] {
-                None => l.fields[i] = Some(mir::module::FieldDef { name: a, claim }),
-                Some(f) if f.name == a && f.claim == claim => {}
-                Some(_) => return None,
-            }
-        }
-        Some(out)
+        describe_row(l, &out).then_some(out)
     }

     /// The layout a constructor `k`'s `this` is under construction for,
@@ -216,7 +210,7 @@ impl<'s, 'a> Run<'s, 'a> {
         let Some(fields) = self.ctor_layout(key) else {
             return false;
         };
-        let Some(i) = fields.iter().position(|&(f, _)| f == a) else {
+        let Some(i) = fields.iter().position(|&(f, _)| f == Some(a)) else {
             return false;
         };
         if !n.contains(u32::try_from(i).unwrap()) {
@@ -262,7 +256,7 @@ impl<'s, 'a> Run<'s, 'a> {
         let Some(fields) = self.ctor_layout(key) else {
             return false;
         };
-        let Some(i) = fields.iter().position(|&(f, _)| f == a) else {
+        let Some(i) = fields.iter().position(|&(f, _)| f == Some(a)) else {
             return false;
         };
         let iu = u32::try_from(i).unwrap();
@@ -482,9 +476,11 @@ impl<'s, 'a> Run<'s, 'a> {
             if i >= fields.len() || usize::from(j) >= args.len() {
                 break;
             }
+            // A named prefill stops at an opaque position.
+            let Some(f) = fields[i].0 else { break };
             let named = ks.gcthings.get(gc as usize).is_some_and(|&g| {
                 !g.is_other()
-                    && matches!(ctx.source.object(g), crate::source::SourceObject::String(s) if s.chars() == self.mm.atoms[fields[i].0].chars())
+                    && matches!(ctx.source.object(g), crate::source::SourceObject::String(s) if s.chars() == self.mm.atoms[f].chars())
             });
             if !named {
                 break;
@@ -525,3 +521,71 @@ impl<'s, 'a> Run<'s, 'a> {
         Some((key, t, xs, c))
     }
 }
+
+/// Write a constructor's row into the module's layout `l`: `false` where
+/// `l` already describes more slots than the row has, or one of them
+/// otherwise.
+fn describe_row(l: &mut mir::module::Layout, row: &[(Option<mir::entity::AtomId>, MType)]) -> bool {
+    if l.fields.len() > row.len() {
+        return false;
+    }
+    l.fields.resize(row.len(), None);
+    row.iter().enumerate().all(|(i, &(a, claim))| match a {
+        Some(name) => l.define_field(i, mir::module::FieldDef { name, claim }),
+        None => l.define_opaque(i),
+    })
+}
--- a/compiler/src/wasm/mir/build/props.rs
+++ b/compiler/src/wasm/mir/build/props.rs
@@ -799,15 +799,8 @@ impl<'s, 'a> Run<'s, 'a> {
                 .layouts
                 .entry(crate::ids::LayoutKey::new(k))
                 .or_default();
-            if l.fields.len() <= slot {
-                l.fields.resize(slot + 1, None);
-            }
-            match &l.fields[slot] {
-                None => {
-                    l.fields[slot] = Some(mir::module::FieldDef { name, claim });
-                }
-                Some(f) if f.name == name && f.claim == claim => {}
-                Some(_) => return None,
+            if !l.define_field(slot, mir::module::FieldDef { name, claim }) {
+                return None;
             }
         }
         Some(site)
--- a/compiler/src/wasm/mir/inline.rs
+++ b/compiler/src/wasm/mir/inline.rs
@@ -244,15 +244,20 @@ fn merge_module(mm: &mut Module, k: &Module) -> Result<Maps, String> {
             mine.fields.resize(lay.fields.len(), None);
         }
         for (i, fd) in lay.fields.iter().enumerate() {
+            // An opaque slot has no `FieldDef`: its bit goes first.
+            if lay.is_opaque(i) {
+                if !mine.define_opaque(i) {
+                    return Err("inline: layouts disagree on a field".into());
+                }
+                continue;
+            }
             let Some(fd) = fd else { continue };
             let def = FieldDef {
                 name: maps.atom(fd.name),
                 claim: maps.ty(fd.claim)?,
             };
-            match &mine.fields[i] {
-                None => mine.fields[i] = Some(def),
-                Some(x) if *x == def => {}
-                Some(_) => return Err("inline: layouts disagree on a field".into()),
+            if !mine.define_field(i, def) {
+                return Err("inline: layouts disagree on a field".into());
             }
         }
         for fd in &lay.named {
```

Notes on the hunks:

- `define_field` and `define_opaque` may lengthen `fields` with holes up to `slot` even when
  they return `false`; no slot's *description* changes then (Claude's nit; the doc comments
  say so).
- The parser is rebuilt around one `let mut l = Layout::default()` so that it can call
  `define_opaque` at the append position. 21 lines added, 25 removed, no new branch but the
  `priv` arm.
- `describe_row` is `make_ctor_layout`'s last twelve lines moved into a free function, so the
  "opaque onto a slot a typed site named" conflict has a unit test (delta 5). In a real build
  that order arises only through an inlined construct.
- `ctor_prefill` stops at an opaque position (spec `:317-318`); with no private id in any row
  the `let Some(f) = ... else { break }` never breaks.
- `make_ctor_layout` asks `names.is_private(n)` before `intern_atom`, so a private id's text
  is never interned in the module (spec `:315-316`).

Run: `cargo test --locked -p night-compiler --lib`, `148 passed; 0 failed`.

**Controls (all run):**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| L1 `define_field` ignores the opaque bit | `layout_slot_rule`, `describe_row_opaque_slots`, `merge_opaque_slots`, `public_name_does_not_resolve_an_opaque_slot` | `a named field accepted on an opaque slot` |
| L2 `define_opaque` ignores a named field | `layout_slot_rule`, `describe_row_opaque_slots`, `merge_opaque_slots` | `opaque accepted on a named slot` |
| L3 `define_opaque`: `>=` to `>` (slot 16 allowed) | `layout_slot_rule`, `priv_roundtrips` | `opaque accepted at slot 16` |
| L4 the merge without its opaque block (the spec's "would otherwise drop them", `:311-312`) | `merge_opaque_slots` | `{} + {pa}: Ok("-a")` |
| L5 `make_ctor_layout` without the `is_private` branch | `public_name_does_not_resolve_an_opaque_slot` | `the public store is an init_field of the opaque slot` |
| L6 the printer prints `hole` for an opaque slot | `priv_roundtrips`, `public_name_does_not_resolve_an_opaque_slot` | `printed as` followed by the module text |
| **L7 the typed-site writer writes the slot itself** (the pre-refactor code of `props.rs`) | `public_name_does_not_resolve_an_opaque_slot` | `the typed site described the opaque slot: Some("{ \"#7.2\": val }")` |
| **L8 the parser takes `priv` without looking for the colon** (revision 1's parser) | `priv_roundtrips` | ``parse error: line 2: expected `}`, found `:` `` |
| **L9 the parser sets the bit itself, with no cap** | `priv_roundtrips` | `priv at slot 16: Module { ...` (the parse succeeded) |
| **L10 `describe_row` leaves an opaque entry as a hole** | `describe_row_opaque_slots`, `public_name_does_not_resolve_an_opaque_slot` | `the row [priv, a] on an empty layout: Layout { ...` |

L7 to L10 are new in revision 2. L7 is the mutant revision 1 could not kill.

---

### Task 4: the runtime accepts an opaque entry; no reader takes it for a name; no helper stamps its row; ABI 14

**Files:** `runtime/NightLayoutTable.h`, `runtime/NightRuntime.cpp`,
`runtime/NightRegistration.h`, `tests/runtime/layout_table_test.cpp`,
`tests/fixtures/layout-wire/private-rows.inc`, `scripts/test-layout-table.py`.

This is the trust boundary: the table is module bytes. The parser's rules for an opaque entry
(spec `:359-364`, `:436-437`), each with its own reason string, checked per entry in wire
order inside H's check 3, before the bound recomputation:

| Rule | Reason | Why |
|---|---|---|
| `k` is at most the number of distinct `k` before it in the table (equal for a new one) | `opaque index out of order` | dense first-use numbering: a reader can check it without a count word; a gap and a huge value are the same failure |
| the same opaque value is not earlier in its row | `opaque entry twice in a row` | one class cannot declare a private name twice (spec `:106-107`); a row that repeats one is not something the compiler writes |
| its claim word is 0 | `opaque entry has a claim` | no claim at any level (spec `:118-123`) |

A named entry is still an atom id below the atom count (`atom id out of range`), and an
opaque entry is never compared with the atom count. `opaqueSeen` is at most
`16 * rowCount < 16 * 0x7FFF`: it cannot wrap. The repeat check is at most 15 comparisons
per entry. Both Codex and Astra read this parser and the readers for out-of-bounds access and
found none; the parser is unchanged from revision 1.

#### The stamp refusal (the user's decision of 2026-12-10; spec delta 1)

**The gap the reviewers found** (Astra High 1, Codex Medium 1). Once the parser accepts an
opaque row, a table that holds one can be installed. The two stamp helpers check the word's
key and the object's slot span (`NightRuntime.cpp:5638-5657`, `:5663-5698`), not what the
target row holds; `nightTestStamp` can select an installed row and call either. A parser can
prove a table consistent; it cannot prove that an object owns a private field. So between
"accepted" (1a) and "D9" (1b) there was a callable route to a stamp that claims an opaque
row. "No producer" says the compiler does not write such rows; it does not say an accepted
table cannot contain them.

**The decision:** in 1a both helpers **refuse any target row that has an opaque entry**. 1b
relaxes this to D9 (a word constructing with the row's own key), at the same place.

**The owner:** one predicate on the installed table,
`NightRowStampAllowed(rows, layoutId)` (`NightLayoutTable.h`), asked by both helpers after the
word's own gates and before anything is written or traced. It is about the **target** row
only, so it does not depend on the route:

| Route into a stamp of row `layoutId` | Helper | Its gate today | In 1a, when the row has an opaque entry |
|---|---|---|---|
| first stamp, the word is constructing with key 0 | `night_runtime_ctor_stamp` | `key == 0`, slots covered | refused |
| first stamp, the word is constructing with the row's own key | `night_runtime_ctor_stamp` | `key == layoutId + 1`, slots covered | refused (D9 will admit it) |
| restamp, the word is constructing with key 0 | `night_runtime_ctor_restamp` | `ok = key == 0` | refused |
| restamp, the word is constructing with the row's own key | `night_runtime_ctor_restamp` | `ok = key == layoutId + 1` | refused |
| restamp, the word is constructing with a prefix key (Astra's "the restamp helper also admits a prefix") | `night_runtime_ctor_restamp` | `ok = isPrefix(key)` | refused |
| restamp, the word is stamped with a prefix row | `night_runtime_ctor_restamp` | `ok = isPrefix(idx) && !AdvIneligible` | refused |
| restamp, the word is already stamped with the row | `night_runtime_ctor_restamp` | returns at once, writes nothing | as today (and no such word exists: every route to it is refused) |

The reverse direction needs no rule: a restamp *from* a word of an opaque row *to* a named row
is today's behaviour for a named target, and no word of an opaque row is ever published.

**Every writer of a class word**, checked at `16e0ccc` (`grep -n setExternalWord runtime
shell`, and the compiler's inline forms):

| Writer | Can it publish a stamp of an installed opaque row? | 1a |
|---|---|---|
| `night_runtime_ctor_stamp`, `night_runtime_ctor_restamp` (`NightRuntime.cpp:5657`, `:5698`) | yes, without the refusal | refused (above) |
| `nightTestStamp` (`shell/nightshell.cpp:152-201`) | only through the two helpers | covered by them |
| the baseline tier's constructor exit and the slow path of MIR's inline restamp | they call the two helpers | covered by them |
| MIR's inline `ctor_stamp_inline` and `restamp` (`compiler/src/wasm/mir/lower/stamps.rs`) | they are compiled code: they write a word built from constants the compiler baked from **its own** row, and never read the installed table | **not changed.** A row of the compiler has a private id only if something produces one, and nothing does in 1a. A module that is not the compiler's output can contain any store to the word at all, so no check inside compiled code is a boundary; the helpers are what the runtime can enforce. See open question 1 |
| `NightSetClassWord`, `NightSetConstructingSentinel` (`NightOps.cpp:709-792`) | no: they write the construct-time word (a key, `idx` half 0), not a stamp | unchanged |
| `NightAddPropCheck`, `word \| (1 << pos)` (`NightRuntime.cpp:7813`) | no: it records an added field of the row under construction, and `pos` comes from the name search, which never matches an opaque entry (`LayoutRowKey`) | the accessor |
| `NightClearSlotsBit`, `NightClearClosedBit`, `NightSetAdvIneligible` (`NightObjectWord.h`) | no: they only clear bits or mark ineligibility | unchanged |
| the snapshot tool's stamps in the heap image | yes, without Task 6 | `StampRows` (Task 6) |
| `NightRegExp.cpp:373` | no: the regexp word, not a layout | unchanged |

**What is tested, and what is not.** The predicate is pure and has two cases and three
mutants. That a helper *asks* it cannot be tested in 1a ("What 1a tests of the runtime, and
what it cannot"): there is no way to install an opaque row in an engine test, and adding one
would be test-only code in a production path. 1b's fixture matrix covers the call sites:
keyless first stamp and keyless restamp as the negative case of each helper, the two prefix
restamps, and the two own-key routes as positive controls ("What 1b must add", item 1).

**Commit 1 (red):** `test: opaque entries in the layout table: the parser, the prefill row, the stamp refusal`.
The cases, the fixture, `EXPECTED = 104`, and in `NightLayoutTable.h`, so the cases compile:
`#include <vector>`, the two functions `NightPrefillRow` and `NightRowStampAllowed` in their
final form (shown under commit 2), and two **stub** predicates under them:

```cpp
// STUB (red commit): no entry is opaque.
constexpr uint32_t kLayoutOpaque = 0x8000'0000;
inline bool LayoutEntryIsOpaque(uint32_t) { return false; }
inline bool LayoutRowPrefixIsNamed(const uint32_t*, size_t) { return true; }
```

With the stubs, `NightPrefillRow` is exactly the three lines `night_runtime_new_this_init` has
inline today and `NightRowStampAllowed` is always true: today's behaviour. Nothing in
`NightRuntime.cpp` changes in this commit.

```diff
--- a/scripts/test-layout-table.py
+++ b/scripts/test-layout-table.py
@@ -11,7 +11,7 @@ import sys

 # The number of cases in tests/runtime/layout_table_test.cpp. A build that
 # silently drops cases fails here.
-EXPECTED = 91
+EXPECTED = 104


 def main():
```

```diff
--- a/tests/runtime/layout_table_test.cpp
+++ b/tests/runtime/layout_table_test.cpp
@@ -241,7 +241,8 @@ struct Table {
       }
       t.u32(r.bound >= 0 ? uint32_t(r.bound) : brute ? BruteBound(rows, r) : 0);
       for (size_t i = 0; i < r.fields.size(); i++) {
-        t.u32(uint32_t(0x10 + i));  // claims: arbitrary, not checked
+        // Claims: arbitrary and not checked, but 0 on an opaque entry.
+        t.u32(LayoutEntryIsOpaque(r.fields[i]) ? 0 : uint32_t(0x10 + i));
       }
     }
     return t;
```

`tests/runtime/layout_table_test.cpp` (added):

```cpp
// --- opaque entries ------------------------------------------------------------

constexpr uint32_t kP = kLayoutOpaque;      // the first private name
constexpr uint32_t kQ = kLayoutOpaque | 1;  // the second

void opaque_entry_predicates() {
  CHECK(LayoutEntryIsOpaque(kP));
  CHECK(LayoutEntryIsOpaque(0xFFFF'FFFF));
  CHECK(!LayoutEntryIsOpaque(0));
  CHECK(!LayoutEntryIsOpaque(0x7FFF'FFFF));
  const uint32_t row[] = {1, kP, 2};
  CHECK(LayoutRowPrefixIsNamed(row, 0));
  CHECK(LayoutRowPrefixIsNamed(row, 1));
  CHECK(!LayoutRowPrefixIsNamed(row, 2));
  CHECK(!LayoutRowPrefixIsNamed(row, 3));
  CHECK(LayoutRowPrefixIsNamed(row + 2, 1));
}
void parse_accepts_opaque_rows() {
  // [P], [P,a], [Q,b,c], [a,Q]: bounds 32, 32, 40, 32, with no atom at all
  // for P and Q (atomCount 3).
  Table tab{{{{kP}}, {{kP, 0}}, {{kQ, 1, 2}}, {{0, kQ}}}};
  Bytes t = tab.bytes();
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 4, &b, 3));
  CheckBlockMatches(b, t, tab, false);
}
void parse_rejects_opaque_gap() {
  Bytes t = Table{{{{kP}}, {{kLayoutOpaque | 2}}}}.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 2, &b), "opaque index out of order");
  Bytes first = Table{{{{kQ}}}}.bytes();
  EXPECT_REASON(Parse(first, 1, &b), "opaque index out of order");
}
void parse_rejects_opaque_huge() {
  Bytes t = Table{{{{0xFFFF'FFFF}}}}.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "opaque index out of order");
}
void parse_rejects_opaque_twice_in_row() {
  Bytes t = Table{{{{kP, 1, kP}}}}.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "opaque entry twice in a row");
  // Two rows may share one; one row may hold two different ones.
  Bytes ok = Table{{{{kP, kQ}}, {{kP}}}}.bytes();
  EXPECT_ACCEPTED(Parse(ok, 2, &b));
}
void parse_rejects_opaque_claim() {
  // [a, P]: nfields, a, P, bound, claim(a), claim(P).
  Bytes t;
  t.u32(kFlags).u32(1).u32(2).u32(1).u32(kP).u32(32).u32(7).u32(1);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "opaque entry has a claim");
  Bytes ok;
  ok.u32(kFlags).u32(1).u32(2).u32(1).u32(kP).u32(32).u32(7).u32(0);
  EXPECT_ACCEPTED(Parse(ok, 1, &b));
}
void parse_opaque_is_not_an_atom_id() {
  // An opaque entry is never compared with atomCount, and a named entry
  // still is: with no atoms at all, [P] is accepted and [P,0] is not.
  NightLayoutBlock b;
  Bytes ok = Table{{{{kP}}}}.bytes();
  EXPECT_ACCEPTED(Parse(ok, 1, &b, 0));
  Bytes t = Table{{{{kP, 0}}}}.bytes();
  EXPECT_REASON(Parse(t, 1, &b, 0), "atom id out of range");
}

// --- what the readers decide, on synthetic installed rows ------------------------

// A class word under construction with early key `k` (0: keyless).
constexpr uint32_t CtorWord(uint32_t k) { return 0x8000'0000 | (k << 18); }

// Installed rows 0..3: [a, b], [P, a], [a, P, b], []. Built in each case, not
// at start-up: parse_input_in_reused_heap needs the heap it starts with.
std::vector<std::vector<uint32_t>> Installed() {
  return {{0, 1}, {kP, 0}, {0, kP, 1}, {}};
}

void prefill_row_named_requests() {
  const std::vector<std::vector<uint32_t>> rows = Installed();
  // The row of the word's early key, when it has n entries.
  CHECK(NightPrefillRow(rows, CtorWord(1), 2) == &rows[0]);
  CHECK(NightPrefillRow(rows, CtorWord(1), 0) == &rows[0]);
  CHECK(NightPrefillRow(rows, CtorWord(4), 0) == &rows[3]);
  // RANGES (bit 30) is not part of the key.
  CHECK(NightPrefillRow(rows, CtorWord(1) | 0x4000'0000, 2) == &rows[0]);
  // More fields than the row; keyless; no such row; not under construction.
  CHECK(NightPrefillRow(rows, CtorWord(1), 3) == nullptr);
  CHECK(NightPrefillRow(rows, CtorWord(0), 1) == nullptr);
  CHECK(NightPrefillRow(rows, CtorWord(5), 0) == nullptr);
  CHECK(NightPrefillRow(rows, 1 | (1u << 18), 1) == nullptr);
}
void prefill_row_refuses_opaque() {
  const std::vector<std::vector<uint32_t>> rows = Installed();
  // [P, a]: no named prefill at all (the empty one crosses nothing).
  CHECK(NightPrefillRow(rows, CtorWord(2), 0) == &rows[1]);
  CHECK(NightPrefillRow(rows, CtorWord(2), 1) == nullptr);
  CHECK(NightPrefillRow(rows, CtorWord(2), 2) == nullptr);
  // [a, P, b]: the named prefix [a], and nothing that crosses P.
  CHECK(NightPrefillRow(rows, CtorWord(3), 1) == &rows[2]);
  CHECK(NightPrefillRow(rows, CtorWord(3), 2) == nullptr);
  CHECK(NightPrefillRow(rows, CtorWord(3), 3) == nullptr);
}
void stamp_allowed_named_rows() {
  const std::vector<std::vector<uint32_t>> rows = Installed();
  CHECK(NightRowStampAllowed(rows, 0));
  CHECK(NightRowStampAllowed(rows, 3));
  // An id with no installed row is not this function's to refuse.
  CHECK(NightRowStampAllowed(rows, 4));
  CHECK(NightRowStampAllowed({}, 0));
}
void stamp_refused_for_opaque_rows() {
  const std::vector<std::vector<uint32_t>> rows = Installed();
  // An opaque entry anywhere in the target row: first or not.
  CHECK(!NightRowStampAllowed(rows, 1));
  CHECK(!NightRowStampAllowed(rows, 2));
}

// (Task 1's kWireNamedRows, Words and wire_named_rows_accepted are here.)

const uint32_t kWirePrivateRows[] = {
#include "tests/fixtures/layout-wire/private-rows.inc"
};
void wire_private_rows_accepted() {
  Bytes t = Words(kWirePrivateRows);
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 4, &b, 3));
  CHECK(b.rowCount() == 4);
}
void wire_private_rows_collapsed_rejected() {
  // The same table with Q written as P (one value for every private name):
  // [P] is then a prefix of [P,b,c], and its bound is wrong.
  Bytes t;
  for (uint32_t v : kWirePrivateRows) {
    t.u32(v == kQ ? kP : v);
  }
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 4, &b, 3), "wrong bound");
}
```

`tests/runtime/layout_table_test.cpp` (added):

```cpp
    CASE(opaque_entry_predicates),
    CASE(parse_accepts_opaque_rows),
    CASE(parse_rejects_opaque_gap),
    CASE(parse_rejects_opaque_huge),
    CASE(parse_rejects_opaque_twice_in_row),
    CASE(parse_rejects_opaque_claim),
    CASE(parse_opaque_is_not_an_atom_id),
    CASE(prefill_row_named_requests),
    CASE(prefill_row_refuses_opaque),
    CASE(stamp_allowed_named_rows),
    CASE(stamp_refused_for_opaque_rows),
    // CASE(wire_named_rows_accepted), from Task 1
    CASE(wire_private_rows_accepted),
    CASE(wire_private_rows_collapsed_rejected),
```

Fourteen `CASE(...)` lines in all after `CASE(parse_rejects_order_atom_before_cells),`
(thirteen new, with Task 1's `wire_named_rows_accepted` between the stamp cases and the
private wire cases). The four spec cases (`:1026-1027`) are `parse_rejects_opaque_gap`,
`parse_rejects_opaque_huge`, `parse_rejects_opaque_twice_in_row`, `parse_rejects_opaque_claim`.

`tests/fixtures/layout-wire/private-rows.inc` is the contract between this task and Task 5:
rows `[P]`, `[P, a]`, `[Q, b, c]`, `[a, Q]`, written here by hand from the wire definition and
then required of the compiler's serializer in Task 5. The spec's three rows (`:902-904`) plus
a fourth with an opaque entry after a named one (delta 10):

```
// A layout table with opaque entries: [P], [P, a], [Q, b, c], [a, Q], P and
// Q two private names (0x80000000 | k, k dense in first-use order). Written
// by hand from the wire definition (runtime/NightLayoutTable.h); accepted by
// the runtime's parser (wire_private_rows_accepted,
// tests/runtime/layout_table_test.cpp) and required of the compiler's
// serializer (private_ids_on_the_wire, compiler/src/wasm/translate.rs).
0x102, 4,
0x1, 0x80000000, 0x20, 0x0,
0x2, 0x80000000, 0x0, 0x20, 0x0, 0x0,
0x3, 0x80000001, 0x1, 0x2, 0x28, 0x0, 0x0, 0x0,
0x2, 0x0, 0x80000001, 0x20, 0x0, 0x0,
```

`wire_private_rows_collapsed_rejected` is the runtime half of the spec's D4 mutation
(`:906-908`): with one value for both private names, `[P]` becomes a prefix of the three-field
row, the recomputed bound is 40 and the table says 32.

The synthetic installed table of the four new cases is `[a, b]`, `[P, a]`, `[a, P, b]`, `[]`;
the synthetic stamp word is the construct-time word of key `k` (`0x8000_0000 | k << 18`).
`prefill_row_refuses_opaque` is the runtime's refusal that revision 1 deferred to a 1b program
which could never have asked for it (Codex Medium 2, Astra 4).

Build and run, and the red output (measured with exactly these stubs,
`/home/user/nm-logs/1a-r1-mutants-cpp.log`, entry RED1):

```sh
cmake --build "$B" --target night-layout-test -j4 > "$L/lt-build.log" 2>&1; echo "exit $?"
python3 scripts/test-layout-table.py "$B"; echo "exit $?"
```

```
FAIL opaque_entry_predicates: LayoutEntryIsOpaque(kP) (line 555)
FAIL parse_accepts_opaque_rows: (Parse(t, 4, &b, 3)) == nullptr (line 572)
FAIL parse_rejects_opaque_gap: expected "opaque index out of order", got "atom id out of range" (line 578)
FAIL parse_rejects_opaque_huge: expected "opaque index out of order", got "atom id out of range" (line 585)
FAIL parse_rejects_opaque_twice_in_row: expected "opaque entry twice in a row", got "atom id out of range" (line 590)
FAIL parse_rejects_opaque_claim: expected "opaque entry has a claim", got "atom id out of range" (line 600)
FAIL parse_opaque_is_not_an_atom_id: (Parse(ok, 1, &b, 0)) == nullptr (line 610)
FAIL prefill_row_refuses_opaque: NightPrefillRow(rows, CtorWord(2), 1) == nullptr (line 645)
FAIL stamp_refused_for_opaque_rows: !NightRowStampAllowed(rows, 1) (line 663)
FAIL wire_private_rows_accepted: (Parse(t, 4, &b, 3)) == nullptr (line 691)
FAIL wire_private_rows_collapsed_rejected: expected "wrong bound", got "atom id out of range" (line 702)
layout-table tests: 93 passed, 11 failed          (the script exits 1)
```

Every parser case is rejected today for the right reason: an entry with the top bit is an atom
id out of range. That is also why the readers and the helpers are safe at the base.

**Commit 2 (the readers and the stamp refusal):**
`feat: layout row readers never take an opaque entry for a name; stamp helpers refuse its row`.
The real predicates replace the stubs, the reader sites use them, and both stamp helpers ask
`NightRowStampAllowed`. The parser is unchanged in this commit, so no table with an opaque
entry can be installed yet.

```diff
--- a/runtime/NightLayoutTable.h
+++ b/runtime/NightLayoutTable.h
@@ -15,6 +15,7 @@
 #include <string.h>  // memcpy, memmove

 #include <algorithm>  // std::equal, std::lexicographical_compare, std::sort
+#include <vector>

 #include "runtime/NightEnv.h"           // NightEnvDesc, NightEnvDescHeaderWords
 #include "runtime/NightRegistration.h"  // NightAotAbiVersion
@@ -76,6 +77,46 @@ inline bool LayoutRowIsPrefix(const uint32_t* a, size_t an, const uint32_t* b,
   return an <= bn && std::equal(a, a + an, b);
 }

+// A row entry with this bit is opaque: its slot holds a property keyed by
+// some private name (occupancy, never identity). The low bits number the
+// private names of one table; any other entry is an atom id
+// (`LAYOUT_OPAQUE`, compiler/src/wasm/mod.rs).
+constexpr uint32_t kLayoutOpaque = 0x8000'0000;
+inline bool LayoutEntryIsOpaque(uint32_t entry) {
+  return (entry & kLayoutOpaque) != 0;
+}
+
+// Whether none of a row's first n entries is opaque.
+inline bool LayoutRowPrefixIsNamed(const uint32_t* row, size_t n) {
+  return std::none_of(row, row + n, LayoutEntryIsOpaque);
+}
+
+// The installed row a named prefill of `n` fields fills, for an allocation
+// whose stamp word is `stampWord`: the row of the word's early key, when it
+// has `n` entries and none of them is opaque (a named prefill stops before
+// the first opaque entry). Null: not prefilled.
+inline const std::vector<uint32_t>* NightPrefillRow(
+    const std::vector<std::vector<uint32_t>>& rows, uint32_t stampWord,
+    uint32_t n) {
+  uint32_t half = stampWord >> 16;
+  uint32_t k = (half & 0x8000) ? (half >> 2) & 0xfff : 0;
+  if (k == 0 || k - 1 >= rows.size() || rows[k - 1].size() < n ||
+      !LayoutRowPrefixIsNamed(rows[k - 1].data(), n)) {
+    return nullptr;
+  }
+  return &rows[k - 1];
+}
+
+// Whether the stamp helpers may publish installed row `layoutId`: never a
+// row with an opaque entry, whatever the object's word (PR 1a; D9 admits a
+// word constructing with the row's own key). An id with no installed row
+// is not this function's to refuse.
+inline bool NightRowStampAllowed(
+    const std::vector<std::vector<uint32_t>>& rows, uint32_t layoutId) {
+  return layoutId >= rows.size() ||
+         LayoutRowPrefixIsNamed(rows[layoutId].data(), rows[layoutId].size());
+}
+
 // The atom table: `u32 count`, then `count` x (`u32 char_len`, `char_len` x
 // LE `u16`). Visits each atom that decodes completely, in order, as
 // each(chars, clen); returns how many. 0 when len < 4. The length test is a
```

```diff
--- a/runtime/NightRuntime.cpp
+++ b/runtime/NightRuntime.cpp
@@ -1330,6 +1330,15 @@ static inline JS::HandleId AtomIdChecked(JSContext* cx, uint32_t atomId) {
   return (*RtNames(cx).ids)[atomId];
 }

+// A layout row entry's key: the atom's, or the void key for an opaque entry
+// (some private name: it equals no property key, and no reader may take it
+// for a name). The accepted table bounds every atom id (NightAcceptLayout).
+static inline JS::PropertyKey LayoutRowKey(JSContext* cx, uint32_t entry) {
+  return js::night::LayoutEntryIsOpaque(entry)
+             ? JS::PropertyKey::Void()
+             : (*RtNames(cx).ids)[entry].get();
+}
+
 // Intern each atom-table name to a `PropertyKey` once, after the realm is
 // entered. Must run with `cx` in a realm (atomization needs one).
 static bool BuildAtomIds(JSContext* cx) {
@@ -5650,7 +5659,10 @@ void night_runtime_ctor_stamp(uint64_t thisBits, uint32_t layoutId,
   if (key != 0 && key != layoutId + 1) {
     return;
   }
-  if (!js::night::NightSlotsCovered(obj, nFields)) {
+  // Never a row with an opaque entry (NightRowStampAllowed).
+  if (!js::night::NightRowStampAllowed(RtLayouts(CurrentNightContext()).rows,
+                                       layoutId) ||
+      !js::night::NightSlotsCovered(obj, nFields)) {
     return;
   }
   NightCensusTraceStamp("ctor", layoutId, w0, keepBits);
@@ -5691,7 +5703,10 @@ void night_runtime_ctor_restamp(uint64_t thisBits, uint32_t layoutId,
   } else {
     ok = isPrefix(idx) && !(w0 & js::night::kWordAdvIneligible);
   }
-  if (!ok || !js::night::NightSlotsCovered(obj, nFields)) {
+  if (!ok ||
+      !js::night::NightRowStampAllowed(RtLayouts(CurrentNightContext()).rows,
+                                       layoutId) ||
+      !js::night::NightSlotsCovered(obj, nFields)) {
     return;
   }
   NightCensusTraceStamp("restamp", layoutId, w0, keepBits);
@@ -7296,8 +7311,12 @@ static void FillConstructCellFinal(JSContext* cx, uint32_t cellAddr, JSObject* o
     return;
   }
   for (uint32_t i = 0; i < n; i++) {
-    mozilla::Maybe<js::PropertyInfo> prop =
-        nobj.lookupPure((*RtNames(cx).ids)[row[i]].get());
+    // A named prefill never crosses an opaque entry: the cell stays unarmed.
+    JS::PropertyKey key = LayoutRowKey(cx, row[i]);
+    if (key.isVoid()) {
+      return;
+    }
+    mozilla::Maybe<js::PropertyInfo> prop = nobj.lookupPure(key);
     if (prop.isNothing() || !prop->isDataProperty() || prop->slot() != i) {
       return;
     }
@@ -7327,13 +7346,12 @@ uint32_t night_runtime_new_this_init(JSContext* cx, uint32_t top,
   SetNightTop(cx, top);
 #ifdef ENABLE_JS_NIGHTMONKEY
   // The layout under construction: the stamp word's early key.
-  uint32_t half = stampWord >> 16;
-  uint32_t k = (half & 0x8000) ? (half >> 2) & 0xfff : 0;
-  if (k == 0 || k - 1 >= RtLayouts(cx).rows.size() ||
-      RtLayouts(cx).rows[k - 1].size() < n) {
+  const std::vector<uint32_t>* prefill =
+      js::night::NightPrefillRow(RtLayouts(cx).rows, stampWord, n);
+  if (!prefill) {
     return 2;
   }
-  const std::vector<uint32_t>& row = RtLayouts(cx).rows[k - 1];
+  const std::vector<uint32_t>& row = *prefill;
   uint64_t out = 0;
   JS::RootedValue callee(cx, JS::Value::fromRawBits(calleeBits));
   if (!js::night::NightNewThis(cx, calleeBits, protoBits, nSlots, &out,
@@ -7569,11 +7587,12 @@ static const NightSlotTable& NightSlotTableFor(JSContext* cx, uint32_t layout) {
   }
   t.built = true;
   const std::vector<uint32_t>& atoms = RtLayouts(cx).rows[layout];
-  auto key = [cx](uint32_t atom) {
-    return (*RtNames(cx).ids)[atom].get().asRawBits();
-  };
+  // An opaque entry has no name: no (jsid, slot) pair, here or below.
   for (uint32_t i = 0; i < atoms.size(); i++) {
-    t.slots.emplace_back(key(atoms[i]), i);
+    JS::PropertyKey key = LayoutRowKey(cx, atoms[i]);
+    if (!key.isVoid()) {
+      t.slots.emplace_back(key.asRawBits(), i);
+    }
   }
   // Extensions: (jsid, slot), with UINT32_MAX where two rows disagree.
   std::vector<std::pair<uint64_t, uint32_t>> ext;
@@ -7584,7 +7603,11 @@ static const NightSlotTable& NightSlotTableFor(JSContext* cx, uint32_t layout) {
       continue;
     }
     for (uint32_t i = uint32_t(atoms.size()); i < uint32_t(cand.size()); i++) {
-      uint64_t k = key(cand[i]);
+      JS::PropertyKey key = LayoutRowKey(cx, cand[i]);
+      if (key.isVoid()) {
+        continue;
+      }
+      uint64_t k = key.asRawBits();
       auto it = std::find_if(ext.begin(), ext.end(),
                              [k](const auto& e) { return e.first == k; });
       if (it == ext.end()) {
@@ -7765,7 +7788,7 @@ void js::night::NightAddPropCheck(JSObject* obj, JS::PropertyKey id,
   }
   uint32_t pos = UINT32_MAX;
   for (uint32_t i = 0; i < atoms.size(); i++) {
-    if ((*RtNames(cx).ids)[atoms[i]].get() == id) {
+    if (LayoutRowKey(cx, atoms[i]) == id) {
       pos = i;
       break;
     }
@@ -7783,7 +7806,7 @@ void js::night::NightAddPropCheck(JSObject* obj, JS::PropertyKey id,
       }
       for (uint32_t i = uint32_t(atoms.size()); i < uint32_t(cand.size());
            i++) {
-        if ((*RtNames(cx).ids)[cand[i]].get() == id) {
+        if (LayoutRowKey(cx, cand[i]) == id) {
           ext = i == slot;
           break;
         }
```

Against spec 6.2a (`:515-528`) and the decision:

- *Named prefill may not cross one.* `night_runtime_new_this_init` takes its row from
  `NightPrefillRow` and returns 2 ("not prefilled", its existing refusal value) on null,
  before it allocates. The key extraction and the two bounds tests are its former inline
  lines, moved. `FillConstructCellFinal` leaves the cell unarmed on an opaque entry, now as
  one test of the key it already computes in its loop (Codex Low 3: no second scan of the
  prefix).
- *Named slot tables skip them.* `NightSlotTableFor` adds no (jsid, slot) pair for an opaque
  entry of the own row or of an extension. The slot index is the row position, so skipping an
  entry does not shift the others.
- `LayoutRowKey` is the one accessor. It returns `JS::PropertyKey::Void()` for an opaque
  entry; the two name searches of `NightAddPropCheck` compare it with a real `id`, which is
  never void, so a private-name add does not find a position here (1b's D6 puts its own rule
  before the name search, spec `:530-532`). `NightStoreConforms` and `DefineKeepsTypes` are
  not touched (`:527-528`): they compare `row[i]` with an atom id and `atom < ids->size()`.
- *Stamps.* Each helper asks `NightRowStampAllowed(RtLayouts(CurrentNightContext()).rows,
  layoutId)` in the condition that already guards its publish, before `NightCensusTraceStamp`
  and `setExternalWord`. An id with no installed row is allowed, as today (a module without a
  table still stamps): the predicate refuses only what it can see is opaque.

Run: the script reports `96 passed, 8 failed` (measured, entry RED2:
`opaque_entry_predicates`, `prefill_row_refuses_opaque` and `stamp_refused_for_opaque_rows`
turn green, the eight parser cases stay red), and the full build compiles `NightRuntime.cpp`.

**Commit 3 (the parser and the ABI):** `feat: the layout table parser accepts opaque entries; ABI 14`.

```diff
--- a/runtime/NightLayoutTable.h
+++ b/runtime/NightLayoutTable.h
@@ -251,15 +292,19 @@ class NightLayoutBlock {
 };

 // The wire (compiler/src/wasm/mod.rs, serialize_layout_table): `u32 flags,
-// u32 rowCount`, then per row `u32 nfields`, `nfields` x `u32 atomId`,
-// `u32 bound`, `nfields` x `u32 claim`. The checks, in this order, each with
+// u32 rowCount`, then per row `u32 nfields`, `nfields` x `u32 entry`,
+// `u32 bound`, `nfields` x `u32 claim`. An entry is an atom id or
+// `kLayoutOpaque | k`. The checks, in this order, each with
 // its own reason; every count is checked before arithmetic that uses it:
 //   1. an 8-byte header;
 //   2. rowCount < LayoutKey::LIMIT (0x7FFF), before anything is sized by it;
 //   3. per row, in wire order: the nfields word is present; nfields <= 16
 //      (before the row's extent 4 * (2 * nfields + 1) is formed, which wraps
 //      on wasm32 for large nfields); the rest of the row is present; every
-//      atom id < atomCount;
+//      entry, in order, is an atom id < atomCount, or opaque with: k at
+//      most the number of distinct k before it in the table (dense, in
+//      first-use order: no gap, no count word needed), no equal entry
+//      earlier in its row, and claim word 0;
 //   4. no bytes remain;
 //   5. 8 * rowCount == cells.len (one [bound, own bound] cell per row);
 //   6. cells.base is 8-aligned;
@@ -319,6 +364,7 @@ const char* NightParseLayoutTable(NightRange layout, NightRange cells,
   }

   uint32_t pos = 8;
+  uint32_t opaqueSeen = 0;  // distinct k so far; at most 16 * rowCount
   for (uint32_t i = 0; i < rowCount; i++) {
     uint32_t remaining = layout.len - pos;
     if (remaining < 4) {
@@ -333,8 +379,25 @@ const char* NightParseLayoutTable(NightRange layout, NightRange cells,
       return "partial row";
     }
     for (uint32_t j = 0; j < nfields; j++) {
-      if (word(pos + 4 + 4 * j) >= atomCount) {
-        return "atom id out of range";
+      uint32_t entry = word(pos + 4 + 4 * j);
+      if (!LayoutEntryIsOpaque(entry)) {
+        if (entry >= atomCount) {
+          return "atom id out of range";
+        }
+        continue;
+      }
+      uint32_t k = entry & ~kLayoutOpaque;
+      if (k > opaqueSeen) {
+        return "opaque index out of order";
+      }
+      opaqueSeen += k == opaqueSeen;
+      for (uint32_t e = 0; e < j; e++) {
+        if (word(pos + 4 + 4 * e) == entry) {
+          return "opaque entry twice in a row";
+        }
+      }
+      if (word(pos + 4 * (nfields + 2 + j)) != 0) {
+        return "opaque entry has a claim";
       }
     }
     index.p[i] = pos;
--- a/runtime/NightRegistration.h
+++ b/runtime/NightRegistration.h
@@ -28,9 +28,9 @@
 namespace js {
 namespace night {

-// Bump on any change to the registration block, the layout descriptor, or
-// the NIGHT_ENV_REGIONS wire.
-static constexpr uint32_t NightAotAbiVersion = 13;
+// Bump on any change to the registration block, the layout descriptor, the
+// NIGHT_ENV_REGIONS wire, or what a layout-table entry may be.
+static constexpr uint32_t NightAotAbiVersion = 14;

 // Every field-offset / size / flag-bit constant the external reader
 // dereferences. Order is the wire order of `NightLayoutDescriptor::fields`;
```

Run: `layout-table: 104 passed`, exit 0 (measured). One line of the test's output changes
with the version and is not a failure: `night: inprocess: environment descriptor is ABI v13
with 30 regions, engine expects v14 with 30` (the existing case
`inproc_header_regressions` feeds `NightAotAbiVersion - 1`).

**Controls (all run on the prototype with `scripts/test-layout-table.py`'s binary; log
`/home/user/nm-logs/1a-r1-mutants-cpp.log`):**

| Mutant | Failed cases | First diagnostic |
|---|---|---|
| P1 no order check | `parse_rejects_opaque_gap`, `parse_rejects_opaque_huge` | `expected "opaque index out of order", got accepted` |
| P2 `opaqueSeen` never grows | `parse_accepts_opaque_rows`, `parse_rejects_opaque_twice_in_row`, `wire_private_rows_accepted` | `(Parse(t, 4, &b, 3)) == nullptr` |
| P3 no repeat check | `parse_rejects_opaque_twice_in_row` | `expected "opaque entry twice in a row", got accepted` |
| P4 no claim check | `parse_rejects_opaque_claim` | `expected "opaque entry has a claim", got accepted` |
| P5 the claim check reads the row's first claim word | `parse_accepts_opaque_rows`, `parse_rejects_opaque_claim` | `(Parse(t, 4, &b, 3)) == nullptr` |
| P6 an opaque entry is still compared with the atom count | 8 cases (`parse_accepts_opaque_rows` first) | `(Parse(t, 4, &b, 3)) == nullptr` |
| P7 `LayoutRowPrefixIsNamed` looks at `n - 1` entries | `opaque_entry_predicates`, `prefill_row_refuses_opaque` | `!LayoutRowPrefixIsNamed(row, 2)` |
| P8 `LayoutEntryIsOpaque` is `entry == kLayoutOpaque` | 6 cases (`opaque_entry_predicates` first) | `LayoutEntryIsOpaque(0xFFFF'FFFF)` |
| P9 the repeat check looks only at the previous entry | `parse_rejects_opaque_twice_in_row` | `expected "opaque entry twice in a row", got accepted` |
| **S1 `NightPrefillRow` does not look for an opaque entry** | `prefill_row_refuses_opaque` | `NightPrefillRow(rows, CtorWord(2), 1) == nullptr` |
| **S2 `NightPrefillRow` refuses a row of exactly `n` entries** (`<` to `<=`) | `prefill_row_named_requests` | `NightPrefillRow(rows, CtorWord(1), 2) == &rows[0]` |
| **S3 `NightPrefillRow` reads a key from a word that is not constructing** | `prefill_row_named_requests` | `NightPrefillRow(rows, 1 \| (1u << 18), 1) == nullptr` |
| **S4 `NightRowStampAllowed` allows every row** | `stamp_refused_for_opaque_rows` | `!NightRowStampAllowed(rows, 1)` |
| **S5 `NightRowStampAllowed` looks at the row's first entry only** | `stamp_refused_for_opaque_rows` | `!NightRowStampAllowed(rows, 2)` |
| **S6 `NightRowStampAllowed` refuses an id with no installed row** | `stamp_allowed_named_rows` | `NightRowStampAllowed(rows, 4)` |

S1 to S6 are new in revision 2. P7 now also fails `prefill_row_refuses_opaque`: the prefill decision is built on that predicate.

No mutant of the `NightRuntime.cpp` call sites can be killed in this PR (see the table in
"What 1a tests of the runtime, and what it cannot").

---

### Task 5: the compiler writes `0x8000_0000 | k` for a private id

**Files:** `compiler/src/wasm/mod.rs`, `compiler/src/wasm/translate.rs` (tests).

**Commit 1 (red):** `test: private ids on the layout wire`. The tests and one constant so
they compile:

```rust
/// `serialize_layout_table`'s opaque entry bit (`kLayoutOpaque`,
/// runtime/NightLayoutTable.h).
pub const LAYOUT_OPAQUE: u32 = 0x8000_0000;
```

`compiler/src/wasm/translate.rs`, after Task 1's test (spec `:902-908`, "this is where D4 is
tested", and `:897-898`, "a serialized module with private rows has no atom for them"):

`compiler/src/wasm/translate.rs` (added):

```rust
    /// D4: distinct private bindings have distinct wire values, so the
    /// prefix relation and the bounds over the serialized values are the
    /// compiler's; no private id is an atom. The table is the fixture the
    /// runtime's parser accepts (`wire_private_rows_accepted`).
    #[test]
    fn private_ids_on_the_wire() {
        let mut names = Names::default();
        let [a, b, c] = ["a", "b", "c"].map(|n| names.intern_str(n));
        let p = names.intern_private(7, 2);
        let q = names.intern_private(9, 2);
        let texts = [names.lossy(p), names.lossy(q)];
        // The unrelated row is the longer one: with P and Q collapsed to
        // one value, [P] would be a prefix of it and its bound would grow.
        let rows = vec![vec![p], vec![p, a], vec![q, b, c], vec![a, q]];
        let (words, atoms) = wire_of(&env_of(&rows), names);
        let wire = wire_rows(&words);
        const O: u32 = crate::wasm::LAYOUT_OPAQUE;
        let mut failures = vec![];
        let entries: Vec<&[u32]> = wire.iter().map(|r| r.0.as_slice()).collect();
        if entries != [&[O][..], &[O, 0], &[O | 1, 1, 2], &[0, O | 1]] {
            failures.push(format!("entries {entries:x?}"));
        }
        let bounds: Vec<u32> = wire.iter().map(|r| r.1).collect();
        if bounds != [32, 32, 40, 32] {
            failures.push(format!("bounds {bounds:?}"));
        }
        let prefix = |a: &[u32], b: &[u32]| a.len() <= b.len() && b[..a.len()] == *a;
        if !prefix(entries[0], entries[1]) || prefix(entries[0], entries[2]) {
            failures.push("[P] is not a prefix of exactly [P, a] on the wire".to_string());
        }
        let emitted: Vec<String> = atoms.emitted_names().map(|n| n.to_string()).collect();
        if emitted != ["a", "b", "c"] || texts.iter().any(|t| emitted.contains(t)) {
            failures.push(format!("atoms {emitted:?}"));
        }
        let fixture = wire_fixture(include_str!(
            "../../../tests/fixtures/layout-wire/private-rows.inc"
        ));
        if words != fixture {
            failures.push(format!(
                "the table is not the fixture:\n{}",
                wire_text(&words)
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// No claim rides an opaque entry onto the wire.
    #[test]
    #[should_panic(expected = "an opaque entry carries no claim")]
    fn private_id_with_a_claim_is_refused_on_the_wire() {
        let mut names = Names::default();
        let p = names.intern_private(7, 2);
        let mut env = env_of(&[vec![p]]);
        env.layout_field_types_tx.insert(
            env.layout_ctors[0].stamp(),
            [(p, Claim::of_prims(crate::opsem::PRIM_INT32))]
                .into_iter()
                .collect(),
        );
        crate::wasm::serialize_layout_table(&env, &mut AtomTable::new(names));
    }
```

Run and the red output (measured: this state is mutant W2 below): the serializer hands the
private id to `AtomTable::intern`, and Task 2's assertion fires.

```sh
cargo test --locked -p night-compiler --lib -- private_ids_on_the_wire private_id_with_a_claim; echo "exit $?"
```

```
---- wasm::translate::tests::private_id_with_a_claim_is_refused_on_the_wire stdout ----
a private name is never an atom
---- wasm::translate::tests::private_ids_on_the_wire stdout ----
a private name is never an atom
test result: FAILED. 0 passed; 2 failed          (exit 101)
```

(The two failure blocks are measured; the totals line is what this filter gives.)
`private_id_with_a_claim_is_refused_on_the_wire` is red here for the wrong assertion (the
atom one, where it expects the claim one); it is not evidence for the claim assertion. Mutant
W3 is (Codex Low 1, Astra delta 13).

**Commit 2 (green):** `feat: serialize a private id as an opaque layout entry`.

```diff
--- a/compiler/src/wasm/mod.rs
+++ b/compiler/src/wasm/mod.rs
@@ -161,10 +161,14 @@ pub fn serialize_regex_table(entries: &[(JsString, u32, u32, u32, u32, u32)]) ->
 }

 /// Likely this-layout table: `u32 flags`, `u32 count`, then per layout (in
-/// layout_id order) `u32 nfields` + nfields x `u32 atomId` (field index
+/// layout_id order) `u32 nfields` + nfields x `u32` entry (field index
 /// order == predicted slot) + `u32` add-check bound + nfields x `u32`
-/// field claim (`Claim` bits). Interned before the
-/// atom table serializes (the ids must be in it).
+/// field claim (`Claim` bits). An entry is an atom id, below
+/// `LAYOUT_OPAQUE`, or, for a private id, `LAYOUT_OPAQUE | k`: `k` numbers
+/// the private ids densely in the order the table first uses them, so
+/// distinct bindings have distinct entries and row equality on the wire is
+/// row equality here (D4). An opaque entry's claim is 0. Interned before
+/// the atom table serializes (the ids must be in it).
 ///
 /// The compiled code does not read this table -- it bakes each site's slot
 /// as an immediate, exactly as the review expects. The table exists for the
@@ -191,11 +195,20 @@ pub fn serialize_layout_table(env: &EnvLayout, atoms: &mut translate::AtomTable)
     let flags: u32 = env.layout_mode;
     out.extend_from_slice(&flags.to_le_bytes());
     out.extend_from_slice(&(env.layout_ctors.len() as u32).to_le_bytes());
+    let mut opaque: HashMap<NameId, u32> = HashMap::default();
     for &ctor in &env.layout_ctors {
         let fields = &env.likely_class_layouts[&ctor];
         out.extend_from_slice(&(fields.len() as u32).to_le_bytes());
         for &name in fields {
-            out.extend_from_slice(&atoms.intern(name).to_le_bytes());
+            let entry = if atoms.names.is_private(name) {
+                let next = u32::try_from(opaque.len()).unwrap();
+                LAYOUT_OPAQUE | *opaque.entry(name).or_insert(next)
+            } else {
+                let id = atoms.intern(name);
+                assert!(id < LAYOUT_OPAQUE, "atom id in the opaque range");
+                id
+            };
+            out.extend_from_slice(&entry.to_le_bytes());
         }
         // The add-check bound (see StampCtorIn::ext_bound): the runtime
         // fills the static bound table (the retired guard cells' region)
@@ -210,12 +223,20 @@ pub fn serialize_layout_table(env: &EnvLayout, atoms: &mut translate::AtomTable)
             let c = claims
                 .and_then(|m| m.get(name))
                 .map_or(0, |c| u32::from(c.bits()));
+            assert!(
+                c == 0 || !atoms.names.is_private(*name),
+                "an opaque entry carries no claim"
+            );
             out.extend_from_slice(&c.to_le_bytes());
         }
     }
     out
 }

+/// `serialize_layout_table`'s opaque entry bit (`kLayoutOpaque`,
+/// runtime/NightLayoutTable.h).
+pub const LAYOUT_OPAQUE: u32 = 0x8000_0000;
+
 /// `serialize_layout_table`'s flags bit: TYPES has the any-type meaning.
 pub const LAYOUT_ANY_TYPES: u32 = 0x100;

```

`k` is per `NameId` in first-use order within the blob (spec `:360-361`). The bound is
computed over `NameId` rows by `EnvLayout::ext_len` (Task 1), the runtime recomputes it over
wire values, and the two agree because distinct ids have distinct values (D4):
`private_ids_on_the_wire` compares the serializer's output with `private-rows.inc`, which
Task 4's `wire_private_rows_accepted` feeds to the parser. The claim assertion does not own
the suppression (Task 6's `emit_class_rows` does); it stops a table the parser would reject
from being written (delta 8). `assert!(id < LAYOUT_OPAQUE)` is the spec's "an atom id ... must
be `< 0x8000_0000`" (`:359`).

Run: the same command, `2 passed`; lib total `150 passed`.

**Controls (all run):**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| W1 one shared value for all private ids (`k & 0`): the spec's mutation (`:906-908`) | `private_ids_on_the_wire` | `entries [[80000000], [80000000, 0], [80000000, 1, 2], [0, 80000000]]` then `[P] is not a prefix of exactly [P, a] on the wire`; the same table fed to the parser is `wire_private_rows_collapsed_rejected`: `wrong bound` |
| W2 no private branch | both | `a private name is never an atom` |
| W3 no claim assertion | `private_id_with_a_claim_is_refused_on_the_wire` | `test did not panic as expected` |

---

### Task 6: no claim on an opaque entry; the snapshot tool never stamps a private row

**Files:** `compiler/src/likelier/emit.rs`, `nightmonkey/src/main.rs`.

**Commit 1 (red; it also moves the tool's row matching into `StampRows`):**
`test: an opaque entry claims nothing and is never stamped by the snapshot tool`. Its
production content is the green diff below **without** the two `is_private` tests:

| Where | In the red commit |
|---|---|
| `emit_class_rows` | unchanged from the base (the early return and the braces come with the green commit) |
| `StampRows::new` | every row's names, private or not: `Some(fields.iter().map(...).collect())` |

So in the red commit the tool matches rows through `StampRows` exactly as it matches them
inline today. **The move is characterized by a test of its own**,
`named_rows_are_matched_as_before` (seven named-row expectations: unique by name, the
constructor's own row, a row extending the constructor's, a shared list with and without a
constructor, a list that is no row, a constructor whose row the object does not extend), which
must be **green in the red commit**, and by the snapshot round trip in Verification. Likewise
`named_entry_keeps_its_claims` is green in the red commit: it is the control that the
hand-built row, ranges and class view reach `emit_class_rows`. Revision 1 had one assertion
for named and private expectations together, so the red run could not show the named half
held (Codex Low 1).

`compiler/src/likelier/emit.rs`, a new test module (spec `:901`: "every claim of an opaque
entry is none"), and `nightmonkey/src/main.rs`, a new test module (spec `:1007-1008`,
`:1068-1070`: "a heap object with a public property spelled like a private id's dump text gets
no stamp from either matching route"; "in PR 1a with synthetic rows"):

`compiler/src/likelier/emit.rs` (added):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::likelier::engine::{CellKey, ConId};
    use crate::likelier::types::CTX0;
    use crate::source::Source;

    /// The claims `emit_class_rows` gives the two entries of the row
    /// `[P, a]` (P a private id), each with an int32 mask, a range and an
    /// int32 class view: (prims, range, types, typed_prims).
    type Claims = (Prims, Option<ValueRange>, Claim, Prims);
    fn emitted_claims() -> (Option<ValueRange>, [Claims; 2]) {
        let source = Source {
            objects: Vec::new(),
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let gn = HashMap::default();
        let opts = crate::options::Options::default();
        let mut names = crate::ids::Names::default();
        let p = names.intern_private(7, 2);
        let a = names.intern_str("a");
        let mut sv = Solver::new(&source, &gn, &opts, names);
        let range = Some(ValueRange::new(0, 9));
        let class = ClassId(1);
        let mut plan = LayoutPlan::default();
        plan.key_class.insert(0, class);
        plan.rows.insert(
            0,
            LayoutRowFacts {
                names: vec![p, a],
                masks: vec![PRIM_INT32, PRIM_INT32],
                ranges: vec![range, range],
            },
        );
        for name in [p, a] {
            let cell = sv.engine.cell(CellKey::ClassView { class, name });
            sv.engine
                .raise(cell, &TypeSet::prim(PRIM_INT32), (ConId(0), CTX0));
        }
        let mut facts = LikelyFacts::default();
        sv.emit_class_rows(&mut facts, &plan, &HashSet::default());
        let got = &facts.classes[&LayoutKey::new(0)].fields;
        assert_eq!(got.iter().map(|f| f.name).collect::<Vec<_>>(), [p, a]);
        let claims = |f: &ClassFieldFacts| (f.prims, f.range, f.types, f.typed_prims);
        (range, [claims(&got[0]), claims(&got[1])])
    }

    /// A named entry keeps each of its four claims (the control: the
    /// hand-built row and class view reach `emit_class_rows`).
    #[test]
    fn named_entry_keeps_its_claims() {
        let (range, [_, named]) = emitted_claims();
        let int32 = Claim::of_prims(PRIM_INT32);
        assert_eq!(named, (PRIM_INT32, range, int32, PRIM_INT32));
    }

    /// An opaque entry is emitted with no claim at any level, whatever the
    /// row and the class view hold for it.
    #[test]
    fn opaque_entry_claims_nothing() {
        let (_, [opaque, _]) = emitted_claims();
        assert_eq!(opaque, (Prims::EMPTY, None, Claim::NONE, Prims::EMPTY));
    }
}
```

`nightmonkey/src/main.rs` (added):

```rust
#[cfg(test)]
mod tests {
    use super::StampRows;
    use night_compiler::ids::Names;

    fn chars(names: &[&str]) -> Vec<Vec<u16>> {
        names.iter().map(|n| n.encode_utf16().collect()).collect()
    }

    /// The rows of both tests, P a private id whose dump text is "#7.2":
    /// 0: [P, a]   1: [a]   2: [a, b]   3: [b]   4: [b]   5: [a, P]
    fn rows() -> StampRows {
        let mut names = Names::default();
        let [a, b] = ["a", "b"].map(|n| names.intern_str(n));
        let p = names.intern_private(7, 2);
        assert_eq!(names.lossy(p), "#7.2");
        let table = [
            vec![p, a],
            vec![a],
            vec![a, b],
            vec![b],
            vec![b],
            vec![a, p],
        ];
        StampRows::new(&names, table.iter())
    }

    /// Named rows are matched as the tool matched them inline: unique by
    /// name, the constructor's own row, a row extending the constructor's,
    /// a shared list with and without a constructor, a list that is no
    /// row, and a constructor whose row the object does not extend.
    #[test]
    fn named_rows_are_matched_as_before() {
        let rows = rows();
        let got = [
            rows.pick(None, &chars(&["a", "b"])),
            rows.pick(Some(1), &chars(&["a"])),
            rows.pick(Some(1), &chars(&["a", "b"])),
            rows.pick(Some(4), &chars(&["b"])),
            rows.pick(None, &chars(&["b"])),
            rows.pick(None, &chars(&["c"])),
            rows.pick(Some(3), &chars(&["a", "b"])),
        ];
        let want = [Some(2), Some(1), Some(2), Some(4), None, None, None];
        assert_eq!(got, want);
    }

    /// A row with a private id is in neither stamping route, for an object
    /// whose public property names spell its dump text: not by name, not
    /// as its constructor's own row, and not as an extension of a named
    /// constructor's row. And a constructor whose row has a private id
    /// stamps nothing, as a constructor whose row the object does not
    /// extend.
    #[test]
    fn private_rows_are_never_stamped() {
        let rows = rows();
        let got = [
            // By name alone: [P, a] and [a, P].
            rows.pick(None, &chars(&["#7.2", "a"])),
            rows.pick(None, &chars(&["a", "#7.2"])),
            // As the constructor's own row.
            rows.pick(Some(0), &chars(&["#7.2", "a"])),
            // As an extension of the named constructor row [a].
            rows.pick(Some(1), &chars(&["a", "#7.2"])),
            // A private constructor row, an object with a named row's list.
            rows.pick(Some(0), &chars(&["a"])),
            rows.pick(Some(5), &chars(&["a", "b"])),
        ];
        assert_eq!(got, [None; 6]);
    }
}
```

What revision 2 adds to these tests:

- **All four claims are seeded nonzero** (Codex Medium 4, Astra 5): `prims` and `typed_prims`
  from the row's int32 mask, `range` 0..9, and **`types` from the class view**, which the test
  raises to int32 for both names (`CellKey::ClassView`). In revision 1 `types` was
  `Claim::NONE` on both entries and a mutant that kept the private entry's class-view type
  survived; it is mutant C2 now.
- **Both routes of the tool are isolated** (Codex Medium 5): row 5 is `[a, P]` and row 1 is
  `[a]`, so `pick(Some(1), ["a", "#7.2"])` is a named constructor row that is a text prefix of
  a private target. A regression that admits a private row as an *extension* of a named
  prototype's row fails there and nowhere else (mutant T2); one that admits it as a
  constructor's *own* row fails at `pick(Some(0), ...)` only (mutant T3).

Run and the red output. `--no-fail-fast` matters: without it cargo stops after the first
failing test binary and the tool's tests do not run.

```sh
cargo test --locked --no-fail-fast -p night-compiler -p nightmonkey -- named_entry_keeps opaque_entry_claims named_rows_are private_rows_are; echo "exit $?"
```

```
---- likelier::emit::tests::opaque_entry_claims_nothing stdout ----
assertion `left == right` failed
  left: ({int32}, Some(ValueRange { lo: 0, hi: 9 }), {int32}, {int32})
 right: ({}, None, none, {})
test result: FAILED. 1 passed; 1 failed          (night-compiler lib)
---- tests::private_rows_are_never_stamped stdout ----
assertion `left == right` failed
  left: [Some(0), Some(5), Some(0), Some(5), None, None]
 right: [None, None, None, None, None, None]
test result: FAILED. 1 passed; 1 failed          (nightmonkey main; exit 101)
```

(Measured: these two states are mutants C1 and T1 below. The `1 passed` of each binary is its
named control.)

**Commit 2 (green):** `feat: no claim on an opaque entry; the snapshot tool skips private rows`.

```diff
--- a/compiler/src/likelier/emit.rs
+++ b/compiler/src/likelier/emit.rs
@@ -2912,20 +2912,34 @@ impl Solver<'_> {
                 .names
                 .iter()
                 .enumerate()
-                .map(|(i, n)| ClassFieldFacts {
-                    types: plan
-                        .key_class
-                        .get(&k)
-                        .and_then(|&c| self.class_view_types(c, *n))
-                        .unwrap_or(Claim::NONE),
-                    name: *n,
-                    prims: prims.get(i).copied().unwrap_or(Prims::EMPTY),
-                    range: ranges.get(i).copied().flatten(),
-                    // An absent typed row means "same as the write tier",
-                    // so the effective fullword claim is the write claim.
-                    typed_prims: typed
-                        .and_then(|t| t.get(i).copied())
-                        .unwrap_or_else(|| prims.get(i).copied().unwrap_or(Prims::EMPTY)),
+                .map(|(i, n)| {
+                    // An opaque entry is occupancy only: no type, numeric
+                    // or range claim at any level, whatever the row and
+                    // the class view hold for its id.
+                    if self.names.is_private(*n) {
+                        return ClassFieldFacts {
+                            name: *n,
+                            prims: Prims::EMPTY,
+                            range: None,
+                            types: Claim::NONE,
+                            typed_prims: Prims::EMPTY,
+                        };
+                    }
+                    ClassFieldFacts {
+                        types: plan
+                            .key_class
+                            .get(&k)
+                            .and_then(|&c| self.class_view_types(c, *n))
+                            .unwrap_or(Claim::NONE),
+                        name: *n,
+                        prims: prims.get(i).copied().unwrap_or(Prims::EMPTY),
+                        range: ranges.get(i).copied().flatten(),
+                        // An absent typed row means "same as the write tier",
+                        // so the effective fullword claim is the write claim.
+                        typed_prims: typed
+                            .and_then(|t| t.get(i).copied())
+                            .unwrap_or_else(|| prims.get(i).copied().unwrap_or(Prims::EMPTY)),
+                    }
                 })
                 .collect();
             facts
--- a/nightmonkey/src/main.rs
+++ b/nightmonkey/src/main.rs
@@ -400,9 +400,12 @@ fn main() -> Result<()> {
     let mut snapshot_stamps_short = 0usize;
     let snapshot_stamps: Vec<(u32, u32)> = {
         use night_compiler::source::{ObjectKind, SourceObject};
-        let names = &env.facts.names;
-        let mut row_of: std::collections::HashMap<Vec<Vec<u16>>, u32> =
-            std::collections::HashMap::new();
+        let rows = StampRows::new(
+            &env.facts.names,
+            env.layout_ctors
+                .iter()
+                .map(|k| &env.likely_class_layouts[k]),
+        );
         // Per layout, the longest row extending it (the clump's extension
         // bound, as `serialize_layout_table` computes it).
         let ext_len: Vec<usize> = env
@@ -410,22 +413,6 @@ fn main() -> Result<()> {
             .iter()
             .map(|&key| env.ext_len(key))
             .collect();
-        for (lid, key) in env.layout_ctors.iter().enumerate() {
-            let fields = &env.likely_class_layouts[key];
-            if fields.is_empty() || fields.len() > 16 {
-                continue;
-            }
-            let chars: Vec<Vec<u16>> = fields
-                .iter()
-                .map(|&n| names.get(n).chars().to_vec())
-                .collect();
-            // A field list two rows share names no row by itself: the
-            // object's constructor decides (below), or nothing does.
-            row_of
-                .entry(chars)
-                .and_modify(|r| *r = u32::MAX)
-                .or_insert(u32::try_from(lid).unwrap());
-        }
         // A prototype object -> the layout row of the constructor whose
         // `prototype` it is (`ctor_stamps`): a layout key names a class,
         // and objects of two classes can carry the same field list.
@@ -490,31 +477,8 @@ fn main() -> Result<()> {
                 continue;
             }
             let by_proto = od.proto.and_then(|p| row_of_proto.get(&p.id())).copied();
-            let row_chars = |lid: u32| -> Vec<Vec<u16>> {
-                env.likely_class_layouts[&env.layout_ctors[lid as usize]]
-                    .iter()
-                    .map(|&n| names.get(n).chars().to_vec())
-                    .collect()
-            };
-            let lid = match by_proto {
-                Some(lid) => {
-                    // The constructor's row, if the object has exactly it;
-                    // else the one row of its clump (a row extending the
-                    // constructor's: a two-phase or filled object) it has.
-                    if row_chars(lid) != chars {
-                        let base = row_chars(lid);
-                        match row_of.get(&chars) {
-                            Some(&ext) if ext != u32::MAX && chars.starts_with(&base) => ext,
-                            _ => continue,
-                        }
-                    } else {
-                        lid
-                    }
-                }
-                None => match row_of.get(&chars) {
-                    Some(&lid) if lid != u32::MAX => lid,
-                    _ => continue,
-                },
+            let Some(lid) = rows.pick(by_proto, &chars) else {
+                continue;
             };
             let Some(&addr) = walk_out.object_addr.get(&(i as u32)) else {
                 continue;
@@ -789,6 +753,67 @@ fn main() -> Result<()> {
     Ok(())
 }

+/// The layout rows the snapshot stamper matches an image object's
+/// string-keyed property names against, as text.
+struct StampRows {
+    /// Per layout id, the row's names; `None` for a row with a private id,
+    /// which is in neither route (D9 applied to the tool): its dump text
+    /// is not a property name, so an object with a public property spelled
+    /// like it must not get the row.
+    chars: Vec<Option<Vec<Vec<u16>>>>,
+    /// Name list -> the one row of 1 to 16 names with it (`u32::MAX`: two
+    /// rows share it, so it names no row by itself: the object's
+    /// constructor decides, or nothing does).
+    row_of: std::collections::HashMap<Vec<Vec<u16>>, u32>,
+}
+
+impl StampRows {
+    fn new<'a>(
+        names: &night_compiler::ids::Names,
+        rows: impl Iterator<Item = &'a Vec<night_compiler::ids::NameId>>,
+    ) -> StampRows {
+        let chars: Vec<Option<Vec<Vec<u16>>>> = rows
+            .map(|fields| {
+                (!fields.iter().any(|&n| names.is_private(n))).then(|| {
+                    fields
+                        .iter()
+                        .map(|&n| names.get(n).chars().to_vec())
+                        .collect()
+                })
+            })
+            .collect();
+        let mut row_of = std::collections::HashMap::new();
+        for (lid, c) in chars.iter().enumerate() {
+            let Some(c) = c.as_ref().filter(|c| !c.is_empty() && c.len() <= 16) else {
+                continue;
+            };
+            row_of
+                .entry(c.clone())
+                .and_modify(|r| *r = u32::MAX)
+                .or_insert(u32::try_from(lid).unwrap());
+        }
+        StampRows { chars, row_of }
+    }
+
+    /// The row for an object with property names `chars` in slot order,
+    /// whose prototype is the `prototype` of row `by_proto`'s constructor:
+    /// that row, if the object has exactly it; else the one row of its
+    /// clump (a row extending the constructor's: a two-phase or filled
+    /// object) it has. Without a constructor, the one row with its names.
+    fn pick(&self, by_proto: Option<u32>, chars: &[Vec<u16>]) -> Option<u32> {
+        let unique = || self.row_of.get(chars).copied().filter(|&l| l != u32::MAX);
+        let Some(lid) = by_proto else {
+            return unique();
+        };
+        let base = self.chars[lid as usize].as_ref()?;
+        if base == chars {
+            Some(lid)
+        } else {
+            unique().filter(|_| chars.starts_with(base))
+        }
+    }
+}
+
 /// Whether snapshot value `vid` is of claimed type `c` (its tag; an
 /// object of a typed-array claim must be a typed array of that kind).
 fn value_conforms(
```

(In the first `main.rs` hunk the `ext_len` line is Task 1's and is already there.)

Notes:

- The suppression is an early return in the one closure that builds every `ClassFieldFacts`
  (spec `:118-123`: "each of the four is forced to none there for a private id, not only by
  writing a zero claim word"). Revision 1 built the named facts and replaced them in a second
  `.map` through a new `ClassFieldFacts::opaque`; that constructor and the second pass are
  gone (Codex Low 3, Astra 7), and `compiler/src/facts.rs` is no longer touched. Of the 33
  lines this hunk adds, 15 are the existing literal one level deeper.
- `StampRows::pick` is the tool's former `match by_proto { ... }`, unchanged for named rows.
  For a row with a private id: it is not in `row_of` (the by-name route) and has no name list
  as a constructor's row.
- **A prototype whose constructor's row is private gives no stamp at all**, including for an
  object that happens to have a named row's property list (the last two expectations). This
  is not a new policy: it **preserves the tool's existing selection** (delta 9). Today, an
  object whose prototype is a known constructor's is matched against that constructor's row
  and its extensions only; when it does not extend that row it gets no stamp and does not
  fall through to matching by name alone (`main.rs:501-527`; the seventh named expectation,
  `pick(Some(3), ["a", "b"])` is `None`, pins that at the base's behaviour). A private
  constructor row has no name list to extend, so it lands in that same case.
- The tool's remaining `chars.starts_with(base)` compares property-name text of two named
  rows; it is not a comparison of `NameId` rows and stays.

Run: all four tests pass; lib total `152 passed`, `nightmonkey`'s `src/main.rs` line
`2 passed` (base 0).

**Controls (all run):**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| C1 no suppression | `opaque_entry_claims_nothing` | `left: ({int32}, Some(ValueRange { lo: 0, hi: 9 }), {int32}, {int32})` |
| **C2 the suppression keeps the class-view `types`** | `opaque_entry_claims_nothing` | `left: ({}, None, {int32}, {})` |
| **C3 the suppression keeps `typed_prims`** | `opaque_entry_claims_nothing` | `left: ({}, None, none, {int32})` |
| T1 `StampRows::new` keeps private rows (both routes) | `private_rows_are_never_stamped` | `left: [Some(0), Some(5), Some(0), Some(5), None, None]` |
| **T2 private rows excluded as constructor rows but left in the by-name map** | `private_rows_are_never_stamped` | `left: [Some(0), Some(5), None, Some(5), None, None]` |
| **T3 private rows excluded from the by-name map but left as constructor rows** | `private_rows_are_never_stamped` | `left: [None, None, Some(0), None, None, None]` |

In every mutant above the named controls (`named_entry_keeps_its_claims`,
`named_rows_are_matched_as_before`) stayed green.

**A dependency recorded for 1b, not changed here** (Codex Medium 4, Astra 5): the group and
region tables that `emit_class_rows` copies from the plan (`plan.group_tables`,
`emit.rs:2935-2939`, consumed as `ThisLayoutIn`, `wasm/mod.rs:1524-1542`) and the typed-read
union above the row loop are built from `row.masks` per position, before the suppression. They
are a separate claim path, and this task's test says nothing about them. With no private id
in any row they hold nothing for one. **1b, which makes the first such row, must show that no
group or region table carries a mask for an opaque position** (the "at any level" of spec
`:118-123`), with a test that fails when one does (open question for 1b, 3).

---

## Verification (maps to AGENTS.md "Verification")

Machine: 4 cores, 15 GB RAM; one heavy job at a time. Every command prints its own exit
status. Check `df -h /home/user` before each build (see "Disk").

```sh
cd /home/user/nightmonkey/.worktrees/pr-1a
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
R=/home/user/nm-engine/rel161-5
BASE=/home/user/nm-engine/build-prt        # 16e0ccc's tree (T's head), NIGHT_TEST_HOOKS=ON
B=/home/user/nm-engine/build-p1a           # this branch, NIGHT_TEST_HOOKS=ON
W=/home/user/nm-tools/wasmtime-v45.0.0-x86_64-linux/wasmtime
L=/home/user/nm-logs/pr-1a; mkdir -p "$L"
```

**Rust** (all four):

```sh
cargo fmt --all -- --check                                     > "$L/fmt.log" 2>&1;    echo "exit $?"
cargo check --workspace --locked                               > "$L/check.log" 2>&1;  echo "exit $?"
cargo test --workspace --locked --no-fail-fast                 > "$L/test.log" 2>&1;   echo "exit $?"
cargo clippy --workspace --all-targets --locked -- -D warnings > "$L/clippy.log" 2>&1; echo "exit $?"
grep -E '^test result' "$L/test.log"
```

Totals to read, not the exit code alone. Base (`16e0ccc`, measured): `night-compiler` lib
`139 passed`; `domtree_diff` 5; `reducify_limit` 3; `night_guest` 0; `night_snapshot` 3;
`digest-validation` 3; `nightmonkey` main 0; `pipeline-selection` 0 passed, 1 ignored;
`wasm_jit_runner` 3. With this PR (measured on the prototype): lib **`152 passed; 0 failed`**
(2 + 2 + 5 + 2 + 2 new tests by task 1, 2, 3, 5, 6), `nightmonkey` main **`2 passed`**, every
other line as at the base. `cargo fmt --check` and clippy exit 0 on the prototype; clippy was
shown able to fail there (a planted unused function: `error: function ... is never used`,
exit 101). Clippy and fmt are also run at Task 1's first commit (measured: exit 0).

**Build:**

```sh
cmake -S . -B "$B" -DSPIDERMONKEY_DIST="$R/spidermonkey" -DNIGHT_TOOLCHAIN_ROOT="$R/toolchain/clang" \
  -DNIGHT_SYSROOT="$R/toolchain/sysroot-wasm32-wasi" -DNIGHT_TEST_HOOKS=ON > "$L/configure.log" 2>&1; echo "exit $?"
cmake --build "$B" -j4 > "$L/build.log" 2>&1; echo "exit $?"; test -x "$B/bin/inproc-shell.sh"; echo "exit $?"
```

**Layout-table cases, build-level tests, scripts:**

```sh
python3 scripts/test-layout-table.py "$B" > "$L/layout.log" 2>&1; echo "exit $?"; tail -n1 "$L/layout.log"
python3 scripts/test-build-level.py "$B" > "$L/build-level.log" 2>&1; echo "exit $?"; tail -n1 "$L/build-level.log"
python3 -m unittest discover -s scripts/tests -v > "$L/scripts.log" 2>&1; echo "exit $?"; tail -4 "$L/scripts.log"
scripts/check-engine-release.sh; echo "exit $?"
```

Measured on the prototype: `layout-table: 104 passed` (base 90; exit 0); `build-level tests:
ok: ran 18 of 18, 0 skipped, 0 failed` (exit 0); discovery `Ran 234 tests`, `FAILED
(failures=22, skipped=10)` (the base's line here, see "Environment trap"; on a machine with
`rm`, 0 failures); `check-engine-release.sh` exit 0.

A trap the prototype hit and the test code above avoids: the existing case
`parse_input_in_reused_heap` depends on the heap the test binary starts with. A synthetic
installed table built as a **global** `std::vector` changed that heap and made the case fail
(`Addr(probe) == chunkAddr`, 103 passed, 1 failed). The table is therefore built inside each
case (`Installed()`).

**Night tests** (both lanes, then the two tiers hosted CI runs):

```sh
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage scripts/run-night-tests.sh "$B" > "$L/night-aot.log" 2>&1; echo "exit $?"
NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B" > "$L/night-interp.log" 2>&1; echo "exit $?"
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline baseline --strict-coverage" scripts/run-night-tests.sh "$B" > "$L/night-baseline.log" 2>&1; echo "exit $?"
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline mir --mir-stress 3 --strict-coverage" scripts/run-night-tests.sh "$B" > "$L/night-stress.log" 2>&1; echo "exit $?"
tail -n1 "$L"/night-*.log                                  # each: night tests: 148 passed, 0 failed
```

Measured on the prototype: the first two, `night tests: 148 passed, 0 failed`, exit 0 each.
The baseline and stress tiers were **not measured** for this plan.

**The no-change gate** (spec `:1247-1248`: "the facts-diff gate must show no change at all").
Revision 1's loop could report equality after failed runs (Codex High, Astra 3) and compared
only facts (Claude M3). The gate since revision 2, saved outside the repository as
`$L/nochange.sh` (revision 3: the lane's environment is pinned inside it and the files are
keyed by the test's path):

```sh
#!/usr/bin/env bash
# usage: nochange.sh OLD_BUILD NEW_BUILD OUT_DIR EXPECTED_COUNT
# Run from the repository root. For every night test: run it in the AOT lane
# under each build as scripts/run-night-tests.sh does (lane marker, setpref
# directives), with --dump-facts and --dump-mir; require both runs to exit 0
# and to leave a facts dump; then require equal facts (tools/diff-facts.py
# --fail-on-diff, and the dump files byte-equal) and byte-equal output (the
# test's own output and the --dump-mir text). OUT_DIR must not exist: nothing is reused.
set -u
old=$1 new=$2 out=$3 want=$4
if [ -e "$out" ]; then echo "nochange: $out exists; give a fresh directory" >&2; exit 2; fi
mkdir -p "$out" || exit 2
# The AOT lane, whatever the caller's environment says (scripts/inproc-shell.sh.in).
export NIGHT_TEST_LANE=aot NIGHT_INPROCESS_OFF=0 NIGHT_WARMUP=0
n=0 bad=0 funcs=0
while IFS= read -r t; do
  # Files are keyed by the test's path under tests/jit-test, so two tests never share one.
  n=$((n + 1)); b=${t#tests/jit-test/}; b=${b%.js}; why=""
  mkdir -p "$out/$(dirname "$b")" || exit 2
  args=()
  if ! directives=$(bash scripts/night-test-directives.sh "$t"); then why=" cannot read its directives;"; fi
  while IFS= read -r line; do
    case $line in "// |night-test| setpref="*) args+=("--setpref=${line#*setpref=}") ;; esac
  done <<< "${directives:-}"
  for side in old new; do
    if [ "$side" = old ]; then build=$old; else build=$new; fi
    NIGHT_OPTIONS="--dump-facts $out/$b.$side.facts --dump-mir" \
      "$build/bin/inproc-shell.sh" ${args[@]+"${args[@]}"} "$PWD/$t" > "$out/$b.$side.log" 2>&1
    st=$?; echo "$st" > "$out/$b.$side.status"
    [ "$st" = 0 ] || why="$why the $side run exited $st;"
    [ -s "$out/$b.$side.facts" ] || why="$why the $side run left no facts dump;"
  done
  if [ -z "$why" ]; then
    python3 tools/diff-facts.py "$out/$b.old.facts" "$out/$b.new.facts" --fail-on-diff > "$out/$b.factsdiff" 2>&1 ||
      why="$why facts differ: $(grep -m1 FAIL "$out/$b.factsdiff");"
    cmp -s "$out/$b.old.facts" "$out/$b.new.facts" || why="$why the facts dumps are not byte-equal;"
    # The one line that names the dump's own path is left out.
    for side in old new; do
      grep -v '^likelier: facts dump written to ' "$out/$b.$side.log" > "$out/$b.$side.out"
    done
    cmp -s "$out/$b.old.out" "$out/$b.new.out" ||
      why="$why output or MIR differs: $(cmp "$out/$b.old.out" "$out/$b.new.out" 2>&1);"
    funcs=$((funcs + $(grep -c 'func @' "$out/$b.new.out")))
  fi
  if [ -n "$why" ]; then bad=$((bad + 1)); echo "FAIL $b:$why"; fi
done < <(find tests/jit-test -name '*.js' -type f | LC_ALL=C sort)
echo "no-change gate: $n programs (want $want), $((n - bad)) equal, $bad failed, $funcs MIR functions compared"
[ "$bad" = 0 ] && [ "$n" = "$want" ] && [ "$funcs" -gt 0 ]
```

The block below returns the gate's own status: `gate` is its last command, and nothing
follows it (round 2, Codex Low and Astra 3: revision 2's line ended in `tail`; round 3, all
three reviewers: revision 3's line ended in `echo "exit $?"`, which printed the right number
and returned 0). Read the status from the call's result; do not append a command to this
line. The controls below go through this same function:

```sh
gate() { ( bash "$L/nochange.sh" "$1" "$2" "$3" "$4" > "$3.log" 2>&1; st=$?; tail -n3 "$3.log"; exit "$st" ); }
gate "$BASE" "$B" "$L/nochange" 148
```

Measured for revision 4, on these two lines exactly as written (saved to a file and run with
`bash`, `B` set to the changed-MIR stand-in of the controls): the `FAIL night/mir-stamps:
output or MIR differs ...` line, `147 equal, 1 failed, 5071 MIR functions compared`, and the
block's status is **1** (`/home/user/nm-logs/1a-r3-nochange-block.log`).

Measured: revision 2's script on the base and the prototype gave `no-change gate: 148 programs
(want 148), 148 equal, 0 failed, 5071 MIR functions compared`, exit 0 (about three minutes).
Revision 3's script was run base against base, through `gate`, with `NIGHT_INPROCESS_OFF=1
NIGHT_WARMUP=3` in the caller's environment: the same line and exit 0, so the pins hold (an
interpreter-lane run prints no MIR and would end `0 MIR functions compared`, exit 1).
Revision 3's script was **not** run against the prototype build (it was deleted after
revision 2); the executing agent's run is the first. The dumps are deterministic: two runs of
one build are byte-equal once the one line that names the dump's own path is left out.

What the gate does, against each reviewer's point:

| Point | In the gate |
|---|---|
| fresh run directory | it refuses a directory that exists (`exit 2`) |
| per-run logs and statuses | `NAME.old.log`, `NAME.new.log`, `NAME.old.status`, `NAME.new.status` for every program, where `NAME` is the test's path under `tests/jit-test` without `.js` (`night/mir-stamps`), so two tests in different directories never share a file (round 2, Claude nit) |
| both invocations must succeed | a nonzero exit of either run fails the program |
| the runner's lane and pref directives | `NIGHT_TEST_LANE=aot`, `NIGHT_INPROCESS_OFF=0` and `NIGHT_WARMUP=0` set inside the script, whatever the caller exported (`scripts/inproc-shell.sh.in:52-68`), and each file's `setpref` directives (read by `scripts/night-test-directives.sh`, the runner's own reader), so each file is compiled as the night tests compile it; with them all 296 runs exit 0 |
| expected corpus count | the fourth argument; the corpus is the runner's (`find tests/jit-test -name '*.js'`) |
| aggregate failure propagated | the script's exit status is the verdict, and `gate` returns it after printing the summary |
| the facts | `tools/diff-facts.py --fail-on-diff` and byte-equality of the two dump files |
| the emitted MIR | byte-equality of the run's output, which with `--dump-mir` is the MIR text of every compiled function plus whatever the test printed |

**What each comparison covers, and what it does not:**

- *Facts* (`diff-facts.py`): the analysis' fact rows. It does not compare `meta` lines; the
  byte comparison of the dump files does. It sees nothing after the analysis: not the three
  layout writers, not `ctor_prefill`, not the serializer.
- *MIR text* (`--dump-mir`, `compiler/src/options.rs:277`): every compiled function's ops and
  types, including `restamp`'s prefix list (so `layout_env`'s prefix keys), constructor ops
  and prefills (`init_field v, w name -> ...` names the field a layout gave the store). It does
  **not** print the module's `layout` declarations (a dump has no `layout L` line), so what the
  three writers put in a layout is seen only through the ops and types built from it, and in
  Task 3's unit tests; and it does not print the serialized layout table.
- *The serialized table* is covered by neither dump: by the wire fixtures (Tasks 1 and 5), by
  the parser recomputing every bound at every install (a wrong bound is `wrong bound` and the
  module does not load), and by the night tests and jit-tests.
- *The runtime* is covered by neither: by the layout-table cases and by the night tests and
  jit-tests in both lanes.
- Only the programs of the corpus, in the AOT lane's default pipeline, with their own prefs.
  The gate does not check `mir-has`, `mir-lacks` or invalid-MIR directives: the night-test
  run above owns those.

**Negative controls of the gate** (run once at execution, each through `gate`; each must print
the line shown and return the status shown: 1 for a failed comparison, 2 for a directory that
exists). A stand-in build is a directory with a `bin/inproc-shell.sh` that calls the base
build's and misbehaves, for one test (`night/mir-stamps.js`) unless the row says otherwise.
All eight were run with revision 3's script (`/home/user/nm-logs/1a-r2-nochange-controls.log`):

| Control | Old and new build | The gate prints | Status |
|---|---|---|---|
| a failed producer that leaves a complete dump | base; a stand-in that runs the real shell, then exits 3 | `FAIL night/mir-stamps: the new run exited 3;` and `147 equal, 1 failed` | 1 |
| a missing dump | base; a stand-in that prints one `func @` line, exits 0, writes no dump | `FAIL night/mir-stamps: the new run left no facts dump;` | 1 |
| a changed fact | base; a stand-in that appends a digit to one `arg_types` value after the run | `FAIL night/mir-stamps: facts differ: diff-facts: FAIL: arg_types: only-old 0, only-new 0, conflict 1; the facts dumps are not byte-equal;` | 1 |
| a changed MIR line | base; a stand-in that rewrites one `restamp`'s prefix list `[L1, ` to `[L9, ` | `FAIL night/mir-stamps: output or MIR differs: ... differ: char 3938, line 178;` and `147 equal, 1 failed, 5071 MIR functions compared` | 1 |
| a wrong expected count (new in revision 3) | base; base; the fourth argument 147 | `no-change gate: 148 programs (want 147), 148 equal, 0 failed, 5071 MIR functions compared` | 1 |
| no `func @` line at all (new in revision 3) | the same stand-in on both sides: the real shell with every `func @` line removed, for every test | `no-change gate: 148 programs (want 148), 148 equal, 0 failed, 0 MIR functions compared` | 1 |
| an old run directory | base; base; an output directory that exists | `nochange: ... exists; give a fresh directory` | 2 |
| the caller's environment asks for another lane | base; base; `NIGHT_INPROCESS_OFF=1 NIGHT_WARMUP=3` exported | the passing line with 5071 functions (the pins hold) | 0 |

(Task 1's call-site mutants K1 and K2 were run with revision 2's script, which named a
program by its basename; their quoted `FAIL mir-stamps:` lines are that script's.)

The changed-MIR row is the one both reviewers asked to see through the documented invocation:
`gate` returned 1 there, where revision 2's line would have returned `tail`'s 0 and
revision 3's line `echo`'s 0; the two-line block above, as written, returns 1 on it.

A stale dump cannot stand in for a failed run: the directory is fresh, and the first control
shows that a run which wrote its dump and then failed is still a failure.

**ABI 14 in both installs** (spec `:512-513`). The in-process lane is every night test above
(`NightInproc.cpp` refuses a descriptor of another version). The snapshot flow:

```sh
WASMTIME="$W" scripts/snapshot-roundtrip.sh "$B" > "$L/roundtrip.log" 2>&1; echo "exit $?"; tail -n1 "$L/roundtrip.log"
"$B/bin/nightmonkey" --shell "$B/bin/js" "$PWD/tests/fixtures/snapshot-roundtrip/main.js" -o "$B/program-aot.wasm"; echo "exit $?"
"$W" run "$B/program-aot.wasm"; echo "exit $?"
```

Measured on the prototype: `snapshot round-trip passed: .../tests/fixtures/snapshot-roundtrip/main.js`,
exit 0; the tool and the run exit 0 and the run prints `night-tier: true` and the program's
lines. The round trip also runs the tool's stamping loop through `StampRows` on named rows.
`wasmtime` here is 45.0.0.

**jit-tests: the full suite, both lanes** (AGENTS.md "Verification"; revision 1 planned only
`JIT_SUBSET`, Claude M1). 1a changes runtime code that runs on every property add of a
stamped object, on every prefilled construction and on every helper stamp, so the subset is
not enough:

```sh
scripts/run-jit-tests.sh "$R/testsrc" "$B" -- --format=automation > "$L/jit-aot.log" 2>&1; echo "exit $?"
NIGHT_INPROCESS_OFF=1 scripts/run-jit-tests.sh "$R/testsrc" "$B" -- --format=automation > "$L/jit-interp.log" 2>&1; echo "exit $?"
grep -c '^TEST-PASS' "$L/jit-aot.log" "$L/jit-interp.log"; grep -c '^TEST-UNEXPECTED' "$L/jit-aot.log" "$L/jit-interp.log"
```

Measured on the prototype (`/home/user/nm-engine/build-p1a`, built from the prototype's last
commit; logs `/home/user/nm-logs/1a-r1-jitfull-{aot,interp}.log`):

| Lane | `TEST-PASS` lines | `TEST-UNEXPECTED` lines | Runner's summary | Exit |
|---|---|---|---|---|
| AOT (default) | 14297 | 0 | `Passed: 14297`, `Failed: 0`, `night: jit: 13655 passing execution results verified` | 0 |
| interpreter (`NIGHT_INPROCESS_OFF=1`) | 14453 | 0 | `Passed: 14453`, `Failed: 0`, `night: jit: 13809 passing execution results verified` | 0 |

The two lanes execute different totals (14297 and 14453); that is the runner's selection per
lane, not a result of this change, but it was **not compared with a run of the base build**
(the base run was stopped to free the machine, so "the same totals as `16e0ccc`" is not
measured). The executing agent runs both lanes on the base build too and records all four
totals; a lane whose executed total is lower than the base's is a failure even with exit 0.
The AOT lane took about 45 minutes here and the interpreter lane about 5.

Record for each lane: the build path, the executed and passed totals from the log, the count
of unexpected results, and the exit status. Do not start a push while either is running
(org.md "Git safety").

**Where each check runs**

| Check | Local | Hosted |
|---|---|---|
| Rust tests (Tasks 1, 2, 3, 5, 6) | `cargo test --workspace` | `ci.yml` Rust jobs |
| layout-table cases (Tasks 1, 4), exactly 104 | `test-layout-table.py "$B"` | `engine-release.yml` "Layout table unit tests" |
| named rows behave as before | night tests and full jit-tests, both lanes | `ci-suite.sh local`, the tier steps |
| facts and MIR unchanged | `nochange.sh` | **not in CI** (needs the base build); recorded in the PR with its controls |
| ABI 14, snapshot flow | `snapshot-roundtrip.sh` | the snapshot round-trip step |
| the prefill and stamp decisions on an opaque row | layout-table cases | the same hosted step |
| the slot table, the add check and the helpers' call sites on an opaque row | **nowhere in 1a** | 1b |

## Estimates

> **Size, the comparable figure first** (round 2, Claude Low C; Astra asks that the gross
> figures stay in front of the user, so both are here).
> Planned (spec `:1237`): 170-210 production lines.
> **New logic: about 215 code lines**, 1.0x to 1.3x of the spec's estimate, inside org.md's
> "about 2x" signal. It is an estimate, not a count: the 295 added code lines less the 27
> that are a removed line again (counted) and less about 55 that restate removed code in a
> new shape (read, not counted); the table below shows how. org.md counts mechanical moves
> and prose as free, and 94 of the added lines are comments.
> **Gross: 413 production lines added, 295 of them code, 177 removed (net 236)**; revision 1
> was 365 / 257 / 131. Gross is 1.13x of revision 1 by added lines and 1.15x by code lines,
> at the line the brief set (about 1.15x, about 420 added), and 2.0x to 2.4x of the spec's
> estimate by added lines. Read gross against gross, the PR is past "about 2x"; read like for
> like, it is not. The user's decision on this size is open choice 4, and it should be taken
> knowing both numbers.
> Revision 3 changes no production line of the plan: these numbers are revision 2's.
> What grew from revision 1 is the stamp refusal the user decided on 2026-12-10 and the
> prefill decision the reviewers asked to have tested (about 35 lines together); the cuts the
> reviewers asked for were all made.

How it is counted: `git diff -U0 16e0ccc` on the prototype, every added or removed line
assigned to "test" when it is in a test-only file or at or after the file's
`#[cfg(test)] mod tests`, else to "production"; "code" is a production line that is neither
blank nor a comment. Fixture lines (25) are test lines.

| Task | Production added | of which code | Production removed | Test added |
|---|---|---|---|---|
| 1 prefix relation | 32 | 24 | 30 | 190 |
| 2 private ids | 31 | 18 | 0 | 69 |
| 3 `Layout.opaque` | 116 | 86 | 61 | 335 |
| 4 runtime (parser, readers, stamp refusal) | 110 | 77 | 24 | 152 |
| 5 wire, compiler | 25 | 15 | 4 | 73 |
| 6 claims, tool | 99 | 75 | 58 | 137 |
| **Total** | **413** | **295** | **177** | **956** |

(Per-task numbers are by the prototype's commits, with Task 1's C++ case moved from Task 4's
commit by hand; the totals are exact.)

| | Revision 1 | Revision 2 | vs spec 170 | vs spec 210 |
|---|---|---|---|---|
| lines added | 365 | 413 (1.13x) | 2.4x | 2.0x |
| code lines added | 257 | 295 (1.15x) | 1.7x | 1.4x |
| lines removed | 131 | 177 | | |
| net (added minus removed) | 234 | 236 | 1.4x | 1.1x |

**New logic against moved lines** (the second count the reviewers asked for). Of the 413
added lines:

| Part | Lines | How it is known |
|---|---|---|
| comments | 94 | counted |
| blank | 22 | counted |
| a removed line of the same file again, moved or re-indented (equal after trimming) | 27 | counted: 13 in `emit_class_rows` (the existing literal one level deeper), 11 in the tool, 3 elsewhere |
| code that restates removed code in a new shape | about 55 | read, not counted: `StampRows` (the tool's inline matching as a type; about 36 of its 42 code lines, replacing 54 removed), the MIR parser built around one `Layout` (about 9 of 19, replacing 25), `describe_row` (about 10, replacing `make_ctor_layout`'s loop) |
| **new logic** | **about 215** | the rest of the 270 code lines that are not a removed line again |

So the like-for-like figure against the spec's 170-210 is about 215 code lines (revision 1:
about 200). Of that, the stamp refusal is 11 code lines (`NightRowStampAllowed` and its two
call sites) and `NightPrefillRow` 11 (3 of them the caller's former lines).

**What revision 2 cut** (each asked by a reviewer): `ClassFieldFacts::opaque` and the second
`.map` (`facts.rs` is untouched); `is_prefix_key` and the free `ext_len`; the parser's own cap
and its direct write of the bit; `FillConstructCellFinal`'s second scan; the reserved-word
entry for `priv`; production `Default` on `EnvLayout`.
**What it added:** `NightRowStampAllowed` and the two guards (the user's decision);
`NightPrefillRow` (so the prefill refusal is tested in 1a); `EnvLayout::ext_len` as a method;
the `priv` look-ahead for the colon.

**What could still be cut**, if the user wants it smaller: `NightPrefillRow` and its two
cases (about 20 lines; the prefill refusal then has no test until 1b, as in revision 1).
Nothing else here is a knob or a path for a caller that does not exist, except that the whole
PR is by design a representation with no producer (the spec's slicing, `:1245-1251`).

**Tests.** 956 test lines against 413 production lines (2.3 to 1). The surface they pin: two
namespaces of ids, a three-way slot rule through three writers and the text, a wire form with
three rejection rules at a trust boundary, two runtime decisions on an installed table, and
two exclusions. 29 new tests (13 in the compiler's lib, 2 in the tool, 14 C++ cases), each
named in a task with the mutant it kills; 44 mutants run (3 + 4 + 10 + 15 + 3 + 6, and 3 at
call sites), 43 killed, 1 survivor reported (K3, Task 1).

Six tasks, as the spec has it. Commits: 2 + 2 + 2 + 3 + 2 + 2 = 13.

## Spec deltas (found by reading `16e0ccc`, by the prototype and by review round 1; none is silently adopted)

1. **Both stamp helpers refuse a target row that has an opaque entry. Approved by the user on
   2026-12-10.** The spec's split has no stamp rule in 1a and puts D9 in 1b (`:1237`,
   `:1245-1251`); "1a changes no behaviour" (`:1247-1248`) is still true of every program the
   compiler produces. 1a's refusal is stricter than D9 (it also refuses the word constructing
   with the row's own key) and 1b relaxes it to D9 at the same place
   (`NightRowStampAllowed`'s two call sites). Task 4.
   **The predicate's shape is not the spec's** (round 2, Claude Low A). The spec names D9's
   runtime owner `NightRowStampAllowed(cx, layoutId, word)`, "with install recording
   `hasOpaque` per row" (`:591-593`). 1a's function has the same name and another signature:
   `NightRowStampAllowed(rows, layoutId)`, a pure function of the installed table that scans
   the row (at most 16 entries) on each helper stamp and takes no word, because 1a's rule
   does not depend on the word. 1b changes the signature (it adds the word) and decides
   whether a per-row `hasOpaque` recorded at install replaces the scan (open question 2 for
   1b). One name, two definitions in sequence; not two owners.
2. **Step 0 gates 1b's plan, not 1a, and its numbers are provisional. Decided by the user on
   2026-12-10.** The spec says "before any code" (`:1217`).
3. **`EnvLayout::ext_len` beside `row_is_prefix`, and five call sites, not four.** The spec says
   one function replaces four inline comparisons (`:366-372`). The serializer's and the tool's
   bound were the same eleven lines, so they call one method; the prefix-key site keeps its
   own conditions inline (`:371-372`); and of the two comparisons of rows in
   `likelier/emit.rs`, which the spec does not list, `:812` calls the function and `:1048`
   stays `longest.starts_with(a)` (no gate can tell a wrong call there: mutant K3 survived).
   Revision 1's `is_prefix_key` and free `ext_len` are gone.
4. **`is_private` has no storage of its own.** D2 names a side map and `is_private`
   (`:111-113`); the map answers `(scope, slot) -> id`, not `id -> private?`. The plan derives
   it from `by_val` not holding the id (`:113-114`).
5. **`#[cfg_attr(test, derive(Default))]` on `EnvLayout`** (test builds only), so the wire
   tests can serialize hand-built rows; and **`describe_row`** (a free function in `ctors.rs`)
   so that writer 1's conflict is unit tested.
6. **`define_opaque` refuses slot 16 and up (`LAY_CAP`); `priv` there is a parse error, which
   is `define_opaque`'s refusal.** Not in the spec. And **`priv` is an opaque slot only when
   it stands alone**: `priv: T` stays a field named `priv`, so no existing MIR text changes
   meaning.
7. **Two reader decisions are pure functions with unit tests on a synthetic installed table**
   (`NightPrefillRow`, `NightRowStampAllowed`); the slot table, the add check's searches and
   the helpers' call sites cannot run on an opaque row before 1b ("What 1a tests of the
   runtime, and what it cannot").
8. **The serializer asserts "claim 0 for an opaque entry"** instead of writing 0 regardless.
   The owner of the suppression is `emit_class_rows` (`:118-123`); a second place that zeroes
   would hide a bug in the first.
9. **A prototype whose constructor's row is private gives no stamp at all** in the tool. This
   preserves the tool's existing selection (an object whose prototype is a known constructor's
   is matched against that constructor's row and its extensions only, with no fall-through to
   matching by name); `:740` says the row is excluded "from both routes".
10. **A fourth row, `[a, Q]`, in the wire test**, beside the spec's `[P]`, `[P, a]`,
    `[Q, b, c]` (`:902-904`), so an opaque entry after a named one, and the second use of `Q`
    (no new `k`), are on the wire. The compiler-to-parser agreement ("the parser's
    recomputation accepts the table", `:906`) is a checked-in fixture that the Rust test
    compares with the serializer's output and the C++ test parses; there is no single process
    that runs both.
11. **Three reason strings** are this plan's wording (`opaque index out of order`,
    `opaque entry twice in a row`, `opaque entry has a claim`). "Gap in `k`" and "huge `k`"
    (`:1026`) are one rule and one reason.
12. **`LayoutRowKey` returns a `JS::PropertyKey` by value** (void for an opaque entry), not a
    handle as `AtomIdChecked` does; a void key has no rooted storage to point at.
13. **Task 1 has no red commit** (a refactor), and Tasks 3 and 6 put a behaviour-preserving
    move in their red commit with the feature stubbed off. Each says what characterizes the
    move.
14. **The no-change gate compares the `--dump-mir` text as well as the facts.** The spec asks
    for the facts-diff gate (`:1247-1248`); facts alone cannot see Tasks 1, 3 and 5.
15. **`AGENTS.md` links no gates document**, so there is no hosted-CI budget text to follow;
    the plan dispatches nothing.
16. **Size**: 413 added (295 code, 177 removed) against 170-210; see Estimates.
17. **The spec's line numbers have drifted** by a few lines since T merged (`:7385` for
    `night_runtime_new_this_init`, now `:7321`, and similar). The Pieces table has the current
    ones.

## Open choices for the user

1. **The compiled inline stamps** (new). The user's decision names "the compiled inline
   stamp/restamp if they can reach an installed opaque row". Checked: they cannot in 1a. They
   never read the installed table; the row they stamp is the compiler's own, and it has a
   private id only if something produces one. The plan therefore changes nothing in the
   compiler. The alternative is a compiler-side refusal now: `layout_env` builds no
   `StampCtorIn` for a row with a private id (about three lines), which no test of 1a could
   make fail and which 1b would replace with D9. **The plan's choice: nothing in 1a.** Say so
   if you want the refusal in the compiler as well.
2. **The slot table and the add check on an opaque row** (new). Not testable in 1a as they
   stand. Leave them to 1b's fixtures (the plan), or move the slot-table build and the two
   name searches into engine-free templates in `NightLayoutTable.h` so that 1a unit-tests them
   (about 30 lines moved for a test's sake, on top of the size in choice 4)?
3. **`StampCtorIn.ext_bound` is dead** (written, never read; Task 1). Not touched here; all
   three reviewers agree. It is a follow-up to file ("Follow-ups to file" below); the open
   part is only whether its removal is wanted before 1b.
4. **Size** (Estimates): accept, or cut `NightPrefillRow` and its two cases (the prefill
   refusal then waits for 1b, as in revision 1)?

Settled by review, no longer open: `FillConstructCellFinal` keeps its protection (Codex, Astra;
now one test in its existing loop); `ext_len` stays (all three reviewers), `is_prefix_key`
goes (Astra, the brief).

## Open questions for 1b's plan (not for this PR)

1. The fixtures listed under "What 1a tests of the runtime, and what it cannot", with their
   mutants: the stamp matrix (negative delegation cases and positive controls) and the four
   per-loop reader mutants.
2. D9 replaces 1a's blanket refusal at `NightRowStampAllowed`'s two call sites; the predicate's
   cases change with it. **Its signature changes too**: the spec's is
   `NightRowStampAllowed(cx, layoutId, word)` (`:591-593`), 1a's is `(rows, layoutId)`. 1b's
   plan decides whether install records `hasOpaque` per row, as the spec says, or the
   per-call scan stays.
3. **The compiler's twin, `stamp::own_key_only(si)`** (spec `:591-594`, `:603-604`): 1a adds
   nothing in the compiler for the inline first stamp and the inline restamp (open choice 1).
   1b adds `own_key_only` for both, and the unit test that feeds it and the runtime predicate
   the same words.
4. Group and region tables: no mask for an opaque position, with a test that fails when there
   is one (Task 6, last paragraph).
5. Before 1b's plan: the cleaner rerun of Step 0 and the user's decision on slices 2 and 3.
6. `likelier/emit.rs:1048` onto `row_is_prefix`, with a test that can fail (Task 1, K3), if
   the follow-up below has not dealt with it by then.
7. **A layout with an opaque slot cannot publish.** `publish_layout` requires every slot of the
   layout to be initialized (`n == FieldSet::prefix(layout.fields.len())`,
   `compiler/src/mir/ops/signature.rs:1184-1187`), but an opaque slot has no `FieldDef`, so
   `init_field` never sets its bit (`compiler/src/wasm/mir/lower/props.rs:669-673` finds the
   slot by `l.field(name)`). Unreachable in 1a (nothing produces a private id). 1b decides how
   an opaque slot counts toward initialization, with a test that publishes such a layout.

## Follow-ups to file (not work for this PR; the coordinator files them, this plan uses no GitHub)

1. **`likelier/emit.rs:1048` has no coverage.** The comparison `longest.starts_with(a)` can be
   swapped (mutant K3) and no gate notices: not the night tests, not the no-change gate, not
   a unit test. That is true at `16e0ccc`, before this PR, and is why 1a leaves the line as
   it is. The issue: a test that fails when the comparison is wrong; then the line can call
   `row_is_prefix`.
2. **`StampCtorIn.ext_bound` is dead.** Written at `wasm/mod.rs:1290` and `:1326`, declared at
   `translate.rs:1471`, read nowhere (`git grep ext_bound` at `16e0ccc`: the writers, the
   field and two test literals). org.md "No legacy compatibility": remove it, or, if a reader
   was meant and never written, that is the bug.

## Review log

### Plan review round 1 (revision 1, `12cbe59`): Codex, Astra, Claude; all CHANGES REQUIRED

Each finding was checked against `16e0ccc` before it was acted on. "Real" means the check
confirmed it. No finding was found to be bogus; two were adopted in part, with the reason.

**Codex**

| # | Finding | Check | Disposition |
|---|---|---|---|
| High | The no-change gate can report equality after failed executions: reused paths, ignored exit codes, discarded logs, no lane marker or prefs, a final `echo` that masks the status; `diff-facts.py` compares fact rows, not `meta` or code | Real (`scripts/run-night-tests.sh:38-96`; the loop of revision 1) | **Fixed.** New gate with five negative controls, all measured; its scope stated (Verification) |
| Medium 1 | Parser acceptance is not a stamp certificate; get the user's decision | Real: neither helper looks at the target row (`NightRuntime.cpp:5638-5698`) | **Fixed by the user's decision of 2026-12-10**: both helpers refuse an opaque target row (Task 4, delta 1). Residual stated: the call sites are not killable in 1a; the compiled inline stamps are not changed (open choice 1) |
| Medium 2 | The three deferred reader fixtures are not as specified: the pref-on program never asks for the crossing prefill; "slot 1" does not detect an alias for slot 0; the add-search test must establish the atom mapping; "cannot be tested with synthetic input" is wrong | Real (`ctors.rs:478-504`) | **Fixed for the prefill** (`NightPrefillRow`, two cases, mutants S1 to S3) **and for the specification** of the 1b fixtures (alias absent, own row and extension, the atom mapping established). **Not done in 1a, with the reason:** the slot table and the add check (open choice 2) |
| Medium 3 | The typed-site writer and the independent `types` claim are not tested; group tables are a separate claim path | Real | **Fixed**: typed-site cases and mutant L7 (Task 3); class-view `types` seeded, mutants C2 and C3 (Task 6). Group and region tables: **recorded as an explicit 1b dependency** (Task 6) |
| Medium 4 | The snapshot test does not isolate both routes; confirm or re-describe the broader no-stamp policy | Real (`main.rs:501-527`) | **Fixed**: row `[a, P]` under named row `[a]`, mutants T2 and T3; the policy described as preserving the existing selection, pinned by a named expectation (delta 9) |
| Medium 5 | The plan cannot redefine Step 0's gate; equal exit counts do not prove equal cost | Real | **Decided by the user on 2026-12-10**; the section is rewritten as provisional |
| Low 1 | Reds specific to the behaviour: narrow Task 1's claim or test the tool's bound, exempt the dead `ext_bound`; seed `Layout` directly; Task 5's red is not evidence for the claim assertion; separate named and private expectations in Task 6; a parser-only `priv` control; separate snapshot route controls | Real | **Fixed**: call-site mutants with their gates and the two unobservable outputs named (Task 1); writer tests seed `Layout` and `Module` directly, red output re-measured (Task 3); stated in Task 5 (W3 is the control); split tests in Task 6; mutants L8, L9; T2, T3 |
| Low 2 | One owner for the opaque-slot limit; preserve `priv: val` | Real (`FieldSet(pub u32)`, `mir/types.rs:374-394`; `parse.rs:401-409`) | **Fixed**: the parser calls `define_opaque`; `priv` is opaque only without a colon; slots 15 and 16 tested through the parser |
| Low 3 | Trim scaffolding: reuse `define_opaque` in the parser; build the suppressed facts in the existing mapper; no production `Default`; `FillConstructCellFinal` rejects void in its existing loop; report both counts and how they were derived | Real | **Fixed**, all four cuts; Estimates reports added, code, removed, and new against moved lines |
| Deltas 1, 2 | Keep `ext_len`, `is_prefix_key`, `is_private` by id | | `ext_len` kept (as a method); **`is_prefix_key` dropped** on Astra's finding and the brief; `is_private` kept |
| Deltas 13 to 16 | Seek a decision if the comparable count crosses about 2x | | Estimates; open choice 4 |

**Astra**

| # | Finding | Check | Disposition |
|---|---|---|---|
| 1 (High) | "No producer" does not close the runtime stamp path; the restamp helper also admits a prefix; the test shell can select an installed row | Real (`shell/nightshell.cpp:181-201`) | **Fixed by the user's decision** (as Codex Medium 1). Every route is in Task 4's table; the refusal is on the target row, so the prefix routes are refused with the others |
| 2 | A previously valid named field `priv` stops parsing | Real: reproduced, mutant L8 is revision 1's parser (``expected `}`, found `:` ``) | **Fixed** (Task 3) |
| 3 | The facts gate can report equality without two successful fresh runs; verify the corpus count; a control for a failed producer with an old dump present | Real | **Fixed** (as Codex High) |
| 4 | The deferral conflates JS coverage with runtime coverage; the 1b prefill fixture cannot reach the runtime refusal; a predicate test stays green if a caller drops its guard; keep `FillConstructCellFinal`'s protection | Real | **Fixed in part** (as Codex Medium 2). The caller-drops-its-guard residual is **stated, not closed**: for the prefill it is closed by construction (the caller has no other source of its row); for the stamp helpers, the slot table and the add check it is left to 1b's fixtures. `FillConstructCellFinal` keeps its protection |
| 5 | Mutant tables miss the typed-site writer and the merge's red (Task 3), the `types` claim (Task 6), the callers of the prefix relation (Task 1) | Real | **Fixed**: L7 and a merge test that reaches `merge_module` on red; C2; call-site mutants with the gate that kills each (K1, K2), and what no gate can observe named (Task 1) |
| 6 | Step 0 needs a user decision or a compliant rerun | Real | **Decided by the user** |
| 7 (Low) | `is_prefix_key` adds little; describe the migrated consumers precisely while `emit.rs:812`, `:1048` compare prefixes; branch once in Task 6; test-scoped `EnvLayout::default`; report 365/257/131 with moves itemized. Also: the relation "can be `b.starts_with(a)`" | Real | **Fixed**: `is_prefix_key` dropped; `emit.rs:812` calls `row_is_prefix` and `:1048` is described precisely as left (its mutant K3 survived every gate); one pass in Task 6; `cfg_attr(test, ...)`; Estimates itemizes. **Not adopted:** `row_is_prefix` stays a named function with the explicit body (it is the spec's owner, `:366-372`, and mirrors `LayoutRowIsPrefix`); `starts_with` in its body would be the same one line |
| Deltas | 4: the typed-site test is an acceptance criterion; 6: predicate tests are not substitutes for reader coverage; 8: keep the no-fallback test; 10: narrow the ownership language | | Typed-site test added; reader coverage as above; the no-fallback expectations are kept and one is added for named rows; the ownership language is narrowed to the five sites that call the function |

**Claude**

| # | Finding | Check | Disposition |
|---|---|---|---|
| M1 | AGENTS.md requires the full jit-tests in both lanes; the plan ran only `JIT_SUBSET` | Real | **Fixed**: the full suite in both lanes is planned (Verification) |
| M2 | The "four consumers agree" test exercises the serializer only; call-site mutants kill nothing | Real | **Fixed**: K1 (prefix keys) and K2 (`emit.rs:812`) killed, each with its gate; `ext_bound_of` and the tool's vector named as unobservable; a dropped `p != key` is an equivalent mutant (stated in Task 1) |
| M3 | The facts gate cannot see Tasks 1, 3, 5; add a `--dump-mir` diff; pass each test's directives | Real (`options.rs:277`) | **Fixed**: the gate compares the MIR text and applies each file's `setpref` directives. One correction to the finding: the dump has no `layout` lines, so it shows the writers' output only through the ops built from it (stated in Verification) |
| L1 | Delta 5's reason is wrong: `FieldSet` is a `u32` | Real | **Fixed**: the limit is `LAY_CAP`, owned by `define_opaque` |
| L2 | The owners table says "no caller compares slices"; `emit.rs:812`, `:1048` do | Real | **Fixed**: `:812` calls `row_is_prefix` (the finding's "route `:812`"), and the claim is corrected for `:1048`, which is left because its call-site mutant K3 survived every gate |
| L3 | Step 0 is the user's call | | **Decided by the user** |
| L4 | Task 1's first commit has dead code: clippy `-D warnings` fails there | Real: reproduced (`function row_is_prefix is never used`) | **Fixed**: in commit 1 `EnvLayout::ext_len` (public) calls `row_is_prefix`; clippy exit 0 measured at that commit. No re-export was needed |
| Nits | `:577` cites `mod.rs:1143-1147` (actual `:1126-1130`); Task 5's diff base; double opaque tests in `NightSlotTableFor` and `FillConstructCellFinal`; `define_field` lengthens `fields` when it refuses; `derive(Default)` test-only | Real | **Fixed**: the sentence with the citation is gone (`ext_bound_of` keeps its own length source); Task 5's diff is against Task 3's head; each site calls `LayoutRowKey` once and tests `isVoid()`; the doc comments say `fields` may grow; `cfg_attr(test, ...)` |

**Also changed in revision 2, not asked by a reviewer:** the synthetic installed table is
built per case (the heap trap in Verification).

### Plan review round 2 (revision 2, `a395095`): Codex and Astra CHANGES REQUIRED, Claude APPROVED with nits

Each finding was checked against `16e0ccc` and the spec before it was acted on. All are real;
none is rebutted. No reviewer asked for a change to the production code of the plan, and
revision 3 makes none. All three agree with the four open-choice defaults.

**Codex**

| # | Finding | Check | Disposition |
|---|---|---|---|
| Medium 1 | The deferred slot-table fixture has no opaque entry in the extension loop: with `[P, a]` and `[P, a, b]` the loop visits only `b`, so an extension-only mutant survives. Use `[a]` with `[a, P, b]`; prove the alias absent at slot 1 and `b` at slot 2; separate per-loop mutants for the slot table and the add check | Real: `NightSlotTableFor` and `NightAddPropCheck` each have an own-row loop and an extension loop that starts at `atoms.size()` (`NightRuntime.cpp:7571-7595`, `:7766-7793`) | **Fixed**: "What 1b must add", items 3 and 4: two fixtures each, four mutants, one per loop, and an own-row red does not count for an extension loop |
| Medium 2 | The stamp matrix cannot kill its mutant on the own-key route (D9 admits it with or without the predicate); it omits first stamp with the own key and restamp with key 0; name the installed strict prefix and assert the word and slot coverage before the hook | Real: spec `:572-574`; the helpers' earlier gates at `NightRuntime.cpp:5645-5653`, `:5673-5694` | **Fixed**: item 1 is a six-row matrix: negative cases a (first stamp, key 0), c (restamp, key 0), e and f (prefix key and stamped prefix, `[a]` under `[a, P, b]`); positive controls b and d (own key) with their own mutant (the blanket refusal kept); state and slot coverage asserted before every call |
| Low | The documented gate invocation ends in `tail` and returns its status; pin `NIGHT_INPROCESS_OFF=0` and `NIGHT_WARMUP=0`; keep the night-test run as the owner of `mir-has`, `mir-lacks`, invalid MIR | Real (`scripts/inproc-shell.sh.in:52-68`) | **Fixed**: the `gate` function saves the status, prints the summary and returns the status; the pins are inside the script and were run against a hostile environment; the ownership sentence is in "What each comparison covers" |

**Astra**

| # | Finding | Check | Disposition |
|---|---|---|---|
| 1 (Medium) | The own-key stamp fixture cannot kill its assigned mutant; keyless first stamp and restamp catch a missing guard per helper; establish the starting word and slot coverage for the prefix cases | Real | **Fixed** (as Codex Medium 2) |
| 2 (Medium) | The reader fixtures need an opaque entry in the extension suffix; the add-check fixture asks for a stamped named prefix of `[P, a]`, which has none; mutate the two lookups separately | Real | **Fixed** (as Codex Medium 1); the add check's extension fixture is an object stamped `[a]` with `[a, P, b]` installed, the alias landing in fixed slot 1, with a positive control through a third row `[a, c]` |
| 3 (Low) | The displayed command returns `tail`'s status; run the changed-MIR control through that invocation and require exit 1; the control text must expect exit 2 for an existing directory | Real | **Fixed**: every control goes through `gate`; changed MIR returned 1; the text now gives the status per row (1, or 2 for the directory) |
| Size | The user-facing decision should use 413 / 295 / 177; about 215 is an estimate | | Both are in the first lines of Estimates, the estimate marked as one |

**Claude**

| # | Finding | Check | Disposition |
|---|---|---|---|
| Low A | `NightRowStampAllowed(rows, layoutId)` is not the spec's `NightRowStampAllowed(cx, layoutId, word)` with `hasOpaque` recorded at install (`:591-593`), and nothing records the difference | Real | **Fixed**: spec delta 1, and open question 2 for 1b |
| Low B | The plan hard-codes a commit trailer that another session's attribution reminder contradicts | Real | **Fixed**: the plan tells the executing agent to use its own session's attribution lines |
| Low C | The size headline counts comments, blanks and moved lines; lead with the comparable figure | Real (org.md: moves and prose are free) | **Fixed**: Estimates leads with about 215 lines of new logic and still states 413 / 295 / 177, with Astra's caveat that 215 is an estimate |
| Nit | `emit.rs:1048` has no coverage today: file it as an issue, do not leave it only as a 1b note | Real (K3) | "Follow-ups to file", item 1; the coordinator files it |
| Nit | Add `own_key_only` to the open questions for 1b | Real (spec `:591-594`) | **Fixed**: open question 3 for 1b |
| Nit | File the dead `ext_bound` now | Real | "Follow-ups to file", item 2; the coordinator files it |
| Nit | `nochange.sh` names files by basename; a duplicate basename in another directory would reopen the stale-dump hole | Real (all 148 are in `tests/jit-test/night` today) | **Fixed**: files are keyed by the test's path under `tests/jit-test` |
| Nit | Controls for a wrong expected count and for a run with no `func @` line | Real | **Fixed**: both run, both return 1 |

**Measured for revision 3** (the gate only; nothing else was rebuilt, and no build directory
was created): revision 3's `nochange.sh`, base build against base build, `148 equal, 0
failed, 5071 MIR functions compared`, exit 0, with `NIGHT_INPROCESS_OFF=1 NIGHT_WARMUP=3`
exported by the caller; and the eight controls in Verification
(`/home/user/nm-logs/1a-r2-nochange-controls.log`). **Not measured:** revision 3's script
against a build of this PR (the prototype build was deleted after revision 2).

### Plan review round 3 (revision 3, `91cd4e5`): Claude APPROVED with nits; Codex and Astra CHANGES REQUIRED, low only

Checked against `16e0ccc`. All real, all fixed, none rebutted. All three reviewers found the
round-2 mediums (the stamp matrix, the extension-row shapes, the per-loop mutants) resolved.

| Reviewer | Finding | Check | Disposition |
|---|---|---|---|
| Codex Low, Astra Low, Claude Low 1 | The documented gate line, `gate ...; echo "exit $?"`, returns `echo`'s 0; the sentence above it claimed the invocation returns the gate's status | Real: the same defect as round 2, one command later | **Fixed**: `gate ...` is the last command of the block and the sentence is about the block as written. The two lines were saved as written and run on the changed-MIR control: status 1 (`/home/user/nm-logs/1a-r3-nochange-block.log`) |
| Codex Low, Claude Low 2 | The slot-table fixtures do not distinguish the mutant from ordinary allocation: the table is read only by `NightShapeForAdd`, which places a name only when its table slot differs from the span, so an alias appended right after `a` lands at slot 1 either way, and a by-name read tests nothing about the table. Fix the add order, say how placement is observed, and require the alias to differ from every name of the rows | Real (`NightRuntime.cpp:7650-7685`; the override condition at `:7671-7674`) | **Fixed**: "What 1b must add", item 3: `b` before the alias in the extension case, `a` before the alias in the own-row case; three ways to observe the placement (a slot-reporting hook, slot coverage at a later stamp, the word after the add), the third derived from the code and marked as not run; the alias distinct from `a` and `b` |
| Claude nit | The named-target control for the negative stamp cases gives only e and f's shape | Real | **Fixed**: `[c, a]` for a and c, `[a]` under `[a, c, b]` for e and f |

**Measured for revision 4:** only the two-line gate block on the changed-MIR control (above).
No build directory was created.

**Commit attribution.** Every commit of this PR ends with the attribution lines that the
executing session's own instructions specify (its `Co-Authored-By` and `Claude-Session`
lines). This plan gives no fixed string: revision 2 printed one, and it was that session's,
not the executor's (round 2, Claude Low B).

### Plan review round 4 (revision 4, `cb10861`): Codex and Astra CHANGES REQUIRED, low only

Checked against `16e0ccc`. Both confirmed the gate block, both add orders and the named-target
controls. One shared finding, real, fixed by the coordinator in revision 5 (wording only):

| Reviewer | Finding | Check | Disposition |
|---|---|---|---|
| Codex Low, Astra 1 and 2 | Observation (ii), a later stamp's slot coverage, cannot distinguish the extension mutant: the receiver carries `[a]`'s key or stamp, and cases e and f refuse a stamp of the opaque `[a, P, b]` either way. Observation (iii), advance-ineligible, holds only on a stamped, initially eligible `[a]` receiver; on a constructing receiver the mutant clears SLOTS instead | Real (`NightRuntime.cpp:5688-5695` restamp gates, `:7696-7714` coverage, `:7804-7806`, `:7816-7817`; plan cases e and f) | **Fixed**: (i) for both fixtures; (ii) scoped to the own-row fixture; (iii) scoped to a stamped, initially eligible `[a]` receiver, with the SLOTS difference named for the constructing route |

### Plan review round 5 (revision 5, `69d77cf`): Codex and Astra APPROVED with nits

Both found the round-4 finding resolved. Shared nit: the round-4 log row cited `:7692-7693`
(shape return) for the stamp observation; corrected to `:5688-5695` and `:7696-7714`.
Claude approved revision 3 with nits; its nits were fixed in revision 4. Reviewers approve.
