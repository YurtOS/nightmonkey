# Fast private-field define on the constructor path (slices 2 and 3 of #53): Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task by task.
> Read `AGENTS.md` and `/home/user/yurtos-rules/org.md` first (`docs/agents/org.md` in this
> repository is a stale copy, #101). Each part below is one PR, in its own worktree and branch.

Revision 1 (2026-12-15). Not yet reviewed.

**Goal.** Three PRs, in this order:

- **PR T** (census tooling, 2 tasks): a committed test can assert that one given lowered
  site took an inline arm. No behaviour of compiled code changes.
- **PR 2** (inline private define, 7 tasks): the lowering of the hidden `js.rt.initelem`
  tries the site's own cache row inline and calls today's helper on a miss; the helper fills
  the row.
- **PR 3** (presence check from the row, 4 tasks): a `CheckPrivateField ThrowHas` is
  answered `false` from its define's row.

**Spec:** `docs/superpowers/specs/2026-12-15-private-define-fast-path-design.md`, revision 4,
reviewer-approved at `6748e27`. "Spec N" below is its section N. Issue: YurtOS/nightmonkey#53.

**Base:** `yurt` at `3a3e6b6`. Every `file:line` below was opened in the worktree
`/home/user/nightmonkey/.worktrees/slice-2` at `6748e27`, whose only difference from
`3a3e6b6` is the spec file. Where a line is known only from the spec it is cited as "spec N",
not by number. Recheck every anchor if `yurt` has moved when a part starts.

**Tech stack:** Rust (`compiler/`), C++ (`runtime/`, `shell/`), Python and bash
(`tools/`, `scripts/`), night tests (`tests/jit-test/night/`). **Two ABI bumps:**
`NightAotAbiVersion` 14 to 15 in PR 2 and 15 to 16 in PR 3 (`runtime/NightRegistration.h:33`).

## What was read and what was run for this plan

Nothing was built and no cargo command was run. Statements are **read** (in the tree above)
unless marked **run** (2026-12-15, on `/home/user/nm-engine/build-p1b`, a build of
`3a3e6b6`; scripts kept in `/home/user/nm-logs/slice2/plan-step0/`), **from the spec**, or
**predicted**.

Run for this plan (each settles a "not verified" item of spec 11; details in PR 2 Step 0):

| Question | Result |
|---|---|
| Does the shell have `startgc`, `gcslice`, `gcstate`, `gcparam`? | **Yes**, and `finishgc`, `abortgc`; no `gczeal` (`typeof` probe, both lanes) |
| Does `startgc` leave a collection in progress? | `startgc(1)` leaves `gcstate() == "Mark"` in both lanes; `gcslice(1)` 100,000 times does not finish it; `gcslice(1000)` finishes in 87 to 90 slices; `finishgc()` and `abortgc()` return it to `"NotActive"`. **`"Prepare"` was never observed** (`gc1.js`, `gc2.js`) |
| Does a lowered heap limit (`gcparam("maxBytes", ...)`) make a first-time define collect? | **No usable route found.** `maxBytes = gcBytes`: 0 collections in 12 first-time defines, both lanes, two runs each (`gc3.js`); over many defines the script dies with an uncaught `out of memory` (`gc4.js`); with freeable garbage the interpreter lane sees one collection and then 255 out-of-memory errors, the AOT lane dies (`gc5.js`) |
| Do census counts hold under `--mir-stress 3`? | **No.** `tests/fixtures/census/ctor.js` with `--pipeline mir --mir-stress 3 --mir-exit-census --block-census`: one exit taken, `publish_layout` entered 0 times where the default and `--pipeline mir` runs read 500 and 0 exits. Under `--pipeline baseline` the census run prints nothing at all |
| Does `NIGHT_TEST_HOOKS` reach the runtime's build? | **No** (read): it is a compile definition of the `js-inproc` target alone (`CMakeLists.txt:381-383`); the runtime is one static library, `night_runtime` (`:266`), that every shell links (`:354-358`) |

Found while reading, against the spec (all in "Deviations and open points"):

- **D1.** Compiled code does not reach `NightContextState` today, so spec 6.2's mechanism
  for PR 3 rests on a false premise. PR 3 Task 2 waits for a decision.
- **D2.** The census run cannot hold its bounds under `--mir-stress`.
- **D3.** The preferred JavaScript route for "a collection inside the fill" does not exist
  as probed, and the test-only switch needs a second runtime library.
- **D4.** `"Prepare"` is not reachable with `startgc`; two fixtures name it.
- **D5.** `AGENTS.md` links no gates document.

## Global constraints

- **Worktrees and branches** (yurtos-rules `AGENTS.md`): one linked worktree per PR under
  `/home/user/nightmonkey/.worktrees/`. PR T: `census-tooling` from `origin/yurt`. PR 2:
  `private-define-inline` from the head of `census-tooling`. PR 3: `private-check-row` from
  the head of `private-define-inline`. Stack labels: "Stack: 1/3", "2/3, depends on #T",
  "3/3, depends on #2". Before a parent merges, its child is retargeted to `yurt` (org.md
  "Pull requests"). Never push or merge from this plan's steps beyond what
  org.md "Review before you push" and "Merge authority" allow. Where the spec and this plan
  (the commits on `slice-2`) land is the coordinating session's decision; no task here
  moves them.
- **Red test first.** Each task commits its failing tests, records the red output with the
  reason, then commits the change. Where a test needs a new name to compile, the red commit
  adds a named stub. A red night test is committed in the red commit of the task named for
  it, and the red run of that one file is recorded (the runner's `FAIL` line and what
  follows it).
- **A check that cannot fail is not evidence.** Every verification line below says what it
  prints when the claim is false. Read executed and passed totals, not exit codes.
- **Mutants** are scratch edits: one file, rebuild, run, `git checkout -- <file>`,
  `git status --porcelain` empty before every commit. Each mutant is reported with the test
  that failed and its first diagnostic line. A mutant that survives is reported as a
  survivor with the reason, never dropped; the survivors the spec already records are
  listed per task.
- **Every commit passes** `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings`.
- **Cargo:** only with `--workspace`, and with
  `export CARGO_TARGET_DIR=/home/user/nightmonkey/target`.
- **Engine build:** `B=/home/user/nm-engine/build-p1b` (configured with
  `-DNIGHT_TEST_HOOKS=ON`, `SPIDERMONKEY_DIST=/home/user/nm-engine/rel161-5/spidermonkey`).
  To point it at a worktree, replace the source directory in the two `CMakeCache.txt`
  entries that hold it (`nightmonkey_SOURCE_DIR`, `CMAKE_HOME_DIRECTORY`; today both read
  `/home/user/nightmonkey/.worktrees/slice-2`), then `cmake "$B" && cmake --build "$B"`,
  and confirm `"$B/bin/inproc-shell.sh"` exists (`AGENTS.md` "Verification"). Engine test
  sources: `R=/home/user/nm-engine/rel161-5/testsrc`.
- **Disk:** 7.5 GB free on `/home/user` when this plan was written. `df -h /home/user`
  before each build; keep 3 GB free; delete only this work's own outputs.
- **Shell paths:** `inproc-shell.sh` needs an absolute program path (run: a relative path
  ended with "can't open").
- **Hosted CI budget:** `AGENTS.md` links no gates document (D5). This plan dispatches no
  hosted CI by hand. Review rounds run on the committed, unpushed head.
- **Proportion** (org.md): spec 9 sizes the work at about 10 + 170 lines (PR T), 240 to 320
  production lines (PR 2) and 70 to 100 (PR 3), in 2, 7 and 4 tasks. "Estimates" below has
  this plan's figures. A diff past about 2x its figure stops and goes to the user with
  planned against actual.
- **Issue wording.** PR descriptions say "Part of #53" and "Refs #102", "Refs #103". No
  closing keyword stands next to an issue number anywhere.

## Owners (spec 7; nothing added here)

| Invariant | Owner | PR |
|---|---|---|
| The rules of a census check | `tools/census-check.py`; the runner only passes arguments | T |
| The text of a slow-call record | one function beside `slow_census` (`compiler/src/wasm/mir/lower/props.rs:148`) | T |
| Which site index a hidden define has | `private_define_row`, on `next_prop_cache()` (`compiler/src/wasm/translate.rs:910-912`) | 2 |
| When an inline define may replace the helper | one lowering function, called from `compiler/src/wasm/mir/lower/inst_runtime.rs:56-76` | 2 |
| What a private-define row may hold and when it is written | `NightPopulatePrivateDefine`, called only from `night_runtime_init_elem` | 2 |
| The fill predicate | one pure function in an engine-free header | 2 |
| Emptying the site rows, moving the generation | `NightInvalidateSiteRows` (split out of `NightPurgeMovableCaches`, `runtime/NightRuntime.cpp:3825-3836`) | 2 |
| "This site's define is entry `i` of K" | the function split out of `ctor_note_private_add` (`compiler/src/wasm/mir/build/ctors.rs:251-276`) | 2 |
| The class word after a private add | two engine-path owners plus the arm's case 2: the user's recorded exception (spec 7, spec 12 item 8) | 2 |
| Which define a check is paired with | one lowering function; no soundness role | 3 |
| Order of the host hook and the presence test | `night_runtime_check_private_field` (`runtime/NightRuntime.cpp:6622-6662`); the arm answers only under the rule of spec 6.2 | 3 |

---

# Part T: census tooling (PR T, 2 tasks)

**Preconditions.** Worktree `census-tooling` from `origin/yurt`; confirm the base is
`3a3e6b6` or re-read the anchors. Search open and closed issues and PRs for `census-check`,
`slowcall` and `night-test census` before starting (org.md "Search before opening"). No
engine build is needed for the red and green steps of either task; the live checks at the
end need `B` rebuilt from this branch.

**Out of scope for PR T.** Any call of `slow_census` from the hidden define or the check
(PR 2, PR 3); any change to a helper, a row or an ABI constant; the timed programs'
census.

## Task T1: the checker's `--slow` and `--site` rules

**Goal.** `tools/census-check.py` can state the slow calls of a record as a sum (`--slow`)
and of one lowered site (`--site`), and no longer requires `--op`/`--count` when one of
them is given (spec 8.1 items 2, 3, 5).

**Files.** `tools/census-check.py` (the whole file was read: `check` at `:43-106`, the
mandatory options at `:123-124`); `scripts/tests/test_census_check.py` (`GREEN` at
`:24-45`, `check` helper at `:53-60`, rule cases `:71-185`).

**The line formats the rules read** (the second is Task T2's):

- counts: `night: census kind 97 id <id> n <n>` (kind 97 is `MIR_SLOW_CENSUS_KIND`,
  `compiler/src/options.rs:161`; the existing `COUNT` pattern, `tools/census-check.py:38`,
  already matches it). Run: a site with no slow call prints no count line, so an absent
  count is 0;
- static: `night: mir slowcall <id> sid#<s> <block> <record>`, where `<record>` is the
  rest of the line (for example `js.rt.initelem:hidden`, or `get_prop.data x`).

**Red test first.** In `scripts/tests/test_census_check.py`, a new text `SLOW` (the `GREEN`
text plus slow-call static lines and kind-97 counts for two sites of one record in blocks
`b7` and `b8` of `sid#11`, and one site of another record) and these cases, each `SLOW`
with one edit, each asserting status and the exact `census: FAIL` line:

1. `--slow R=1..3` passes on a sum of 2; fails with no site of the record; fails one below
   MIN and one above MAX.
2. `--site R=500:1..1 --site R=500:1..1` passes; a `--site` whose EXEC is off by one fails;
   one executing site too many and one too few fail; a site whose block never ran is not an
   executing site.
3. Fail closed: a kind-97 count whose id has no static line; a slow-call line naming a
   block with no static block line; a block named by two static block lines; two slow-call
   lines of one record in one block ("the same site counted twice"); with a `--slow` or
   `--site` rule, a slow-call line without a block.
4. The recorded limit: two executing sites with equal EXEC and exchanged slow counts pass
   (spec 8.1 item 3).
5. Usage: neither `--op` nor a `--slow`/`--site` rule is status 2; `--op` without
   `--count` stays status 2; malformed `R=MIN..MAX` and `R=EXEC:MIN..MAX` are status 2.
6. The old usage is unchanged: `test_usage` (`:164-173`) is edited only where its two
   "required" messages change, and says so.

Command: `python3 -m unittest scripts/tests/test_census_check.py -v`.
Red: the new cases fail because the checker exits 2 with
`error: unrecognized arguments: --slow ...`; the existing cases pass. That is the right
reason: the rules do not exist. If a new case passes while red, it cannot fail and is
rewritten.

**The change.** In `check` (`:43-106`): keep `(sid, block)` for each static block line
(today only the ops are kept, `:56`); parse slow-call static lines; add kind 97 to the
joined counts. Rule 4 (`--slow`): sum over the sites of the record; fail on no site and on
a sum outside MIN..MAX. Rule 5 (`--site`): the executing sites of the record (block count
above 0) must admit a one-to-one assignment to the record's arguments (equal numbers; a
site fits an argument when its block count is EXEC and its slow count is in MIN..MAX); a
small augmenting-path matching, since two arguments can overlap. Slow-call lines are joined
only when a rule 4 or 5 argument is given, so the tool keeps reading output of a compiler
without the block (the commit between T1 and T2). `--op` and `--count` become optional
together; at least one rule is required. Update the docstring's usage and rules.

**Green check.** The same command: every case passes; read the `Ran N tests` line and
record N (base N is recorded in the red step). `python3 tools/census-check.py --op
publish_layout --count 500 <a census log>` prints the same `census: ok` line as before on an
existing census log (for example `/home/user/nm-logs/1b-step0/r4/census-head-r2/Lpriv.p1b.log`,
with that program's count).

**Mutants (shown red, then reverted).** Rule 4 without the "no site" failure (case 1);
rule 4 with `<=` widened by one at each end (case 1); rule 5 matching by count of sites
only (case 2, off-by-one EXEC); rule 5 without the executing-site filter (case 2); the
fail-closed joins removed one at a time (case 3).

**Commits.** `test: census-check cases for slow-call sums and per-site bounds` (red), then
`feat: census-check --slow and --site rules`.

## Task T2: the slow-call record and the runner's `census=` directive

**Goal.** A slow-call line names its MIR block and, for two ops, its kind; a night test can
carry `// |night-test| census=<arguments>` (spec 8.1 items 1, 4).

**Files.**

- `compiler/src/wasm/mir/lower/props.rs:148-170` (`slow_census`; the line is printed at
  `:160-164`). The block in the block census's form is `self.cur_mblock`
  (`compiler/src/wasm/mir/lower.rs:421`), printed as `{b}` at
  `compiler/src/wasm/mir/lower/flow.rs:76-80`.
- `scripts/run-night-tests.sh`: directives `:78-87`, the per-file run `:93-128`, the
  summary `:131-135`.
- `scripts/tests/test_run_night_tests.py`: `setUp` copies the scripts (`:16-23`); the
  directive cases start at `:105`.
- `scripts/tests/test_census_check.py`: `LiveCensusTests` (`:188-210`).
- `scripts/run-aot-differential.sh:84-95` reads the same directives and matches only
  `lane-marker=required` (read): a new directive needs no change there.

**The record's text** (one pure function, `slow_record(op, name) -> String`, beside
`slow_census`): the mnemonic (`mir::print::mnemonic`), then the kind, then the name
`slow_census` appends today. Kinds:

- `RtOp::InitElem` with `INIT_ATTR_HIDDEN` (`compiler/src/wasm/mir/abi.rs:440`):
  **`js.rt.initelem:hidden`**, also when the op's RANGES duty is set (its mnemonic is then
  `js.rt.initelem.ranges`, `compiler/src/mir/print.rs:420-421`; the record drops `.ranges`
  so that one record names every hidden define; D6);
- `RtOp::CheckPrivateField(0, _)` (`compiler/src/mir/ops.rs:297-299`; 0 is `ThrowHas`,
  spec 4): **`js.rt.checkprivatefield:throwhas`**.

The line becomes `night: mir slowcall {id} sid#{script} {block} {record}`. No lowering
calls `slow_census` for these two ops until PR 2 and PR 3.

**Red tests first.**

1. Rust, in `compiler/src/wasm/mir/lower/props.rs` (a test module, new) or beside the
   function: `slow_record` of a hidden `InitElem` with and without the RANGES duty, of an
   `InitElem` with `INIT_ATTR_ENUMERATE`, of `CheckPrivateField(0, 3)` and
   `CheckPrivateField(1, 5)`, and of a `GetPropData`. The red commit adds `slow_record` as
   a stub that returns what line `:160-164` prints today.
   Command: `cargo test --workspace --locked slow_record`. Red: the two suffixed
   assertions fail (`left: "js.rt.initelem"`, `right: "js.rt.initelem:hidden"`); the others
   pass. Right reason: the kind is not printed.
2. `scripts/tests/test_run_night_tests.py`: `setUp` also copies `tools/census-check.py`
   into the temporary root; a fake shell that prints a recorded census (the `SLOW` text of
   Task T1) when `NIGHT_OPTIONS` contains `--block-census`. Cases: a file whose bound holds
   passes and the runner prints `night tests: census-checked 1 files`; **a file whose bound
   is violated fails** with the checker's `census: FAIL` line under the runner's `FAIL`
   line; the census run's `NIGHT_OPTIONS` is the lane's own value with the two options
   appended (logged by the fake shell); no census run in the interpreter lane, under
   `--pipeline baseline`, or under `--mir-stress` (D2), and the runner then prints
   `census-checked 0 files`; a census run whose shell fails fails the file.
   Command: `python3 -m unittest scripts/tests/test_run_night_tests.py -v`.
   Red: every new case fails with the runner's status 2 and
   `unknown night-test directive in ...: // |night-test| census=...`
   (`scripts/run-night-tests.sh:85`). Right reason: the directive is unknown.
3. `LiveCensusTests` (needs `NIGHT_TEST_BUILD`): on `tests/fixtures/census/ctor.js`,
   `--slow js.rt.no.such.record=0..0` fails with exactly the one line "no site has record"
   and no "without a block" line. Red (on a build of the red commit): the checker reports
   every slow-call line as lacking its block (run: that census has 124 slow-call lines).

**The change.** `slow_record` and the block in the line (about 10 compiler lines). In the
runner: collect `census=` lines (`:78-87`); after a passing run in the AOT lane, when
`NIGHT_OPTIONS` names neither `--pipeline baseline` nor `--mir-stress`, run the file once
more with `NIGHT_OPTIONS="${NIGHT_OPTIONS:-} --mir-exit-census --block-census"`, write the
output to a temporary file and run
`python3 "$here/tools/census-check.py" <arguments, split on spaces> "$file"`; a non-zero
status of either fails the file and prints the checker's output. Print
`night tests: census-checked K files` on its own line before the existing summary line,
which stays byte-for-byte (`:132`, `:134`). Update the directive comment (`:61-68`).

**Green check.** The three commands above. Then, with `B` rebuilt from this branch:
`NIGHT_TEST_BUILD="$B" python3 -m unittest scripts/tests/test_census_check.py -v` (no
skip), and `python3 scripts/test-build-level.py "$B"` (hosted CI runs it and fails on a
skip, `.github/workflows/engine-release.yml:139-144`).

**Mutants.** Runner ignores the checker's status (the violated-bound case); runner replaces
`NIGHT_OPTIONS` instead of appending (the logging case); the suffix dropped for one op
(Rust case 1); the block dropped from the line (live case 3).

**Commits.** `test: slow-call record text and the census= night-test directive` (red),
then `feat: slow-call lines name their block and kind; census= directive`.

## PR T: verification, description

Verification (`AGENTS.md` "Verification"; record base totals on `origin/yurt` first, in the
same session):

1. `cargo fmt --all -- --check`; `cargo check --workspace --locked`;
   `cargo test --workspace --locked` (every `test result:` line: base totals plus 1 new
   test, 0 failed); `cargo clippy --workspace --all-targets --locked -- -D warnings`.
2. `bash -n scripts/run-night-tests.sh`; `actionlint` if available (no workflow changes
   are planned).
3. `python3 -m unittest discover -s scripts/tests`: the base's result on this machine at
   1b was 234 tests with 22 failures, all in `test_snapshot_roundtrip.py` (an `rm` guard,
   1b plan "Environment trap"). Re-record the base; the head must show the same failures
   and no other, and the new cases in its total.
4. Night tests, four tiers (`B` rebuilt from this branch):

   ```sh
   NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage scripts/run-night-tests.sh "$B"
   NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B"
   NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline baseline --strict-coverage" scripts/run-night-tests.sh "$B"
   NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline mir --mir-stress 3 --strict-coverage" scripts/run-night-tests.sh "$B"
   ```

   Each prints `night tests: 167 passed, 0 failed` (167 files at `3a3e6b6`, counted) and
   `night tests: census-checked 0 files` (no file has the directive yet). A lower passed
   count fails whatever the exit status.
5. jit-tests in both lanes are unaffected in principle (one diagnostic line changes); run
   the `fields` and `class` directories as the quick check:
   `scripts/run-jit-tests.sh "$R" "$B" -- --format=automation fields class` and its
   `NIGHT_INPROCESS_OFF=1` counterpart; 1b's record is 139 and 141 passed, 0 failed.
   The full run is PR 2's.

PR description: "Stack: 1/3. Part of #53." Production lines (about 10, compiler) and
tooling and test lines (about 170) reported apart; the rule list of the checker; the
recorded limit of `--site`; D2 and D6 as decided at review; what was not run.

---

# Part 2: the inline private define (PR 2, 7 tasks)

**Preconditions.** PR T's head is reviewed (it need not be merged: this branch is stacked
on it). Worktree `private-define-inline` from the head of `census-tooling`. Search issues
and PRs for `init_elem`, `InitHiddenElem`, `NightPurgeMovableCaches`, #102 and #103 again.

**Out of scope for PR 2** (spec 10): the presence check (PR 3); private reads and writes;
a baseline-tier arm; a helper-side table behind the arm; rows for privates-only classes;
`static` privates, private methods and accessors; the fill rules of the named rows and the
other caches' purge (they stay with #102); the helper type check of the snapshot tool
(#103); the slice callback's lifetime at teardown (an issue the coordinating session
files).

## Step 0 (no commit): settle what could fail a task

Record every result under `/home/user/nm-logs/slice2/pr2-step0/`.

- [ ] **0.1 Base.** Rebuild `B` from the branch. Record base totals: the four cargo
      commands; `python3 scripts/test-layout-table.py "$B"` (`layout-table: 105 passed`;
      `EXPECTED = 105`, `scripts/test-layout-table.py:14`); the four night tiers (167);
      full jit-tests in both lanes (1b's record at its head: 14297 passed AOT, 14453
      interpreter, 0 unexpected; count `^TEST-PASS` and `^TEST-UNEXPECTED`); the scoped
      jstests of Verification 6 (1b's record: 1531, 1426 and 4 passed per lane).
- [ ] **0.2 Collector testing functions: settled (run).** Use `startgc(1)` and assert
      `gcstate() === "Mark"`; step with `gcslice(1)` where the collection must stay
      unfinished and `finishgc()` where it must end. Nothing goes to the user.
      If the branch's build disagrees with the table at the top, stop and report.
- [ ] **0.3 A collection inside the fill (spec 8.2, "A collection inside the fill").**
      The `gcparam("maxBytes")` route was run and does not work (table at the top). Spend
      at most one hour on any other JavaScript route; the test is that
      `gcparam("majorGCNumber")` rises by exactly 1 across one construction whose define
      is a first-time transition, `gcstate()` is `"NotActive"` before and after, in ten
      runs out of ten in the AOT lane. Outcomes:
  - *A route exists:* use it in `private-define-gc-infill.js`; no switch.
  - *None exists* (expected): the user's pre-approved test-only switch (spec 12 item 9)
    applies. It needs 0.4. **Back to the user before building it** only if 0.4's cost
    bound is exceeded; otherwise proceed and report it in the PR.
- [ ] **0.4 `NIGHT_TEST_HOOKS` and the runtime: settled as "does not reach it" (read).**
      If 0.3 needs the switch, the smallest form that keeps `js` free of it is a second
      static library of the same sources with `NIGHT_TEST_HOOKS=1`, linked by `js-inproc`
      in place of `night_runtime` when the option is on (`CMakeLists.txt:266`, `:354-358`,
      `:381-383`), and `scripts/tests/test_no_test_hooks.py` extended with the switch's
      global and native names (`:38-39`) so that it keeps showing `js` has none. Measure
      the added build time of an ON build. **Stop and go to the user** if it needs more
      than that one extra target (about 15 CMake lines), or more than doubles the runtime
      library's compile time in the hosted build: the switch was approved, a build-shape
      change of that size was not. The alternative to put to the user then: record
      "generation test dropped" as a survivor at the JavaScript level (the predicate's
      unit test kills it as a pure function; the sampling point stays with review, which
      spec 11 already says).
- [ ] **0.5 A range-claimed layout with a leading private** (spec 8.2 first row, RANGES).
      The allocation word has RANGES only when the layout has a range claim
      (`compiler/src/wasm/mir/stamp.rs:50-54`, `:78-83`); no per-field int32 range was
      found in the facts dump (a grep of `compiler/src/likelier/dump.rs` shows only array
      element claims and slot-table kinds; the file was not read in full), so use a
      scratch mutant:
      make the vouch clear nothing (`runtime/NightRuntime.cpp:2365-2366`, set both masks
      to 0), rebuild the runtime, and probe `nightClassWord(this)` as the first body
      statement of candidates `class R { #p = 0; constructor(i) { probe; this.a = <expr> } }`
      with the pref on, for int32 expressions with a known range (`i & 7`, a constant, a
      loop counter). Bit `0x40000000` (`runtime/NightObjectWord.h:77`) on the probed word
      means the layout has the claim. Revert the mutant. Outcomes:
  - *Found:* a fourth word file (`private-define-word-range.js`) and the Rust test of the
    allocation word (Task 5); both RANGES mutants must be killed in Task 6.
  - *Not found:* both RANGES mutants are recorded survivors with this evidence, as spec
    8.2 allows. Nothing goes to the user.
- [ ] **0.6 The fixed-slot count of the object-literal receiver** (spec 8.2, "Fixed-slot
      only", file 2). It cannot be observed before a populate exists. Predicted from the
      engine's allocation kinds (not opened; from memory): a literal with 4 properties
      fills its fixed slots and one with 3 has a free one. Fix it in Task 4's green run:
      file 2 must read "slow calls equal executions", and a scratch copy of file 2 with one
      property fewer must read 1 slow call. If the 4-property literal is not full, try 8,
      then 2, the same way; record the count in the file's comment. The receiver is built
      in a function that the test also asserts compiled (`mir-has`), or in global code,
      and the count is the one of that way of building it: `RtOp::NewObject` carries a
      fixed-slot count of the compiler's own (`compiler/src/mir/ops.rs:258-260`), so the
      two can differ. Nothing goes to the user unless no receiver is full in any size up
      to 16: then the "populate admits a dynamic slot" mutant is a survivor and the user
      is told.
- [ ] **0.7 Counts under `--mir-stress 3`: settled (run): they do not hold.** D2: the
      runner makes no census run in that tier (Task T2). The PR says so. If review of PR T
      decided otherwise, follow that decision here.
- [ ] **0.8 One lowered site per (script, block).** Spec 11 leaves open whether a function
      lowered twice or an inlined copy can make two slow-call lines share a block. After
      Task 3 (the first build that prints the record) run every fixture's census once and
      look for the checker's fail-closed lines. If one appears, stop: the fixture or the
      record needs a change that the spec did not size.

## Task 1: red

**Goal.** The fixtures of spec 8.2 exist with their directives and fail for the stated
reason; the allocator's test fails.

**Files (all new unless noted).** Under `tests/jit-test/night/`. Each file states, in its
header comment, the sequence it runs, the bound derived from it and the mutant it exists
to kill. Every file that reads a word starts with
`// |night-test| lane-marker=required` and guards word assertions with
`nightTestLane() === "aot"`, as `tests/jit-test/night/private-vouch.js:1-13` does. Every
file that needs the hint has
`// |night-test| setpref=experimental.inline_simple_field_initializers=true` and a
`mir-has` of the hinted op's text (Task 5 fixes the text). Bounds are of the form
`// |night-test| census=--site js.rt.initelem:hidden=EXEC:MIN..MAX`.

| File | Spec 8.2 row | Sequence and bound | Green after |
|---|---|---|---|
| `private-define-word-pa.js`, `-word-ppa.js`, `-word-apb.js` (and `-word-range.js` if 0.5 found a layout) | helper and arm leave the same word; hint text | typed int32 inlined-form class, one per file, `nightClassWord(this)` first in the body, a public store after it. W constructions, `gc()`, one construction, W more; the three probed words equal, each with the sentinel, the row's early key, every private bit and TYPES. Per define: `=2W+1:2..2` | Task 5 |
| `private-define-shape.js` | shape compare | `class S extends B { #s = 0 }` over returned `{}` (W times), `{a: 1}` (W times), `{}` once; `o.a`, `Object.keys(o)`, the private on all. `=2W+1:3..3` | Task 4 |
| `private-define-key.js` | key compare | one function returning `class extends B { #x = 0; static has(o) { return #x in o } }`, called twice (A, B); W of `new A(o)`, then `new B(o2)`; `B.has(o2) && !A.has(o2)`. `=W+1:2..2` | Task 4 |
| `private-define-mask-slots.js` | case 1's mask: SLOTS | a stamped receiver after one named add, word asserted with SLOTS and neither CLOSED nor RANGES just before the define, at a warmed site; result as the helper's. Bound: one slow call per such receiver, read from the sequence | Task 4 |
| `private-define-mask-ranges.js` | case 1's mask: RANGES | a word with RANGES and neither SLOTS nor CLOSED, asserted, at a warmed site; RANGES cleared. If no such word is reachable (spec 11), no file: a recorded survivor | Task 4 |
| `private-define-foreign-key.js` | case 2 needs the word's key | a hinted site reached by a receiver under construction for another row; words as on the helper path. If no inlined-form class reaches it, no file: the Rust test of Task 5 covers the constant and the mutant is "not killed by behaviour" | Task 5 |
| `private-define-fixed-free.js`, `private-define-fixed-full.js` | fixed-slot only | `class F extends B { #p = 0 }`; file 1 over fresh receivers with a free fixed slot, `=W:1..1`; file 2 over full receivers (0.6), field readable, `=W:W..W` | Task 4 (file 2 reads green from Task 3; its mutant is Task 6's) |
| `private-define-nonextensible.js` | vouched only | fresh `Object.preventExtensions({a: 1})` receivers with a free fixed slot; field present on each; `=W:W..W` | as file 2 above |
| `private-define-gc-major.js` | a major collection empties the row | warm; then k times `gc()` and one construction. `=W+k:1+k..1+k`. No `minorgc()` | Task 4 |
| `private-define-gc-minor.js` | a minor collection | the same with `minorgc()`: results; `=W+k:1..1+k` | Task 4 |
| `private-define-gc-inprogress.js` | no fill while a collection is in progress | warm; `startgc(1)`, assert `"Mark"`; n constructions (n = 3), assert still `"Mark"`; `finishgc()`; m constructions. `=W+n+m:1+n+1..1+n+1` | Task 4 |
| `private-define-gc-infill.js` | a collection inside the fill | by the route of 0.3 or the switch of 0.4: one whole collection inside the first define; the next construction misses again (2 slow calls, not 1). Absent if 0.4 went to the user and the answer was "survivor" | Task 4 |
| `private-define-gc-teardown.js` | teardown with a collection pending | the last statements are `startgc(1)` and an assertion of `"Mark"` (D4: not `"Prepare"`); pass is the expected output and status 0. No mutant claimed | Task 4 |
| `private-define-dropped-class.js` | a dropped class | a class and its symbol dropped and collected, the site reused by a new evaluation; results only | Task 4 |
| `private-define-barrier.js` | value barrier | a return override over an object made old by `minorgc()`; the value is a fresh nursery object referenced only from the private slot; `minorgc()`; read it back through the private. Bound allows one extra miss per `minorgc()` call | Task 4 |

W is 20 unless a file says otherwise (small enough that no minor collection happens by
itself, spec 8.1). All counts are fixed from each file's own red and green runs and written
into the directive; a count that differs from the derivation is explained in the header or
the fixture is wrong.

Three rules of spec 8.1 that every file follows: warm in a group, then mismatch on purpose;
know the field form (a base class or a non-literal initializer means the
initializer-function form and case 1 only); an expected throw is an exit and needs
`--allow-exit SID:PC` (no PR 2 fixture expects a throw; a fixture that takes a `guard`
exit on purpose, such as the foreign-key one, lists it, read from its red run).

**The allocator's Rust test.** In `compiler/src/wasm/mir/lower.rs` (a test module; the file
has none today), for a small type `PrivateRows` that Task 3 gives the lowering: asking for
the same instruction twice returns one index; two instructions get two indices; the result
does not depend on the order of the first requests; the `next` source is called once per
instruction. The red commit adds `PrivateRows` as a stub whose `row` calls `next` every
time.

**Commands and what red looks like.**

- `NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage scripts/run-night-tests.sh "$B"`
  (and `--pipeline mir` alone): every file with a `census=` directive fails with
  `census: FAIL rule 4: no site has record js.rt.initelem:hidden` (or rule 5's same
  message). Right reason: no hidden define makes a slow-call record before Task 3. The
  word files also fail their `mir-has` ("the compiled module lacks ..."): no hint yet.
  Record `night tests: 167 passed, F failed` with F the number of new files that carry a
  directive.
- The other three tiers (interpreter, baseline, stress) run the same files for results
  only and must already pass: a results failure there is a broken fixture, not a red test.
- `cargo test --workspace --locked private_rows`: the "same instruction twice" assertion
  fails (two different indices). Right reason: no map.

**Kills.** None yet; this task is the red side of Tasks 3 to 5.

**Commit.** `test: red fixtures and allocator test for the inline private define`.

## Task 2: the helper's signature

**Goal.** `night_runtime_init_elem` takes `cacheIdx`; the accessor helper keeps its own
six-parameter signature; no behaviour changes (spec 5.5).

**Files, every one in the same commit.**

| Where | Change |
|---|---|
| `runtime/NightRuntime.cpp:4686-4687` (definition), `runtime/NightRuntime.h:756-758` (declaration) | one more `uint32_t cacheIdx`, unused in this task; the comment at `:4684-4685` gains the sentence `night_runtime_init_prop` has (`:4617-4619`) |
| `compiler/src/wasm/translate.rs:3614-3625` | `init_elem_sig` gains a trailing `Type::I32` |
| `compiler/src/wasm/translate.rs:3626-3633` | `night_runtime_init_elem_getset` gets its own `init_elem_getset_sig` with today's six parameters; the comment "(= init_elem_sig shape)" goes |
| `compiler/src/wasm/translate.rs:389-391` | the helper's doc line |
| `compiler/src/wasm/baseline/codegen/op_objects.rs:57`, `:65`, `:72` | each call passes `u32::MAX` last, as `:44-45` does for `init_prop` |
| `compiler/src/wasm/mir/lower/inst_runtime.rs:74-75` | passes `u32::MAX` last for every attrs value (the site index comes in Task 3) |

Not changed, and checked by grep at execution: `runtime/NightHelperList.h:112` (a name
list), `compiler/src/wasm/mod.rs:841` (resolution by name), the accessor helper's C++ and
its callers (`baseline/codegen/op_objects.rs:100-107`, `mir/lower/inst_runtime.rs:291-294`).

**Red test first.** Rust, in the test module of `compiler/src/wasm/translate.rs` (it has
`module_with_helpers`, `:3075`): the stub of `night_runtime_init_elem` has seven
parameters ending in `I32`, and the stub of `night_runtime_init_elem_getset` has six.
Command: `cargo test --workspace --locked init_elem_signatures`. Red: `left: 6, right: 7`
for the first assertion. Right reason: the parameter does not exist. (The second
assertion passes while red and is the guard of the split: it goes red if the split is
forgotten when the first signature grows, which is the defect spec 5.5 names; show that
once as a mutant.)

**Green check.** The Rust test; a rebuild of `B` (a caller with the wrong arity fails the
module's validation at load, so a missed caller shows as every night test failing, not as a
pass); the four night tiers with the same totals as Task 1's red run (no file changes
state); the existing array-literal baseline test in `translate.rs` (near `:6076-6095`,
`InitElemArray` and `InitElemInc`) still passes. The snapshot flow with an array literal
and a computed-key accessor is run in Task 7, once, for the PR.

**Kills.** The shared-signature mutant above.

**Commits.** `test: night_runtime_init_elem has its own seven-parameter signature` (red),
then `feat: cacheIdx argument on night_runtime_init_elem; split the accessor helper's signature`.

## Task 3: the row constant, the ABI bump, the allocator, the arm with case 1

**Goal.** Every hidden define has a site row and an inline arm (case 1 only). The populate
is not called yet, so no row is ever filled and every define still takes the helper: slow
calls equal executions (spec 9, PR 2 task 3).

**Files.**

- `runtime/NightRegionShape.h:50-53` (the site-row entries of the macro): one new entry
  for the key's offset in the transition row, value 16, with a comment that the word is a
  private-name symbol's cell address in a private-define row and prototype pointer 0 in a
  named row. `compiler/build.rs:145-210` turns it into a `crate::region_shape` constant.
- `runtime/NightRegistration.h:33`: `NightAotAbiVersion` 14 to **15**. The compiler's and
  the snapshot reader's copies are generated (`compiler/build.rs:50`, `:88`;
  `snapshot/build.rs:35-49`). At execution, grep `tests/` and `scripts/` for a literal
  that tracks the version (none was found by a grep for the constant's name outside
  `tests/runtime/layout_table_test.cpp:1181`, `:1390`, which use the constant).
- `compiler/src/wasm/mir/abi.rs:401-407`: `IC_TRANS_KEY` from the generated constant,
  with `const _: () = assert!(IC_TRANS_KEY == IC_TRANS_PROTO0);` (the two rows share the
  word, spec 5.1).
- `compiler/src/wasm/mir/lower.rs:360` (`struct Lower`): a `PrivateRows` field, and
  `private_define_row(define_inst) -> u32`, which asks it with
  `self.atoms.next_prop_cache()` (the allocator `init_field` uses,
  `compiler/src/wasm/mir/lower/props.rs:676`). It is the only source of an index for a
  hidden define and has no other caller.
- `compiler/src/wasm/mir/lower/props.rs`, after `init_field` (`:651-738`): the arm, one
  function `private_define_inline(inst, obj, key, val) -> R<u32>` that returns the site
  index with `cur` on the miss block. Steps of spec 5.3, in this order, with no store
  before the last compare:
  1. tags: object and symbol (`tag_of`, `tag_is`,
     `compiler/src/wasm/mir/lower/boxing.rs:6`, `:12`), else miss;
  2. the row address (`ic_addr(cache * INLINE_IC_STRIDE)` then `IC_TRANS_ROW_OFF`, as
     `props.rs:677-679`); `row.old == shape(obj)`, else miss;
  3. `row.key == the key's cell address`, else miss;
  4. case 1: `w & (CLASS_WORD_SLOTS | CLASS_WORD_CLOSED | CLASS_WORD_RANGES) == 0`, else
     miss;
  5. store the value at `obj + row.slot_off`; store `row.new` as the shape; the post
     barrier with `row.abs_slot` unless the value is statically a number (the test of
     `props.rs:674`, the barrier of `:707-710`); the word is not written in case 1;
  6. `self.edge(inst, 0, &[])`: the op's `ok_clean`.
- `compiler/src/wasm/mir/lower/inst_runtime.rs:56-76`: for `INIT_ATTR_HIDDEN`, call the
  arm, then `self.slow_census(inst)` on the miss, then the helper with the site index as
  the last argument; every other attrs value passes `u32::MAX`.

**Reference.** `/home/user/nm-logs/slice2/scratch-variants.diff`, the hunk on
`inst_runtime.rs` (its lines 27 to 84), is the measured prototype of this arm. It differs
from the spec in three places, and the spec wins in each: it compares and stores a
**cached whole class word** from the row (`IC_TRANS_PROTO0 + 4`, `+ 8`) where the spec has
the two-case word rule and no word in the row; it passes the site in the **attrs bits**
(`(cache + 1) << 8`) where the spec has the `cacheIdx` argument of Task 2; and its helper
fills **without the G1 rule** (no collector test, no generation test), which is Task 4.
It also allocates its index inline; here the index comes from `private_define_row`.

**Red tests.** Task 1's (the allocator test and the fixtures), plus one Rust test added
red here, in the `translate.rs` test module with `lower_mir_into` (`:6281`) and
`masked_eq_consts` (`:6314`): parsed MIR with two hidden `js.rt.initelem` and one
`init_field`-free named add lowers to a body in which the two helper calls carry two
different constant site indices, neither equal to the named site's, and whose case-1
compare is `i32.eq(i32.and(w, SLOTS | CLOSED | RANGES), 0)`; an `InitElem` with
`INIT_ATTR_ENUMERATE` carries `u32::MAX`. Red before the change: both indices are
`u32::MAX`.

**Green checks, and what is still red.**

- `cargo test --workspace --locked private_rows` and the lowered-body test pass.
- Rebuild `B`. `python3 scripts/test-layout-table.py "$B"`: still 105 (the descriptor
  cases use the constant; `tests/runtime/layout_table_test.cpp:1390` is the
  version-mismatch case and must still pass: a mismatched pair is refused).
- AOT default and `--pipeline mir`: every fixture now **has** the record. The files whose
  bound is "slow calls equal executions" (`-fixed-full`, `-nonextensible`) pass. Every
  other file fails with rule 5 naming a site whose slow calls equal its executions (for
  example `executing site sid#S bN: ran 21, 21 slow calls` against `21:2..2`). That is the
  right reason for this task: an empty row never hits. A file that passes here and should
  not has a bound that cannot fail: fix the fixture.
- The other three tiers: unchanged totals. Results never change in this task.
- Step 0.8: no fail-closed line in any fixture's census.

**Kills (shown now).** Allocator returns a fresh index per request (the Rust test); the
hidden define does not call `slow_census` (every fixture: "no site has record"); attrs
test dropped so that an ordinary element store gets a row (the lowered-body test).

**Commits.** `test: hidden defines lower to distinct site rows` (red, the lowered-body
test), then
`feat: site row and inline arm (case 1) for the hidden define; NightAotAbiVersion 15`.

## Task 4: the collector rules and the populate

**Goal.** The helper fills a private-define row under rule G1; the site rows are emptied
at the start of marking (spec 5.5 "The fill", spec 5.7).

**Files.**

- New engine-free header `runtime/NightSiteRows.h` (about 15 lines): the predicate
  `NightSiteRowFillAllowed(bool busyBefore, uint32_t genBefore, uint32_t genAfter,
  bool busyAfter)`, true only for (idle, equal, idle). A new header, not
  `runtime/NightLayoutTable.h`, because that one is "the layout table's pre-install check"
  (`runtime/NightLayoutTable.h:4-6`); the unit-test program includes headers directly
  (`tests/runtime/layout_table_test.cpp:22`), so no CMake change is needed.
- `tests/runtime/layout_table_test.cpp` (cases are listed with `CASE(...)`, `:1440-1448`):
  one case with the full 16-row truth table. `scripts/test-layout-table.py:14`:
  `EXPECTED` 105 to **106**.
- `runtime/NightRuntime.cpp:3825-3836`: the first two steps of `NightPurgeMovableCaches`
  (the generation bump under `propicGenPtr`, the zeroing of the site region under
  `propicPtr && propicLen`) become `js::night::NightInvalidateSiteRows(JSContext* cx)`,
  which `NightPurgeMovableCaches` calls first; declared in `runtime/NightRuntime.h`.
- `runtime/NightHooks.cpp:174-182` (`TraceRoots`): inside the existing state test, after
  the stack trace: `if (state->runtime && JS::RuntimeHeapIsMajorCollecting())
  NightInvalidateSiteRows(cx);` (`JS::RuntimeHeapIsMajorCollecting`, engine
  `include/js/HeapAPI.h:460`). No tracer is registered.
- `runtime/NightInlineCaches.cpp` (beside `NightPopulateAddTransition`, `:71-146`) and its
  declaration in `runtime/NightInlineCaches.h` (near `:58`): `NightPopulatePrivateDefine`.
  It writes the row only if the predicate holds with `JS::IsIncrementalGCInProgress(cx)`
  read now (engine `include/js/GCAPI.h:1022`) and `InlineGen(cx)` read now, the
  environment has a generation word (`propicGenPtr`, as `runtime/NightRuntime.cpp:3827`),
  and the transition is the exact fixed-slot append of spec 5.5 (native, shared shape
  before and after; new span = old span + 1; the last property is this key, a data
  property at the old span, below the fixed-slot count, writable, configurable, not
  enumerable; no `addProperty` class hook; not watched). Between the collector tests and
  the last store it makes no call that can collect. The row is written with the old shape
  last, as `FillTransRow` does (`runtime/NightRuntime.cpp:911-926`), words 5 to 11 zero,
  word 4 the symbol's address. The `static_assert` on
  `!IsNurseryAllocable(AllocKind::SYMBOL) && !IsCompactingKind(AllocKind::SYMBOL)` and the
  debug assertion on the previous-map count (spec 5.5) sit here.
- `runtime/NightRuntime.cpp:4725-4741` (the end of `night_runtime_init_elem`): when
  `cacheIdx != UINT32_MAX` and `vouched`: read `g0 = InlineGen(cx)`,
  `busy0 = JS::IsIncrementalGCInProgress(cx)`, the shape address and the shared slot span
  (`NightObjectShape`, `NightObjectSlotSpanIfShared`, `runtime/NightInlineCaches.h:46-47`)
  **before** `JS_DefinePropertyById`; on success call the populate with the rooted
  receiver and id, `g0`, `busy0`, the two values and `InlineTransRow(cx, cacheIdx)`
  (`:802-807`). The helper adds no root.
- If 0.3 chose the switch: the one-shot "collect after the next define" in the helper,
  under `#ifdef NIGHT_TEST_HOOKS` only, with its shell function and 0.4's build change.

The prototype's populate (`scratch-variants.diff`, the hunk on
`runtime/NightInlineCaches.cpp`, its lines 85 to 124) is the shape of the append test; it
lacks the collector rule and writes no row.

**Red tests first.**

1. The C++ unit case, with `NightSiteRowFillAllowed` as a stub that returns `true`.
   Command: rebuild `B`, `python3 scripts/test-layout-table.py "$B"`. Red:
   `layout-table tests: 105 passed, 1 failed` and the script's `FAILED (1 failed)`; with
   `EXPECTED` already 106. Right reason: 15 of the 16 rows must be false.
2. Task 1's fixtures, as left by Task 3 (slow calls equal executions).

**Green checks.**

- `python3 scripts/test-layout-table.py "$B"`: `layout-table: 106 passed`.
- AOT default and `--pipeline mir`: every case-1 file of Task 1's table marked "Task 4"
  passes with its bound; `night tests: census-checked K files` with K the number of
  directive files. Still red, for Task 5: the word files (case 2 does not exist: their
  defines miss every time on SLOTS, and they lack the hint) and `-foreign-key`.
- Step 0.6: the full-receiver property count is fixed here, with its control.
- The other three tiers: totals unchanged; baseline and the interpreter never fill.

**Kills (each shown red now, on the committed fixtures; first diagnostic recorded).**

| Mutant | Killed by |
|---|---|
| each of the three predicate conditions dropped alone | the unit case (one row of the table) |
| the populate without the fixed-slot test (admits a dynamic slot) | `-fixed-full`: slow calls drop to 1 |
| the fill without the vouch test | `-nonextensible`: slow calls drop to 1 |
| the row not purged by a major collection (`NightInvalidateSiteRows` zeroes nothing and the slice callback's purge skips the site region) | `-gc-major`: below `1 + k` |
| both in-progress tests dropped | `-gc-inprogress`: the sum drops to 3 |
| the generation test dropped | `-gc-infill` (if it exists; else the unit case only, reported) |
| the populate accepts an enumerable or non-append transition | `-shape` or a computed-key method site in an existing fixture; if neither goes red, a survivor to report |
| key not written to the row (word 4 left zero) | `-key`: every define slow |

Recorded survivors (spec 8.2, spec 11), to be listed in the PR, not re-argued: each
in-progress test dropped alone and "idle before" dropped, at the JavaScript level; the
`TraceRoots` call dropped (the slice callback's purge also runs); the teardown and
dropped-class files claim no mutant.

**Commits.** `test: the site-row fill predicate's truth table` (red), then
`feat: fill private-define rows across an idle collector; empty site rows at the start of marking`.

## Task 5: the hint and case 2

**Goal.** The op carries an optional `(K, i)`; the lowering validates it and emits case 2
(spec 5.2, 5.4).

**Files.**

- `compiler/src/mir/ops.rs:265-269`: `InitElem(u32, bool, Option<(LayoutKey, u32)>)`.
  Every pattern on the variant is updated: `compiler/src/mir/ops.rs:432`,
  `compiler/src/mir/print.rs:420-421` and `:642`, `compiler/src/mir/parse.rs:1333`,
  `compiler/src/mir/ops/signature.rs:786`,
  `compiler/src/wasm/mir/build/op_objects.rs:106`, `:120`, `:134`,
  `compiler/src/wasm/mir/lower/inst_runtime.rs:56` (grep `InitElem(` at execution for any
  other). Effects are unchanged (`compiler/src/mir/ops/effects.rs:196`, the `JsRt` arm).
- Text: after the attrs, `, entry L<K>, <i>`; a site without the hint prints as today, so
  only hinted sites change their dump (`guard.ctor`'s `L0, 1` is the precedent,
  `compiler/src/mir/print.rs:597`). The fixtures' directive is `mir-has=entry L`.
- `compiler/src/wasm/mir/build/ctors.rs:251-276`: the body up to the final test becomes
  one function, "the entry of K this site's define adds", which accepts both receiver
  forms as `ctor_set` does (`:294-301`): `Ty::Ctor(key, n, _)` and `Ty::Val` with a
  `ctor_hint`. `compiler/src/wasm/mir/build/op_objects.rs:101-109` calls it on the
  receiver before the op for the field, and `ctor_note_private_add` calls it after the
  fence for the advance, as today.
- `compiler/src/wasm/mir/lower/props.rs` (`private_define_inline`): validation of the
  hint on `self.mm.layouts` (K present; `early_key(K)` is `Some`,
  `compiler/src/wasm/mir/stamp.rs:17-19`; `is_opaque(i)`,
  `compiler/src/mir/module.rs:81-83`; `i < FieldSet::WORD_BITS`,
  `compiler/src/mir/types.rs:380`), returning an error like the one of
  `compiler/src/wasm/mir/lower/inst_construct.rs:200-201`; then case 2 before the miss:
  `w & (SENTINEL | KEY_FIELD | SLOTS) == SENTINEL | early_key(K) << EARLY_KEY_SHIFT | SLOTS`
  and `row.slot_off == FIXED_SLOTS_BASE + 8 * i`, with `w' = (w & !RANGES) | 1 << i`,
  the word `init_field` writes (`props.rs:713-722`). Case 1 is tried first; a word that
  fails both is a miss.
- Comments naming each other at `NightAddPropCheck`'s D6 branch
  (`runtime/NightRuntime.cpp:7844-7850`, `:7887-7892`), at `AutoVouchedStore`
  (`:2354-2376`) and at the arm (spec 7, tie 4).

**Red tests first (Rust; all red before the change, the first three because the syntax
does not exist: the red commit adds the variant's third field as always `None` and a
parser that rejects `entry`, so the tests compile).**

1. Round trip, in `compiler/src/mir/tests/mod.rs` (beside `priv_roundtrips`, `:1370`): a
   hinted define prints and parses to the same module; an unhinted one prints as today.
   Red: a parse error at `entry`.
2. Negative lowering, in the `translate.rs` test module (`lower_mir_into`, `:6281`):
   parsed MIR whose hint names a real K with a **named** entry at `i` is rejected; so is
   an unknown K; so is `i = 16`. Red: the parse error; after the syntax exists and before
   the validation, the lowering succeeds, which is the mutant "validation dropped".
3. Case 2 on a field that is not last: a hinted `(K, 1)` of a three-entry row lowers to a
   compare under the mask `SENTINEL | KEY_FIELD | SLOTS` with the constant
   `SENTINEL | early_key(K) << 18 | SLOTS` (`masked_eq_consts`, `:6314`) and to an update
   `& !RANGES | 1 << 1`.
4. Case 2 needs the slot: the same body compares the row's slot offset with
   `FIXED_SLOTS_BASE + 8 * 1` before any store.
5. If 0.5 found a layout: the allocation word of that layout's `new` has RANGES
   (`alloc_word_of`'s pattern, `:6394`). It may pass while red; it is the evidence spec
   8.2 asks for, not a red test, and says so.

Command: `cargo test --workspace --locked` filtered by each test's name; record each
red line.

**Green checks.** The Rust tests. AOT default and `--pipeline mir`: the word files and
`-foreign-key` pass; **every** Task 1 file is now green; `census-checked K files` with K
the number of directive files; the other three tiers unchanged. Existing fixtures with a
`mir-has` or `mir-lacks` on `js.rt.initelem` text: grep them and confirm none depends on
the unhinted text of a now-hinted site.

**Kills (shown now).**

| Mutant | Killed by |
|---|---|
| hint not emitted by the builder | the word files' `mir-has` |
| validation dropped | Rust test 2 |
| wrong mask, key or bit in case 2 | Rust test 3 |
| slot compare dropped | Rust test 4 |
| case 2 sets no bit, or another bit | the word files (arm-built word differs from the helper-built one) |
| the arm clears TYPES | the word files (TYPES asserted on all three words) |
| the prediction function ignores the `Ty::Ctor` form (or the `Ty::Val` form) | the word files' `mir-has`, or the existing `private-ctor-hint*.js`; if neither, a survivor to report |

**Commits.** `test: the hint on js.rt.initelem: round trip, validation, case 2` (red), then
`feat: a validated (K, i) hint on the hidden define and the arm's case 2`.

## Task 6: mutants and existing fixtures (tests only)

**Goal.** Every mutant of spec 8.2 is shown red for its reason on the committed tests, or
recorded as a survivor with the reason; the existing word fixtures also assert on an
arm-built object.

**Existing fixtures.** Eleven of the eighteen `tests/jit-test/night/private-*.js` call
`nightClassWord` (grep): `private-add-check.js`, `private-ctor-path.js`,
`private-facts-prefoff.js`, `private-fallback.js`, `private-readers-own-add.js`,
`private-readers-own-table.js`, `private-readers.js`, `private-restamp-slot-names.js`,
`private-stamp-keyless.js`, `private-stamp-matrix.js`, `private-vouch.js`. For each, where
a word assertion is made on an object whose private define ran once (the helper), add a
warmed loop so that the same assertion is also made on an object the arm built. No
existing assertion is weakened or removed. List every changed file in the PR. If a file's
assertion would differ between the two objects, stop: that is a finding about the arm,
not a fixture to adjust.

**Mutants still to show** (those not shown in Tasks 3 to 5), one scratch build each:

| Mutant (spec 8.2) | Where | Must go red |
|---|---|---|
| shape compare dropped in the arm | `props.rs`, step 2 | `-shape`: the `{a: 1}` receiver loses `a` |
| key compare dropped in the arm | step 3 | `-key`: `A.has(o2)` |
| SLOTS dropped from case 1's mask | step 4 | `-mask-slots` |
| RANGES dropped from case 1's mask | step 4 | `-mask-ranges`, or the recorded survivor |
| CLOSED dropped from case 1's mask | step 4 | none: recorded as equivalent in results (spec 8.2) |
| case 2's key test dropped or compared with another K | Task 5 | `-foreign-key`, or "not killed by behaviour" with Rust test 3 |
| post barrier dropped | step 5 | `-barrier` |
| add hook: D6 sets no bit, or clears SLOTS, for a private key at an opaque entry (`runtime/NightRuntime.cpp:7847-7850`, `:7887-7892`) | C++ | the word files: the helper-built word changes, the arm-built does not |
| vouch also clears TYPES (`runtime/NightRuntime.cpp:2365-2366`) | C++ | the word files |
| vouch clears nothing; arm keeps RANGES | C++; `props.rs` | `-word-range`, or both recorded survivors (0.5) |

Report per mutant: the files that failed and the first diagnostic line. Any survivor not
in the spec's list is a finding for the user.

**Commit.** `test: warmed loops in the private word fixtures` (the only committed change).

## Task 7: verification and measurement

No production change. Everything below is run at the head, with `B` rebuilt from it; the
base numbers are Step 0.1's.

### Verification (`AGENTS.md` "Verification")

1. `cargo fmt --all -- --check`; `cargo check --workspace --locked`;
   `cargo test --workspace --locked` (base totals plus this PR's Rust tests: the
   allocator test, the signature test, the lowered-rows test, the four or five of Task 5;
   report exact totals per `test result:` line, 0 failed);
   `cargo clippy --workspace --all-targets --locked -- -D warnings`.
2. `python3 scripts/test-layout-table.py "$B"`: `layout-table: 106 passed`.
3. `python3 scripts/test-build-level.py "$B"`; `python3 -m unittest discover -s
   scripts/tests`: the base's failures and no other.
4. Night tests, the four tier commands of Part T: each `night tests: N passed, 0 failed`
   with N = 167 plus this PR's new files (15 to 18, by Step 0's outcomes), and in the two
   census-running tiers (default, `--pipeline mir`) `census-checked K files`. A tier whose
   passed count is below N fails.
5. jit-tests, both lanes:
   `scripts/run-jit-tests.sh "$R" "$B" -- --format=automation` and
   `NIGHT_INPROCESS_OFF=1 ...`: the base's `^TEST-PASS` totals (14297 and 14453 at 1b's
   head), 0 `^TEST-UNEXPECTED`. A lower executed total fails with exit 0 too.
6. Scoped jstests, both lanes, each filter separately:
   `scripts/run-jstests.sh "$R" "$B" -- --format=automation <filter>` and its
   `NIGHT_INPROCESS_OFF=1` counterpart, for `non262/PrivateName`,
   `test262/language/statements/class/elements`,
   `test262/language/expressions/class/elements`. Read the `NIGHT-JSTESTS` line: at 1b's
   head `passed=4`, `passed=1531 ... skipped=3`, `passed=1426 ... skipped=2`,
   `failed=0 timeout=0`, in both lanes. State filter and counts in the PR.
7. The shipping snapshot flow, once (a helper signature changed and the ABI version
   moved): a program with `main()` that has private fields, an array literal
   (`InitElemArray`, `InitElemInc`), a computed key and a computed-key getter and setter:
   `"$B/bin/nightmonkey" --shell "$B/bin/js" /absolute/program.js -o "$B/program-aot.wasm"`
   then `wasmtime run "$B/program-aot.wasm"`
   (`WASMTIME=/home/user/nm-tools/wasmtime-v45.0.0-x86_64-linux/wasmtime`), output equal
   to the interpreter's. Also `scripts/snapshot-roundtrip.sh` with `B`.
8. No-change gates (spec 8.5): `tools/diff-facts.py --fail-on-diff` over the 1b manifest,
   pref on and off, base against head: no difference. MIR dumps differ only by the
   `entry L..` field on private-define sites; list every differing line in the PR. The
   1b gate scripts are evidence outside the repository
   (`/home/user/nm-logs/1b-plan/r5/`); the base build for them is a second build
   directory or a rebuild of `B` at the base, recorded either way.

### The census of the timed programs (spec 8.4; evidence, run by hand)

Programs: `/home/user/nm-logs/slice2/progs/` and `/home/user/nm-logs/1b-step0/r4/progs/`.
For each of Priv, PrivSum, W3priv, W3lead, Lpriv, P2, P5priv, with N = 14,100,000:

```sh
NIGHT_OPTIONS="--mir-exit-census --block-census" "$B/bin/inproc-shell.sh" /abs/prog.js > census-prog.log 2>&1
python3 tools/census-check.py <rules> census-prog.log
```

Rules per program: no `--allow-exit` (0 exits taken); the stamp blocks of spec 8.4's table
with `--op`/`--count` (one `publish_layout` N times for Priv, PrivSum and W3lead; one
`ctor.publish` for W3priv; two `ctor.publish` blocks, N each, for Lpriv; none for P2 and
P5priv); and each hidden-define site as
`--site js.rt.initelem:hidden=14100000:1..141000` (two sites for the 2N programs, one for
Lpriv and P5priv). **B = 141,000 is 1% of a site's executions.**

**Stop condition (spec 5.7, spec 12 item 2):** if on any timed private program more than
1% of the hidden defines are slow calls (a `--site` line fails on its MAX), **stop and
return to the user with the counts.** A count that passes but is near B is reported to the
user as well.

### Timing (spec 8.7; a measurement, reported apart from correctness)

`/home/user/nm-logs/slice2/timeS.sh TAG PASSES VARIANTS PROG...` and `analyzeS.py LOG`.
Put the head's `js-inproc` and `wasm-jit-runner` in `variants/pr2/` and a clean base
build's in a fresh `variants/base3a3e6b6/` (or reuse `variants/head` after checking its
hash against a base rebuild); at least 6 passes; the 15 programs of the 1b set plus the
`K*` set; the matrix runs alone on the host. First extend `analyzeS.py` (outside the
repository, kept with the evidence) to print, per pass, `best(Priv) / best(Pub)`, the
median and range of those ratios, a verdict line, and to exit non-zero when the median is
above a threshold given on the command line; show it red on a synthetic log.

- **PR 2's threshold is 1.50.** Above it, **stop and return to the user** with the table.
  The prototype's 1.37 (range 1.34 to 1.49) is the expectation, not a gate.
- 1.25 is not asked of PR 2.

Report: the 15 programs on both builds, Priv/Pub and PrivSum/PubSum with ranges, build
identities, and the census above.

## PR 2: description

"Stack: 2/3, depends on #T. Part of #53." Then:

- production lines and test lines apart (`git diff --numstat` against the parent branch,
  split by the file lists of this plan), and the spec's figure (240 to 320) beside them;
- **ABI:** `NightAotAbiVersion` 14 to 15 (a new region-shape constant, a helper
  parameter); what refuses a mismatched pair;
- **Refs #102, in part:** the site rows and the generation word are now emptied at the
  start of marking from the root-tracing hook, so they no longer depend on the slice
  callback. The fill rules of the named add-transition rows and the purge of the other
  caches are unchanged and stay with #102. (No closing keyword: the issue stays open.)
- Refs #103 (the snapshot tool's helper type check is not added here);
- the user's recorded exception to the single-owner rule for the class-word rule (spec 7);
- the fixtures, the mutants with their killers, and every survivor with its reason;
- the outcomes of Step 0, including whether the test-only switch exists and what it cost;
- that the census run is not made under `--pipeline baseline` and `--mir-stress` (D2);
- the files of Task 6 that were extended;
- verification totals per line; the snapshot flow's program and output;
- under a heading "Measurement": census counts per program, Priv/Pub against 1.50, and
  that 1.25 is PR 3's target.

---

# Part 3: the presence check from the define's row (PR 3, 4 tasks)

**Preconditions.** PR 2's head is reviewed and its two stop conditions did not fire.
**D1 is decided by the user** (Task 2 cannot start without it; Tasks 1's fixtures do not
depend on it). Worktree `private-check-row` from the head of `private-define-inline`.

**Out of scope for PR 3** (spec 6, 10): `ThrowHasNot` and `OnlyCheckRhs` checks (no arm,
not counted); a `guard.private_absent` op; any MIR text change (the dumps must not
differ); private reads and writes; baseline.

## Task 1: red

**Goal.** The fixtures of spec 8.3 with their bounds, and the test-only shell functions
for the hook.

**Files.**

- `shell/nightshell.cpp`, inside the `NIGHT_TEST_HOOKS` block (`:121-234`) and
  `DefineGlobals` (`:236-246`): one global, `nightTestPrivateHook(mode)`, with modes
  `"refuse"` (installs a hook that throws its own error and returns false), `"null"`,
  `"default"` (restores the engine's default callback) through
  `JS::SetHostEnsureCanAddPrivateElementHook` (engine `include/js/Context.h:99-100`), and
  `"state"`, which returns whether the word the runtime published reads the recorded
  default (for Task 2; until then it throws "not implemented", which is its red).
- `scripts/tests/test_no_test_hooks.py:38-39` (`GLOBALS`, `NATIVES`) and the hooks probe of
  `scripts/run-night-tests.sh:47`: the new global joins both lists.
- New night files, `tests/jit-test/night/`:

| File | Spec 8.3 | Sequence and bound |
|---|---|---|
| `private-check-key.js` | key compare with the other key present | A and B from one class-returning function, `#x` over a return override: `new A(o1); new A(o2); new B(o1); new A(o2)` must throw `TypeError`. `--site js.rt.checkprivatefield:throwhas=4:3..3`, one `--allow-exit` |
| `private-check-shape.js` | shape compare on a paired check | `class S extends B { #x = 0; static set(o) { o.#x = 5 } }`: W constructions over fresh objects, construct over `o`, set 5, construct over `o` again: `TypeError` and `#x` still 5. One `--allow-exit`; bound from the sequence |
| `private-check-stop.js` | execution stops at the failed check | `class T extends B { #x = f(); y = g() }`, a log: on the second construction over one object `f` has run, `TypeError`, `g` has not; same in the interpreter lane; its site's bound |
| `private-check-in.js` | `#x in o` unchanged | results only; no `throwhas` record may come from an `OnlyCheckRhs` check |
| `private-check-hook.js` | the hook rule | warm (a demonstrated hit by its bound); `nightTestPrivateHook("refuse")`, construct a class whose later field logs: the hook's own error, the later field has not run; `"default"`: hits resume; `"null"`: results as the interpreter, every check a slow call. One `--allow-exit` for the refusal |

- Rust, in the `translate.rs` test module (`lower_mir_into`, `:6281`): **an unpaired
  check has no arm**: parsed MIR in which a `ThrowHas` check's success block does not end
  in a hidden define lowers to the helper call with no row load, and (with the census on)
  its record. A second case: a paired check and its define use the same site index,
  whichever is lowered first.

**Red.** AOT default and `--pipeline mir`: each new file with a bound fails with
`census: FAIL rule 5: no site has record js.rt.checkprivatefield:throwhas` (the check
makes no record before Task 3); `--allow-exit SID:PC` values are read from this red run
(the helper's throw is the same exit before and after). `private-check-hook.js` also
fails in every lane until the shell function exists in the build; after it exists, its
results pass in the interpreter lane already (the helper runs the hook). The Rust test's
second case fails: the check has no site index. Right reasons: no record, no pairing.

**Commit.** `test: red fixtures and shell hook switch for the presence check arm`.

## Task 2: the hook rule (waits for D1)

**Goal.** Compiled code can read the engine's hook word and the engine's default callback
without an engine offset in the compiler; the ABI version moves (spec 6.2).

**As the spec has it.** Two words in `NightContextState` directly after `propIcBase`
(`runtime/NightContext.h:50-56`), at offsets 4 and 8, each with a region-shape constant
(`runtime/NightRegionShape.h`) and a `static_assert` beside the existing one
(`runtime/NightInlineHeap.cpp:98-99`); written in `NightNewContext`
(`runtime/NightHooks.cpp:71-82`): the address of the value inside
`cx->runtime()->canAddPrivateElement` (engine `include-private/vm/Runtime.h:477`) and the
address of `DefaultHostEnsureCanAddPrivateElementCallback`, declared `extern` in the
runtime; `NightAotAbiVersion` 15 to **16**.

**What D1 changes.** The spec's arm loads the two words "from the state compiled code
already reaches through its context". No compiled code does that today (D1). The decision
needed is where the words live; this task is written for either answer and its size is the
same within about 10 lines:

- *(a) the host-constant block* (recommended in D1): two new `host...Off` entries in
  `NIGHT_REGION_SHAPE` (`runtime/NightRegionShape.h:79-94` is the block), written where
  the block's other words are written at environment install
  (`runtime/NightRuntime.cpp:1787-1795` begins that code), read by the arm at an absolute
  address like the generation word. No engine offset in the compiler; three loads.
- *(b) the context state*, as the spec words it: the compiler gains the engine offset of
  the state pointer in `JSContext` (asserted by the runtime as 140 or 144 by engine
  version, `runtime/NightInlineHeap.cpp:91-97`) and the arm makes four loads.

**Red test first.** `private-check-hook.js` opens with
`assertEq(nightTestPrivateHook("state"), true)`, repeats it as `false` after `"refuse"`
and `true` after `"default"`: the "C++-level check that the published address reads the
default after install" of spec 9. Red: the mode throws "not implemented". For (a) or (b)
alike, a `static_assert` per new offset is the build-level check; show one red by moving a
member (a mutant).

**Green check.** Rebuild `B`; the `"state"` assertions pass in both lanes;
`python3 scripts/test-layout-table.py "$B"` still 106; a version-mismatched pair is
refused (`tests/runtime/layout_table_test.cpp:1390`); the four night tiers keep Task 1's
red set otherwise. If the engine's default callback does not link by name, stop: the rule
returns to the user (spec 6.2).

**Kills.** Recording the default by reading the word at install instead of by name: a
variant of `private-check-hook.js` cannot install a hook before the tier is set up, so
this is covered by review and listed as such. A wrong offset: the `static_assert`.

**Commits.** `test: the published hook word reads the engine's default` (red, the
`"state"` assertions), then
`feat: publish the private-element hook word and the engine's default; NightAotAbiVersion 16`.

## Task 3: pairing and the check arm

**Goal.** A paired `ThrowHas` check answers `false` from its define's row; every
`ThrowHas` lowering counts its helper call (spec 6.1).

**Files.** `compiler/src/wasm/mir/lower/inst_runtime.rs:304-307` (the check's arm of the
match; the call is the shared `js_call` at `:314`,
`compiler/src/wasm/mir/lower/calls.rs:150-166`). New, in
`compiler/src/wasm/mir/lower/props.rs` beside `private_define_inline`:

- `paired_define(check_inst) -> Option<mir::Inst>`: both success edges of the check lead
  to one block whose terminator is an `InitElem` with `INIT_ATTR_HIDDEN` on the same
  receiver and key values;
- the arm, for `cond == 0` with a pair: tags (object, symbol); the hook rule (load the
  hook word's address, the word, the recorded default; unequal is a miss);
  `row.old == shape(obj)` and `row.key == key` on `private_define_row(define)`; then
  `self.edge(inst, 0, &[boxed false])`. It writes nothing. On a miss, and for an unpaired
  `ThrowHas`: `self.slow_census(inst)`, then today's call. `cond` 1 and 2 are untouched.

**Red tests.** Task 1's.

**Green checks.** The Rust test (both cases). AOT default and `--pipeline mir`: all five
files pass with their bounds; `census-checked K files` grows by the files with a bound.
The other tiers: totals unchanged. `--dump-mir` of the fixtures is byte-equal to PR 2's
head (no MIR change): diff them.

**Kills (shown now).**

| Mutant | Killed by |
|---|---|
| key compare dropped | `private-check-key.js`: no `TypeError` on `new A(o2)` |
| shape compare dropped | `private-check-shape.js`: no `TypeError`, `#x` reset to 0 |
| hook rule dropped | `private-check-hook.js`: the refusing hook is skipped |
| pairing returns another define's row | results stay correct by design; only a slow-call bound may change: shown and reported as such |
| the arm also taken for `cond != 0` | `private-check-in.js` or an existing `ThrowHasNot` fixture; else the Rust test gains the case |
| unpaired `ThrowHas` not counted | the Rust test's census case |

**Commit.** `feat: answer a paired ThrowHas check from its define's row`.

## Task 4: mutants, verification, measurement

Mutants: any of Task 3's table not yet shown; report per mutant as in PR 2.

Verification: the eight lines of PR 2's Task 7, with these differences: Rust totals plus
the one new test; `layout-table: 106 passed`; night tests N = PR 2's N plus 5; the
no-change gates read **empty** for both facts and MIR text (spec 8.5); the snapshot flow is
run again (the ABI version moved).

Census of the timed programs: PR 2's rules, plus for every program each check site as
`--site js.rt.checkprivatefield:throwhas=14100000:1..141000` (two sites for the 2N
programs, one for Lpriv and P5priv; PrivSum's `ThrowHasNot` reads are a different record
and are not counted). More than 1% slow on any site stops the work and goes to the user.

Timing: the same harness, variants base, PR 2's head and this head. **The threshold is
1.25, the parent spec's gate**: the median over passes of per-pass
`best(Priv) / best(Pub)`. Above it the PR is not reported ready: return to the user with
the table (the spec calls 1.25 a target pending measurement; 1.05 to 1.12 is its guess).

### PR 3: description

"Stack: 3/3, depends on #2. Part of #53." Production and test lines apart, against the
spec's 70 to 100; **ABI:** 15 to 16 and why (two words compiled code reads, no helper
signature change); the hook rule as decided, with D1's outcome; that MIR text and facts
are unchanged; fixtures, mutants, survivors; verification totals; under "Measurement":
the census and Priv/Pub against 1.25, with PrivSum/PubSum for the read-side follow-up.
No closing keyword next to #53: reads and writes remain (spec 10).

---

## Estimates

Lines are this plan's estimates from the anchors above and the prototype
(`scratch-variants.diff`: 46 lowering, 40 helper, 27 populate lines).

| PR | Task | Production lines | Test and tooling lines |
|---|---|---|---|
| T | T1 checker | 0 | 75 tool, 80 tests |
| T | T2 record, runner | 10 compiler | 30 runner, 45 tests |
| 2 | 1 red | 0 (an 8-line stub) | 15 to 18 night files, about 600; Rust 30 |
| 2 | 2 signature | 22 | Rust 15 |
| 2 | 3 row, bump, allocator, case 1 | 85 to 100 | Rust 45 |
| 2 | 4 collector rules, populate | 90 to 105 (plus about 30 of test-only code if the switch is built) | C++ 30 |
| 2 | 5 hint, case 2 | 85 to 100 | Rust 110 |
| 2 | 6 mutants, fixtures | 0 | about 60 in existing files |
| 2 | 7 verification | 0 | evidence only |
| 3 | 1 red | 0 | 5 night files, about 200; shell functions 30; Rust 45 |
| 3 | 2 hook rule | 25 to 35 | in the hook fixture |
| 3 | 3 pairing, arm | 45 to 60 | 0 |
| 3 | 4 verification | 0 | evidence only |

Totals: PR T about 10 + 230 (spec: about 10 + 170; the difference is the runner's tests,
inside 2x); PR 2 about 280 to 330 (spec 240 to 320); PR 3 about 70 to 95 (spec 70 to 100).
Task counts are the spec's: 2, 7, 4.

## Deviations and open points

None is adopted silently. "Decision needed" names who decides.

- **D1. PR 3's hook words cannot be read "through the context state compiled code already
  reaches" (spec 6.2): no compiled code reaches that state today.** Read: the compiler has
  no constant for the state pointer's offset in `JSContext` (its only two `JSContext`
  offsets are the zone and the realm, `compiler/src/wasm/mir/abi.rs:268-269`; a grep of
  `compiler/src`, `snapshot/src` and `guest` for the state offset finds nothing), and the
  property-cache base is not loaded from the state but patched in as an absolute address
  (`compiler/src/wasm/mir/lower/props.rs:12-16`; its comment records that the
  context-relative form was a prototype that cost 2 to 5%). The runtime still asserts the
  offsets (`runtime/NightInlineHeap.cpp:91-99`). So the spec's arm needs either one more
  engine offset in the compiler and a fourth load, against the rule's own words "no engine
  offset is baked into compiled code", or another home for the two words. The
  host-constant block (`runtime/NightRegionShape.h:79-94`) is how compiled code reads
  runtime-published words today and needs neither. **Decision needed: the user** (the
  rule of 6.2 is the user's; the spec's ABI bump and its proof are unaffected either
  way). Blocks PR 3 Task 2 only.
- **D2. The census run is skipped under `--mir-stress` as well as under
  `--pipeline baseline`.** Spec 8.1 item 4 skips baseline only and leaves stress as "not
  known". Run: the repository's own census fixture fails its bound under
  `--pipeline mir --mir-stress 3` (an exit taken, the stamp block not entered). Every
  bound of this work would fail there. Proposed in Task T2; **decision: the reviewers of
  PR T**, reported to the user in its description.
- **D3. "A collection inside the fill" has no JavaScript route as probed, and the
  pre-approved switch is not as small as the spec assumes.** The flag does not reach the
  runtime; building the switch needs a second runtime library target. Step 0.3 and 0.4
  bound the attempt and say when it returns to the user.
- **D4. `"Prepare"` was not reachable with `startgc`.** Spec 8.2's teardown row asks for a
  collection left in its prepare phase; `startgc(1)` leaves `"Mark"`. The fixture uses
  `"Mark"`; it claims no mutant either way, and the spec already calls it weak. The
  prepare-phase argument of spec 5.7 stays covered by review only.
- **D5. `AGENTS.md` links no gates document.** The task brief and org.md ("Hosted CI cost
  during PR review") expect one. Nothing here dispatches hosted CI by hand.
- **D6. The record of a hidden define drops `.ranges`.** Spec 8.1 item 1 gives the record
  as `js.rt.initelem:hidden`; the op's mnemonic is `js.rt.initelem.ranges` when its RANGES
  duty is set (`compiler/src/mir/print.rs:421`). One record for both, so that `--site`
  arguments match every hidden define. A clarification, decided at PR T's review.
- **D7. PR T's test lines are about 230 against the spec's "about 170".** The runner's
  cases (lane configuration, the two skipped tiers, a failing census run) account for it.
- **D8. The checker joins slow-call lines only when a `--slow` or `--site` rule is
  given.** Otherwise the commit between T1 and T2, and any old log, would fail on lines
  without a block. Fail-closed where a rule reads them.
- **D9. The fill predicate gets a header of its own** (`runtime/NightSiteRows.h`); the
  spec says "an engine-free runtime header" without naming one.
- **Open: where the hint's text goes in the op's line** (`, entry L<K>, <i>` here). The
  spec fixes only that it is printed and parsed.
- **Open: spec and plan commits.** They are on `slice-2`; which PR carries them is the
  coordinating session's call.

## Not verified by this plan

- No cargo command and no build was run: every Rust and C++ statement is from reading.
  Base test totals are 1b's records at its head, to be re-recorded in each part's first
  step.
- The fixtures were not run; counts in the tables are derivations. Fixtures the spec
  marks *not run* stay so until Task 1 of each part, and the ones that may not exist
  (`-mask-ranges`, `-foreign-key`, `-word-range`, `-gc-infill`) are named with their
  fallbacks.
- The object-literal fixed-slot count (Step 0.6) is a prediction from memory of the
  engine's allocation kinds; no engine source was opened for it.
- Whether an initializer function is inlined into its constructor at the MIR level, and so
  whether a fixture's "one site" is one executing site among several lowered copies, was
  not traced; `--site` counts executing sites only, and Step 0.8 checks the join.
- The `ff:` sources the spec cites were not opened; of the engine headers, only
  `include/js/Context.h:88-101`, `include/js/HeapAPI.h:460`, `include/js/GCAPI.h:1022`
  and `include-private/vm/Runtime.h:477` were.
- That `DefaultHostEnsureCanAddPrivateElementCallback` links by name is the spec's `nm`
  result, not repeated.
- The timing harness's extension (`analyzeS.py`) is described, not written.
- Lines of `runtime/NightRuntime.cpp` cited from the spec only (the named rows' fills of
  #102, the nursery flag) were not opened beyond `:4004-4012`.
