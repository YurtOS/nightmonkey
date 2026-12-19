# Fast private-field define on the constructor path (slices 2 and 3 of #53): Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task by task.
> Read `AGENTS.md` and `/home/user/yurtos-rules/org.md` first (`docs/agents/org.md` in this
> repository is a stale copy, #101). Each part below is one PR, in its own worktree and branch.

Revision 4 (2026-12-16), after Codex's and Astra's round-2 reviews of `40dd55c` (both
"changes required", no design finding; Review log, "Round 2, continued"). Revision 3
(`40dd55c`) followed Claude's round-2 review of `6234af6` ("changes required", three minor
findings and nits, no design finding). Revision 2 followed round 1 on `2368623` (Claude,
Codex, Astra: all "changes required", none with a design objection). The "Review log" at
the end lists every finding and what was done with it.

**Goal.** Three PRs, in this order:

- **PR T** (census tooling, 2 tasks): a committed test can assert that one given lowered
  site took an inline arm. No behaviour of compiled code changes.
- **PR 2** (inline private define, 7 tasks): the lowering of the hidden `js.rt.initelem`
  tries the site's own cache row inline and calls today's helper on a miss; the helper fills
  the row.
- **PR 3** (presence check from the row, 4 tasks): a `CheckPrivateField ThrowHas` is
  answered `false` from its define's row.

**Spec:** `docs/superpowers/specs/2026-12-15-private-define-fast-path-design.md`, revision 4,
**approved by the user at `6748e27`** (Gate 1 again, after review). Later commits on
`slice-2` record in the spec two user decisions (its section 12, items 12 and 13; here D1
and D3) and one coordinator default (item 14; here D10). "Spec N" below is its section N. Issue:
YurtOS/nightmonkey#53.

**Base:** `yurt` at `3a3e6b6`. Every `file:line` below was opened in the worktree
`/home/user/nightmonkey/.worktrees/slice-2` at `2368623`, whose only difference from
`3a3e6b6` is the spec and this plan (`git diff --stat 3a3e6b6 HEAD`: two files under
`docs/`). Where a line is known only from the spec it is cited as "spec N", not by number.
Recheck every anchor if `yurt` has moved when a part starts.

**Tech stack:** Rust (`compiler/`), C++ (`runtime/`, `shell/`), Python and bash
(`tools/`, `scripts/`), night tests (`tests/jit-test/night/`). **Two ABI bumps:**
`NightAotAbiVersion` 14 to 15 in PR 2 Task 2 and 15 to 16 in PR 3 Task 2
(`runtime/NightRegistration.h:33`), each in the commit that makes the ABI-visible change.

## What was read and what was run for this plan

Nothing was built and no cargo command was run. Statements are **read** (in the tree above)
unless marked **run** (2026-12-15, on the old `/home/user/nm-engine/build-p1b`, then taken
for a build of `3a3e6b6`; scripts kept in `/home/user/nm-logs/slice2/plan-step0/`), **from
the spec**, or **predicted**. That old directory's provenance did not hold (Global
constraints, "Engine builds and their provenance"; it was deleted and remade on
2026-12-16), so the **run** results below served planning only:
none is evidence, and each one a task relies on is re-observed on a remade build where
the task says so (0.2 for the collector functions).

| Question | Result |
|---|---|
| Does the shell have `startgc`, `gcslice`, `gcstate`, `gcparam`? | **Yes** (run), and `finishgc`, `abortgc`; no `gczeal` (`typeof` probe, both lanes) |
| Does `startgc` leave a collection in progress? | Run, **with 20,000 retained objects** (`gc1.js:1`, `gc2.js:1`): `startgc(1)` leaves `gcstate() == "Mark"` in both lanes; `gcslice(1)` 100,000 times does not finish it; `gcslice(1000)` finishes in 87 to 90 slices; `finishgc()` and `abortgc()` return it to `"NotActive"`. **`"Prepare"` was never observed** |
| Does a lowered heap limit (`gcparam("maxBytes", ...)`) make a first-time define collect? | **No** (run). `maxBytes = gcBytes`: 0 collections in 12 first-time defines, both lanes, two runs each (`gc3.js`); over many defines the script dies with an uncaught `out of memory` (`gc4.js`); with freeable garbage the interpreter lane sees one collection and then 255 out-of-memory errors, the AOT lane dies (`gc5.js`) |
| Do census counts hold under `--mir-stress 3`? | **No, for the one fixture tried** (run). `tests/fixtures/census/ctor.js` with `--pipeline mir --mir-stress 3 --mir-exit-census --block-census`: one exit taken, `publish_layout` entered 0 times where the default and `--pipeline mir` runs read 500 and 0 exits. Under `--pipeline baseline` the census run prints nothing at all |
| Does `NIGHT_TEST_HOOKS` reach the runtime's build? | **No** (read): it is a compile definition of the `js-inproc` target alone (`CMakeLists.txt:381-383`); the runtime is one static library, `night_runtime` (`:266`), that every shell links (`:354-358`) |
| How big is a build directory, and how much disk is free? | Run 2026-12-16 (`du`, `df`): the old `/home/user/nm-engine/build-p1b` was 1.9 GB, of which 1.8 GB its own cargo directory (`CMakeLists.txt:292`); 7.5 GB free on `/home/user`, and 7.5 GB again after the directory was remade in place (coordinating session's record; `df` re-read for this revision) |
| What do the timed programs' stamp blocks look like in an existing census? | Read in the prototype's logs (`/home/user/nm-logs/slice2/census-l1-*.log`): Lpriv has two `ctor.publish` blocks, `sid#48 b11` and `sid#48 b14`, 14,100,000 each; Priv and PrivSum one `publish_layout` block; W3priv one `ctor.publish`; P2 has **no** block with either mnemonic |

Points against the spec or the repository's rules, all in "Deviations and open points":

- **D1 (decided).** The hook words live in the host-constant block. PR 3 Task 2 is written
  for that.
- **D2.** No census run under an active `--mir-stress`.
- **D3 (decided).** No test-only switch, no second runtime library, no "collection inside
  the fill" fixture.
- **D4.** `"Prepare"` is not reachable with `startgc`; two fixtures name it.
- **D5.** `AGENTS.md` links no gates document.
- **D10 to D14.** New in revision 2: where "the published address reads the default" is
  shown (**a coordinator default**, reported to the user, not a user decision), the ABI
  bump's task, the two red steps of Task 5 and the seven-task limit (**for the user**),
  the evidence scripts outside the repository (**a coordinator default**, likewise), the
  allocator's two tests.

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
- **Search before opening, and the Project** (org.md "Workflow", "Track work in GitHub
  Projects"): before each part starts and again before each draft PR is opened, search open
  and closed issues and PRs for that part's terms (named in its Preconditions). Adding the
  three PRs to the area's Project and keeping Status and Priority current is the
  coordinating session's (one editor per Project); each part reports its PR number to it.
- **Red test first.** Each task commits its failing tests, records the red output with the
  reason, then commits the change. Where a test needs a new name to compile, the red commit
  adds a named stub. A red test must fail for the stated reason: a case that passes while
  red, or fails for another reason (a parse error where a lowering error is claimed), is
  rewritten before the change is made.
- **A check that cannot fail is not evidence.** Every verification line below says what it
  prints when the claim is false. Read executed and passed totals, not exit codes.
- **The five tiers.** "The five tiers" below are these invocations of the night runner,
  named A to E:

  ```sh
  NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage scripts/run-night-tests.sh "$BD"                                  # A: AOT, default pipeline
  NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline mir --strict-coverage" scripts/run-night-tests.sh "$BD"                 # B: AOT, MIR
  NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$BD"                                                                  # C: interpreter
  NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline baseline --strict-coverage" scripts/run-night-tests.sh "$BD"            # D: baseline
  NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline mir --mir-stress 3 --strict-coverage" scripts/run-night-tests.sh "$BD"  # E: stress
  ```

  The runner makes a census run in A and B only (Task T2). It makes its `mir-has` and
  `mir-lacks` checks in A, B, D and E alike, always on the **default** pipeline's dump:
  the `--dump-mir` run replaces the lane's options (`scripts/run-night-tests.sh:95-96`).
  So a `mir-has` that cannot hold yet fails a file in four tiers, not two; the expected
  matrices of Part 2 and Part 3 are written with that.
- **Counting.** Night tests: the runner's `night tests: P passed, F failed` line and, from
  PR T on, its census line (Task T2); a tier whose P is below the expected number fails
  whatever its exit status. The runner takes only a build directory and walks all of
  `tests/jit-test` (`scripts/run-night-tests.sh:14`, `:33`), so "the red run of one file"
  is a run of the tier with the file's lines extracted:
  `... scripts/run-night-tests.sh "$BD" 2>&1 | tee tier.log; grep -A30 '^FAIL tests/jit-test/night/<file>' tier.log`.
  jit-tests: the wrapper's own line
  `night: jit: N passing execution results verified` (`scripts/check-test-log.py:35`, run
  by `scripts/run-jit-tests.sh:71`), which already subtracts the code-59 skips
  (`:17-19`); record N, the number of `^TEST-PASS` records and the number of them that
  hold `(code 59,` together, base against head. A `^TEST-PASS` count alone counts a skip
  as a pass. jstests: the `NIGHT-JSTESTS completed=1 passed=... failed=0 timeout=0`
  line and the wrapper's `night: jstests: N passing execution results verified`.
- **Mutants** are made on a committed green head only, never on uncommitted work. Each is
  a patch file kept with the evidence: `git apply m.patch`, build, run, `git apply -R
  m.patch`, then `git status --porcelain` must be empty and `git rev-parse HEAD` unchanged.
  Never `git checkout -- <file>` to undo one. Each mutant is reported with the test that
  failed and its first diagnostic line. A mutant that survives is reported as a survivor
  with the reason, never dropped; the survivors the spec already records are listed per
  task.
- **Every commit passes** `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings`.
- **Cargo:** only with `--workspace`, and with
  `export CARGO_TARGET_DIR=/home/user/nightmonkey/target`.
- **Engine builds and their provenance.** No `CMakeCache.txt` is edited by hand, and a
  build directory serves one source tree for its whole life.
  - `BASE=/home/user/nm-engine/build-p1b` is the base build for base totals, the old side
    of the no-change gates and timing. **It was remade in place on 2026-12-16 and is used
    at that path, unchanged, by all three parts.**
    - *Why it was remade.* The directory of that name that existed until then broke the
      rule above (read 2026-12-16): it was configured for the worktree `pr-1b`, which no
      longer exists, and repointed to `slice-2` by a hand edit of its cache (the diff of
      `/home/user/nm-logs/slice2/CMakeCache.orig.txt` against its cache differed at lines
      272 and 359 only); it then built the prototype's patched `runtime/NightRuntime.cpp`
      (`/home/user/nm-logs/slice2/buildv.sh` runs `sed -i` on that file in `slice-2` and
      builds `js-inproc` there). A provenance record could not see either: the edited
      cache passed its `CMAKE_HOME_DIRECTORY` check. Nothing built in the old directory
      is evidence.
    - *What was done* (by the coordinating session, **not by a worker and not re-run for
      this revision**; its record is `/home/user/nm-logs/slice2/base-rebuild/provenance.txt`,
      with `configure.log` and `build.log` beside it, read for this revision). The user
      authorized deleting `build-p1b`. It was deleted and made again at the same path
      from the base tree `BT=/home/user/nightmonkey/.worktrees/slice-2` at `40dd55c`,
      whose code is identical to `3a3e6b6` (the two commits differ under `docs/` only),
      with the configure and build commands below. Reported by the coordinating session:
      build exit 0; the settings `diff` below empty; 7.5 GB free afterwards. From the
      record: dated 2026-12-16 05:17 UTC; tree `40dd55c96f2c` "(code == 3a3e6b6)";
      `CMAKE_HOME_DIRECTORY` is `BT`; sha256 of `bin/js-inproc`
      `19972d9de68313d810c593bd8d7370c49032e06169f16a28cce3fdfd1f8f2c26` (the record
      also has `bin/js`, `bin/wasm-jit-runner`, `bin/nightmonkey`, `bin/night-layout-test`
      and `bin/inproc-shell.sh`). The record does not hold a `git status --porcelain`
      line; the first re-check below supplies it.

      ```sh
      BT=/home/user/nightmonkey/.worktrees/slice-2
      BASE=/home/user/nm-engine/build-p1b
      cmake -S "$BT" -B "$BASE" -DNIGHT_TEST_HOOKS=ON \
        -DSPIDERMONKEY_DIST=/home/user/nm-engine/rel161-5/spidermonkey \
        -DNIGHT_TOOLCHAIN_ROOT=/home/user/nm-engine/rel161-5/toolchain/clang \
        -DNIGHT_SYSROOT=/home/user/nm-engine/rel161-5/toolchain/sysroot-wasm32-wasi
      cmake --build "$BASE"
      diff <(grep -E '^(NIGHT_|SPIDERMONKEY_DIST)' /home/user/nm-logs/slice2/CMakeCache.orig.txt) <(grep -E '^(NIGHT_|SPIDERMONKEY_DIST)' "$BASE/CMakeCache.txt")
      ```

      (The old directory's settings are the reference for that `diff`: `NIGHT_SYSROOT`,
      `NIGHT_TEST_HOOKS`, `NIGHT_TOOLCHAIN_ROOT` and `SPIDERMONKEY_DIST` at lines 246,
      250, 254 and 263 of the saved cache, every other `NIGHT_` entry at its default.)
    - **Before `BASE`'s first use in each part** (Part T included), the re-check, whose
      three chained checks print nothing and exit 0 when the claim holds (`cmake --build`
      then prints its own output, and its status is read as well):

      ```sh
      git -C "$BT" diff --quiet 3a3e6b6 HEAD -- . ':(exclude)docs' &&   # status 1: code differs, BT is not a base tree
      test -z "$(git -C "$BT" status --porcelain)" &&                  # status 1: uncommitted changes (a left-over prototype patch)
      grep -qx "CMAKE_HOME_DIRECTORY:INTERNAL=$BT" "$BASE/CMakeCache.txt"   # status 1: the directory serves another tree
      cmake --build "$BASE"
      ```

      then a new provenance record for `BASE` (with `WT` = `BT`), whose five hashes must
      equal those of `base-rebuild/provenance.txt` (the head of `slice-2` has moved since
      by commits under `docs/` only, which the first check shows; a hash that differs
      with unchanged code is a finding: stop and report). If a check fails, or that
      worktree is gone, or `yurt` has moved, the base build is a fresh directory
      (`/home/user/nm-engine/build-base-<sha>`) made with the commands above from a
      detached worktree at the part's base commit, after the disk check of "Disk"; the
      part's log directory records the path.
    - There is no sibling-directory alternative any more (revision 3's option (b), with
      its tighter disk limit, is dropped: the deletion was authorized and done).
  - `BD=/home/user/nm-engine/build-<branch>`, one per PR worktree `WT`, made fresh:

    ```sh
    cmake -S "$WT" -B "$BD" -DNIGHT_TEST_HOOKS=ON \
      -DSPIDERMONKEY_DIST=/home/user/nm-engine/rel161-5/spidermonkey \
      -DNIGHT_TOOLCHAIN_ROOT=/home/user/nm-engine/rel161-5/toolchain/clang \
      -DNIGHT_SYSROOT=/home/user/nm-engine/rel161-5/toolchain/sysroot-wasm32-wasi
    cmake --build "$BD"
    diff <(grep -E '^(NIGHT_|SPIDERMONKEY_DIST)' "$BASE/CMakeCache.txt") <(grep -E '^(NIGHT_|SPIDERMONKEY_DIST)' "$BD/CMakeCache.txt")
    ```

    The `diff` must print nothing (the four values are the remade `BASE`'s; a difference
    in any other `NIGHT_` entry is added as a `-D` and the directory remade). Confirm `"$BD/bin/inproc-shell.sh"` exists (`AGENTS.md`
    "Verification"). Engine test sources: `R=/home/user/nm-engine/rel161-5/testsrc`.
  - **A provenance record** is a file in the part's log directory with: the date; `WT`;
    `git -C "$WT" rev-parse HEAD`; `git -C "$WT" status --porcelain` (must be empty); the
    cache's `CMAKE_HOME_DIRECTORY` (must be `WT`); and `sha256sum` of `bin/js`,
    `bin/js-inproc`, `bin/wasm-jit-runner`, `bin/nightmonkey` and `bin/night-layout-test`.
    **Evidence** is any number quoted in a PR or used for a stop condition. Every evidence
    log names the record it was run under, and an evidence run is made only on a build
    whose last record matches the committed head.
  - **Mutant builds and evidence builds.** A mutant is built in the same `BD`. After its
    patch is reversed the directory is rebuilt and the five hashes must equal the last
    record's; only then may evidence be taken again. If they differ, the directory is
    removed and remade (`rm -rf "$BD"`, the commands above, a new record) before any
    evidence run; an `rm` guard is first on `PATH` in this environment and may refuse the
    command: then ask the coordinating session or the user to authorize that deletion and
    wait (as was done for the old `BASE`; no other deletion command, no `mv` to a "trash"
    directory), or use a fresh directory name, disk permitting. A task's evidence runs are never interleaved with its mutants. That a
    restored rebuild reproduces the hashes has a precedent (spec A.1: "same three
    hashes") and is checked once in each part's first step: record, touch one C++ and one
    Rust source file, rebuild, compare. If the hashes do not reproduce on this machine,
    mutants get a directory of their own (`build-<branch>-mut`), disk permitting, and the
    user is told if it does not permit.
- **Disk.** 7.5 GB free when this revision was written (`df`, 2026-12-16, with the remade
  `BASE` in place); a build directory is about 1.9 GB (measured, table above).
  `df -h /home/user` before each configure and build; keep 3 GB free. So at most two PR
  build directories exist beside `BASE` at a time (3.8 GB): the directory of
  `census-tooling` is removed before the one of `private-check-row` is made, and remade
  if PR T needs it again (removing a directory may need a go-ahead, "Mutant builds and
  evidence builds"). PR 3 Task 4's no-change gate needs the builds of PR 2's head and of
  PR 3's head at the same time; it has a space check of its own. **Not in that budget:
  the shared host cargo directory `/home/user/nightmonkey/target` (6.1 GB) grows with
  each new worktree**, because the workspace crates are rebuilt per source path. Its
  growth was not measured: record `du -sh /home/user/nightmonkey/target` before and
  after the first `cargo test --workspace` in each part's worktree, subtract it from
  what the build directories may use, and if a part cannot keep 3 GB free with the build
  directories it needs beside `BASE`, stop and tell the coordinating session. Delete only
  this work's own build directories; `/home/user/nightmonkey/target` is not this work's
  to delete. A shared `-DNIGHT_CARGO_TARGET_DIR` would
  cut a directory to about 0.1 GB and is **not** used: two source trees would then write
  the same artifact paths (`CMakeLists.txt:292-296`, `:307`, `:317`, `:335`), which is
  the contamination the provenance rule exists to exclude.
- **Shell paths:** `inproc-shell.sh` needs an absolute program path (run: a relative path
  ended with "can't open"). `wasmtime` is not on `PATH` here:
  `export WASMTIME=/home/user/nm-tools/wasmtime-v45.0.0-x86_64-linux/wasmtime` and call
  `"$WASMTIME" run ...`, or use `scripts/snapshot-roundtrip.sh`, which reads `WASMTIME`
  (`:52-54`).
- **Hosted CI budget:** `AGENTS.md` links no gates document (D5). This plan dispatches no
  hosted CI by hand. Review rounds run on the committed, unpushed head. The hosted PR
  checks that every part must expect: the Rust jobs, the layout-table and build-level
  steps, the local regressions, the baseline and stress tiers and the AOT differential
  smoke (`.github/workflows/engine-release.yml:135-173`; the smoke runs when a path under
  `compiler/`, `runtime/`, `shell/` or `tests/jit-test/` changed, `.github/workflows/ci.yml:187`); each has a local counterpart in
  the part's verification.
- **Proportion** (org.md): spec 9 sizes the work at about 10 + 170 lines (PR T), 240 to 320
  production lines (PR 2) and 70 to 100 (PR 3), in 2, 7 and 4 tasks. "Estimates" below has
  this plan's figures. A diff past about 2x its figure stops and goes to the user with
  planned against actual. PR 2 is at org.md's seven-task limit, and its Task 5 has two
  red steps: both are reported **to the user** (D12). Nothing in this revision adds a
  task, and a task that turns out to need splitting goes to the user first.
- **Issue wording.** PR descriptions say "Part of #53" and "Refs #102", "Refs #103". No
  closing keyword stands next to an issue number anywhere.

## Owners (spec 7; one row added for D1)

| Invariant | Owner | PR |
|---|---|---|
| The rules of a census check | `tools/census-check.py`; the runner only passes arguments | T |
| The text of a slow-call record | one function beside `slow_census` (`compiler/src/wasm/mir/lower/props.rs:148`) | T |
| How many build-level tests must run | `EXPECTED` in `scripts/test-build-level.py:21` | T |
| Which site index a hidden define has | `private_define_row`, on `next_prop_cache()` (`compiler/src/wasm/translate.rs:910-912`) | 2 |
| When an inline define may replace the helper | one lowering function, called from `compiler/src/wasm/mir/lower/inst_runtime.rs:56-76` | 2 |
| What a private-define row may hold and when it is written (the predicate's call and the publication) | `NightPopulatePrivateDefine`, called only from `night_runtime_init_elem` | 2 |
| Whether a define is offered to the populate at all: a site index, and a **vouched** store | `night_runtime_init_elem` (the `cacheIdx != UINT32_MAX && vouched` gate, Task 4). A caller-specific input, not a part of the fill rule: the populate never sees an unvouched define | 2 |
| Whether the environment has a generation word, and where it is | the environment's owner, `runtime/NightRuntime.cpp` (`RtEnv`, `InlineGen`, `:176`, `:808-810`), through one new accessor | 2 |
| The fill predicate | one pure function in an engine-free header | 2 |
| Whether a row already holds a define, so that nothing is offered to the populate (**added 2026-12-16, user decision; D15, Task 8**) | `NightPrivateDefineRowHolds`, a pure function in the same header, read off the row by `NightPrivateDefineRowHeld` beside the populate (`runtime/NightInlineCaches.cpp`); the helper only asks, before it samples | 2 |
| Emptying the site rows, moving the generation | `NightInvalidateSiteRows` (split out of `NightPurgeMovableCaches`, `runtime/NightRuntime.cpp:3825-3836`) | 2 |
| "This site's define is entry `i` of K" | the function split out of `ctor_note_private_add` (`compiler/src/wasm/mir/build/ctors.rs:251-276`) | 2 |
| The class word after a private add | two engine-path owners plus the arm's case 2: the user's recorded exception (spec 7, spec 12 item 8) | 2 |
| Where the two hook words are, and what moved for them | `NIGHT_REGION_SHAPE` (`runtime/NightRegionShape.h:79-94`), asserted on both sides | 3 |
| Which define a check is paired with | one lowering function; no soundness role | 3 |
| Order of the host hook and the presence test | `night_runtime_check_private_field` (`runtime/NightRuntime.cpp:6622-6662`); the arm answers only under the rule of spec 6.2 | 3 |

---

# Part T: census tooling (PR T, 2 tasks)

**Preconditions.** Worktree `census-tooling` from `origin/yurt`; confirm the base is
`3a3e6b6` or re-read the anchors. Search open and closed issues and PRs for `census-check`,
`slowcall` and `night-test census` before starting and before opening the draft. **Re-check
`BASE` first** (Global constraints, "Engine builds and their provenance": it was remade
on 2026-12-16; the three checks, the rebuild, a new provenance record with equal hashes). Then
make `BD` and its provenance record: T1's unit tests need no build, but T1's build-level
check and T2's live test do (T2's red needs `BD` rebuilt from its red commit).

**Out of scope for PR T.** Any call of `slow_census` from the hidden define or the check
(PR 2, PR 3); any change to a helper, a row or an ABI constant; the timed programs'
census; a per-block rule for stamp ops (it is an evidence script outside the repository,
PR 2 Task 7).

## Task T1: the checker's `--slow` and `--site` rules

**Goal.** `tools/census-check.py` can state the slow calls of a record as a sum (`--slow`)
and of one lowered site (`--site`), and no longer requires `--op`/`--count` when one of
them is given (spec 8.1 items 2, 3, 5).

**Files.** `tools/census-check.py` (the whole file was read: `check` at `:43-106`, the
mandatory options at `:124-125`); `scripts/tests/test_census_check.py` (`GREEN` at
`:24-46`, the `check` helper at `:53-60`, rule cases `:71-185`);
**`scripts/test-build-level.py:21`** (`EXPECTED = 18`: the two modules it loads have 6 and
12 test methods today, counted; it fails unless exactly that many ran, `:33`).

**The line formats the rules read** (the second is Task T2's):

- counts: `night: census kind 97 id <id> n <n>` (kind 97 is `MIR_SLOW_CENSUS_KIND`,
  `compiler/src/options.rs:161`; the existing `COUNT` pattern, `tools/census-check.py:38`,
  already matches it). Run: a site with no slow call prints no count line, so an absent
  count is 0;
- static: `night: mir slowcall <id> sid#<s> <block> <record>`, where `<record>` is the
  rest of the line (for example `js.rt.initelem:hidden`, or `getprop.data x`; the
  mnemonic is spelled `getprop.data`, `compiler/src/mir/print.rs:487`).

**Red test first.** In `scripts/tests/test_census_check.py`, a new text `SLOW`: the `GREEN`
text plus slow-call static lines and kind-97 counts for two sites of one record in blocks
`b7` and `b8` of `sid#11`, and one site of another record. **Its `night: census sites`
line is the number of its kind-97 count lines**, not 0: the header counts every count line
of a kind other than 98 (`tools/census-check.py:59`, `:77-78`), so a `SLOW` that kept
`GREEN`'s `sites 0` would fail rule 1 before it showed anything. Five new test methods,
each `SLOW` with one edit, each asserting status and the exact `census: FAIL` line:

1. `test_rule_4_slow_sum`: `--slow R=1..3` passes on a sum of 2; fails with
   `rule 4: no site has record R` when no site has it; fails one below MIN and one above
   MAX.
2. `test_rule_5_site_bounds`: `--site R=500:1..1 --site R=500:1..1` passes; **a `--site`
   for a record no site has fails with `rule 5: no site has record R`** (the line PR 2's
   and PR 3's red runs expect); a `--site` whose EXEC is off by one fails; one executing
   site too many and one too few fail; a site whose block never ran is not an executing
   site.
3. `test_slow_records_fail_closed`: a kind-97 count whose id has no static line; a
   slow-call line naming a block with no static block line; a block named by two static
   block lines; two slow-call lines of one record in one block ("the same site counted
   twice"); with a `--slow` or `--site` rule, a slow-call line without a block.
4. `test_rule_5_exchanged_counts_pass`: two executing sites with equal EXEC and exchanged
   slow counts pass (the recorded limit, spec 8.1 item 3).
5. `test_slow_usage`: each case asserts status 2 **and its message**, as `test_usage`
   does (`:164-173`), so none can pass on today's status 2:
   - no rule at all, called with the output path alone (not through the `check` helper,
     which substitutes `--op publish_layout --count 500` for an empty option list, `:58`):
     `at least one of --op, --slow, --site is required`;
   - `--slow R=3`: `expected RECORD=MIN..MAX, found 'R=3'`; `--slow R=3..1`: the same
     message; `--site R=1..2`: `expected RECORD=EXEC:MIN..MAX, found 'R=1..2'`.

**The existing `test_usage` (`:164-173`) is not touched in the red commit.** Its first
two cases expect argparse's `the following arguments are required: --count` and
`... --op`; they become `--op and --count are given together` **in the checker's
implementation commit**, where the messages change, and that commit says so. Edited in
the red commit they would fail there too, as two more entries: the checker still has two
required options (`tools/census-check.py:124-125`), and the build-level gate counts each
failed `subTest` as a failure (`scripts/test-build-level.py:29-35`: `len(result.failures)`,
to which unittest adds one entry per failed subtest).
`scripts/test-build-level.py`: `EXPECTED` 18 to **23**, in this red commit (it counts
test methods, `result.testsRun`).

**The red failure total is counted in cases, not methods.** Each new method runs each of
its cases in a `subTest`, as `test_usage` does, so that every case's own red reason is in
the record; method 4 has one case and no `subTest`. The cases, as listed above: method 1
has 4 (the pass on a sum of 2, no site, one below MIN, one above MAX); method 2 has 6
(the pass, no site of the record, EXEC off by one, one executing site too many, one too
few, the block that never ran); method 3 has 5; method 4 has 1; method 5 has 4 (no rule,
`R=3`, `R=3..1`, `R=1..2`). **20 failure entries in 5 methods**, and every one of the 20
must fail while red: on today's checker each call ends with status 2, where a case
expects 0 or 1, or status 2 with another message than the one asserted. If writing the
tests splits or merges a case, the total changes with it: the red commit's message
states the case count per method, and the red run must show exactly that many failures,
all in the five new methods.

Command: `python3 -m unittest scripts/tests/test_census_check.py -v`; base: `Ran 12
tests`, `OK (skipped=2)` without `NIGHT_TEST_BUILD`.
Red: `Ran 17 tests`, `FAILED (failures=20, skipped=2)`; the twelve old methods pass or
skip, `test_usage` among the passing ones. Each
new case fails because the checker exits 2 where 0 or 1 is expected, or exits 2 with
another message than the one asserted: today a call without `--op` ends with
`the following arguments are required: --op, --count`, and a call with both ends with
`unrecognized arguments: --slow ...` (predicted from argparse, which reports a missing
required option first; the red run records the actual text). That is the right reason:
the rules do not exist. With `BD`: `python3 scripts/test-build-level.py "$BD"` prints
`build-level tests: FAILED: ran 23 of 23, 0 skipped, 20 failed` (23 methods; 20 failed
cases, 19 of them subtests). A run that prints another failure number is not the
intended red: find the case that passed while red, or the old case that failed.

**The change.** In `check` (`:43-106`): keep `(sid, block)` for each static block line
(today only the ops are kept, `:56`); parse slow-call static lines; add kind 97 to the
joined counts. Rule 4 (`--slow`): sum over the sites of the record; fail on no site and on
a sum outside MIN..MAX. Rule 5 (`--site`): fail on no site of the record; the executing
sites of the record (block count above 0) must admit a one-to-one assignment to the
record's arguments (equal numbers; a site fits an argument when its block count is EXEC
and its slow count is in MIN..MAX); a small augmenting-path matching, since two arguments
can overlap. Slow-call lines are joined only when a rule 4 or 5 argument is given, so the
tool keeps reading output of a compiler without the block (the commit between T1 and T2;
D8). `--op` and `--count` become optional together; at least one rule is required. Update
the docstring's usage and rules. In this commit, and only here, the first two cases of
the existing `test_usage` take the new message `--op and --count are given together`
(a test edit in the implementation commit, because the message it pins changes there).

**Green check.** `python3 -m unittest scripts/tests/test_census_check.py -v`: `Ran 17
tests`, `OK (skipped=2)`. `python3 scripts/test-build-level.py "$BD"`:
`build-level tests: ok: ran 23 of 23, 0 skipped, 0 failed`. That the old rules are
unchanged is what `test_green_census_passes` (`:71-75`) and the live
`test_a_constructor_that_never_exits` (`:198-203`) show by passing unedited
(`test_usage` is the one existing method this commit edits, in two messages).

**The count can fail** (shown once, then reverted): with one new test method deleted,
`test-build-level.py` prints `FAILED: ran 22 of 23, 0 skipped, 0 failed`, status 1; with
`EXPECTED` left at 18 it prints `FAILED: ran 23 of 18, 0 skipped, 0 failed`.

**Mutants (shown red, then reverted).** Rule 4 without the "no site" failure (case 1);
rule 4 with `<=` widened by one at each end (case 1); rule 5 without the "no site" failure
(case 2); rule 5 matching by count of sites only (case 2, off-by-one EXEC); rule 5 without
the executing-site filter (case 2); the fail-closed joins removed one at a time (case 3).

**Commits.** `test: census-check cases for slow-call sums and per-site bounds` (red), then
`feat: census-check --slow and --site rules` (with the two `test_usage` messages).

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
  directive cases start at `:105`. This module is not one of `test-build-level.py`'s two
  (`scripts/test-build-level.py:20`); it runs under `unittest discover`.
- `scripts/tests/test_census_check.py`: `LiveCensusTests` (`:187-210`);
  `scripts/test-build-level.py:21`.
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

**Red tests first.** (`slow_record` is called by `slow_census` from the red commit on,
so the stub is not dead code and needs no attribute.)

1. Rust, in `compiler/src/wasm/mir/lower/props.rs` (a test module, new; the file has
   none): `slow_record` of a hidden `InitElem` with and without the RANGES duty, of an
   `InitElem` with `INIT_ATTR_ENUMERATE`, of `CheckPrivateField(0, 3)` and
   `CheckPrivateField(1, 5)`, and of a `GetPropData`. The red commit adds `slow_record` as
   a stub that returns what line `:160-164` prints today.
   Command: `cargo test --workspace --locked slow_record`. Red: **three** assertions fail:
   hidden (`left: "js.rt.initelem"`, `right: "js.rt.initelem:hidden"`), hidden with RANGES
   (`left: "js.rt.initelem.ranges"`) and `throwhas`; the other three pass. Right reason:
   the kind is not printed.
2. `scripts/tests/test_run_night_tests.py`: `setUp` also copies `tools/census-check.py`
   into the temporary root; a fake shell that logs its argv and `NIGHT_OPTIONS` and prints
   a recorded census (the `SLOW` text of Task T1) when `NIGHT_OPTIONS` contains
   `--block-census`. Cases:
   - a file whose bound holds passes, and the runner prints
     `night tests: census-checked 1 files, 1 passed`;
   - **a file whose bound is violated fails** with the checker's `census: FAIL` line under
     the runner's `FAIL` line, and the runner prints `census-checked 1 files, 0 passed`;
   - the census run's `NIGHT_OPTIONS` is the lane's own value with the two options
     appended, **and its argv has the file's `--setpref` arguments** (both from the log);
   - **a file whose `mir-has` fails still gets its census run**: both `FAIL` lines are
     printed and the file counts once as failed;
   - no census run in the interpreter lane, under `--pipeline baseline`, or under
     `--mir-stress 3` (D2), and the runner then prints `census-checked 0 files, 0 passed`;
     **under `--mir-stress 0` the census run is made** (0 is "off",
     `compiler/src/options.rs:225-228`);
   - a census run whose shell fails fails the file.

   Command: `python3 -m unittest scripts/tests/test_run_night_tests.py -v`.
   Red: every new case fails with the runner's status 2 and
   `unknown night-test directive in ...: // |night-test| census=...`
   (`scripts/run-night-tests.sh:85`). Right reason: the directive is unknown.
3. `LiveCensusTests` (needs `NIGHT_TEST_BUILD`), one new method on **a third fixture,
   `tests/fixtures/census/slow.js`** (new). Neither existing fixture can carry it:
   `slow_census` is called only for `getprop.data`, `setprop.data`, the split primitive
   ops, `getelem.data` and `setelem.data` (`compiler/src/wasm/mir/lower/props.rs:82`,
   `:224`; `calls.rs:133`; `inst_access.rs:143`, `:225`), and the constructor of
   `ctor.js` lowers to `guard.*`, `init_field`, `publish_layout` and `return` only
   (`scripts/tests/test_census_check.py:24-46`), the one script of that program that
   ran (`:6`). `exits.js` was not shown by reading to have such a site either (its read
   `new P(i).x` need not lower to `getprop.data`), so it is not used.
   - **The fixture**: one function compiled by the MIR pipeline whose body has one
     by-name read, `function get(o) { return o.censusSlowX; }`, called from a loop over receivers
     of k different shapes (k = 4: object literals whose properties before `censusSlowX` differ),
     E times in all (E = 400, the shapes in turn), with the sum of the results asserted.
     The property's name is the fixture's own, chosen so that no slow-call line of
     another compiled script can carry the record (`censusSlowX` occurs nowhere in the
     repository at `364cfb0`, by `grep`).
     The read is to lower to `getprop.data censusSlowX` (`compiler/src/wasm/mir/build/elems.rs:234-256`:
     a by-name read whose name no known getter has), whose slow call runs when the
     site's ways and the shared probe both miss (`props.rs:63-91`); the helper then
     fills the ways, so the count is one per shape first seen, **predicted k, not run**.
     The header comment states the sequence and that derivation.
     The fixture's top-level script has no by-name read of its own (object literals,
     calls and arithmetic only), so `get`'s is the program's one `getprop.data censusSlowX`.
     The loop takes no exit: rule 2 fails on any taken exit without `--allow-exit`, and
     an exit taken here is fixed in the fixture, not allowed in the rule.
   - **E and S are established without the field under test.** The red build's
     slow-call line has no block: it is `night: mir slowcall <id> sid#<s> getprop.data censusSlowX`
     (`compiler/src/wasm/mir/lower/props.rs:148-170`), and the block census numbers its
     records separately (`night: mir block <id> sid#<s> <b> <ops>`,
     `compiler/src/wasm/mir/lower/flow.rs:67-85`). So the red output cannot say which
     kind-98 count belongs to the slow call, and E is not read from that join:
     - **E = 400 by construction** (the fixture's 400 calls of `get`), cross-checked in
       the red output through the block census alone, which this task does not change:
       the census must have **exactly one** `night: mir block` line of script `sid#<s>`
       (the script of the slow-call line) whose ops include `getprop.data`, and that
       block's kind-98 count must be 400. Another count, or two such blocks, means the
       fixture is not what its header says (a warm-up before compilation, an inlined
       copy): fix the fixture or the header, do not pin the number found.
     - **S selects the fixture**: the census must have exactly one slow-call line with
       the record `getprop.data censusSlowX`, and the kind-97 count of its id is S. **S must be
       above 0 and below E**; if S differs from the derivation (k), the header explains
       it or the fixture is wrong. S, unlike E, is read from the red run and written
       into the test (the existing live test pins 500 the same way, `:201-203`): the
       kind-97 join is by the slow call's own id and exists in the red build.
   - **The method's assertions**, in this order, with no `subTest` (one method, one
     failure entry):
     1. `--site "getprop.data censusSlowX=400:S..S"` passes (status 0);
     2. the same rule with `401` fails, and so does the same rule with `S + 1..S + 1`.
        Together with 1 this shows, live, that the block join and the kind-97 count are
        read;
     3. `--slow js.rt.no.such.record=0..0` fails with exactly the one line
        `rule 4: no site has record js.rt.no.such.record` and no "without a block" line.
   - **Red and green of these assertions.** In red the method fails at assertion 1, and
     **the red record must show the checker's missing-block diagnostic** for the
     `getprop.data censusSlowX` slow-call line (T1 case 3, "with a `--slow` or `--site` rule, a
     slow-call line without a block") as the reason: a red that fails with "no site has
     record", or with a count mismatch, is the wrong reason and the fixture or the test
     is rewritten. Assertions 2 and 3 are **green-only**: on the red build each would
     "fail" with missing-block lines, which is not its reason, and assertion 3's exact
     one-line form cannot hold there at all (the red output carries missing-block
     diagnostics beside it). They are checked on the green build, where the join exists:
     the joined counts (400 and S) are verified there, and assertion 3's single line.

   **Fallback for "no executing site".** If the red run's census has no slow-call line
   with the record `getprop.data censusSlowX` (the read was lowered another way), or the kind-97
   count of its id is 0, or the cross-check of E fails and the fixture's form is the cause,
   change the fixture, not the rule, in this order, each with the same derivation, the
   same cross-check and the same two failing variants: a by-name store on the k shapes
   (`setprop.data censusSlowX`, `props.rs:224`: a miss of the way and of the transition replay),
   then an indexed read `o[i]` on a receiver that is not a dense array (`getelem.data`,
   `inst_access.rs:143`).
   At most one hour for the three forms. If none gives an executing site with a count
   above 0, **stop and report to the coordinating session** with the three census
   outputs: the live positive rule is then not shown, and it is not replaced by a
   `--slow REC=0..0` pass on a record that never ran (that shows only that the static
   line parses, which `SLOW` already shows).

   `scripts/test-build-level.py`: `EXPECTED` 23 to **24**, in this red commit.
   Red (on `BD` rebuilt from the red commit): the checker reports every slow-call line as
   lacking its block (run on `ctor.js`: that census has 124 slow-call lines; `slow.js`
   has at least the read's), so the method fails at its first assertion with that
   diagnostic; `test-build-level.py` prints `FAILED: ran 24 of 24, 0 skipped, 1 failed`
   (one method, no subtest). Before the red commit, the cross-check of E and the
   selection by S above are made by hand on the red build's census of `slow.js` and
   recorded with the red output.

**The change.** `slow_record` and the block in the line (about 10 compiler lines). In the
runner: collect `census=` lines (`:78-87`). Inside the branch of a passing plain run
(`:93-94`), **independently of the `mir-has` and `mir-lacks` checks**, when the lane is not
the interpreter's and `NIGHT_OPTIONS` names neither `--pipeline baseline` nor a
`--mir-stress` value above 0: run the file once more, **with the same `${args[@]}` the
plain run got** (the `--setpref` arguments, `:93`, `:96`), under
`NIGHT_OPTIONS="${NIGHT_OPTIONS:-} --mir-exit-census --block-census"`, write the output to
a temporary file and run
`python3 "$here/tools/census-check.py" <arguments, split on spaces> "$file"`; a non-zero
status of either fails the file and prints the checker's output. Print
`night tests: census-checked K files, P passed` (K the files a census run was made for, P
those whose run and check both passed) on its own line before the existing summary line,
which stays byte-for-byte (`:132`, `:134`). Update the directive comment (`:61-68`).

**Green check.** The three commands above. Then, with `BD` rebuilt from the green commit
and a new provenance record:
`NIGHT_TEST_BUILD="$BD" python3 -m unittest scripts/tests/test_census_check.py -v`
(`Ran 18 tests`, `OK`, no skip; the live method's three assertions all hold, so the
joined counts 400 and S are verified here), and `python3 scripts/test-build-level.py "$BD"`:
`build-level tests: ok: ran 24 of 24, 0 skipped, 0 failed` (hosted CI runs it and fails
on a skip, `.github/workflows/engine-release.yml:139-144`).

**Mutants.** Runner ignores the checker's status (the violated-bound case); runner replaces
`NIGHT_OPTIONS` instead of appending (the logging case); runner drops `${args[@]}` from
the census run (the argv case); runner skips on any `--mir-stress` (the zero case); the
suffix dropped for one op (Rust case 1); the block dropped from the line (live case 3).

**Commits.** `test: slow-call record text and the census= night-test directive` (red),
then `feat: slow-call lines name their block and kind; census= directive`.

## PR T: verification, description

Verification (`AGENTS.md` "Verification"; base totals are recorded first, in the same
session, on `BASE` under its provenance record; head totals on `BD` under its own):

1. `cargo fmt --all -- --check`; `cargo check --workspace --locked`;
   `cargo test --workspace --locked` (every `test result:` line: base totals plus 1 new
   test, 0 failed); `cargo clippy --workspace --all-targets --locked -- -D warnings`.
2. `bash -n scripts/run-night-tests.sh`; `actionlint` if available (no workflow changes
   are planned).
3. `python3 -m unittest discover -s scripts/tests`: the base's result on this machine at
   1b was 234 tests with 22 failures, all in `test_snapshot_roundtrip.py` (an `rm` guard,
   1b plan "Environment trap"). Re-record the base; the head must show the same failures
   and no other, and the new cases in its total.
4. `python3 scripts/test-build-level.py "$BD"`: `ok: ran 24 of 24, 0 skipped, 0 failed`.
   `python3 scripts/test-layout-table.py "$BD"`: `layout-table: 105 passed` (unchanged).
5. Night tests, the five tiers: each prints `night tests: 167 passed, 0 failed` (167
   files under `tests/jit-test` at `3a3e6b6`, counted with `find`; no excludes file exists
   for `ff161`) and `night tests: census-checked 0 files, 0 passed` (no file has the
   directive yet).
6. jit-tests, both lanes, the whole suite (a compiler file changes; `AGENTS.md`
   "Verification" has no scoped form for that):
   `scripts/run-jit-tests.sh "$R" "$BD" -- --format=automation` and its
   `NIGHT_INPROCESS_OFF=1` counterpart, counted as "Counting" says, equal to the base's.
   1b's record at its head was 14297 and 14453 `^TEST-PASS`, 0 unexpected; the verified
   execution totals are re-recorded on `BASE`.
7. `scripts/run-aot-differential.sh smoke "$BD"`: no difference outside
   `tests/aot-differential-allow.txt`, status 0 (hosted: `engine-release.yml:170-173`).

PR description: "Stack: 1/3. Part of #53." Production lines (about 10, compiler),
maintained tooling (the checker's and the runner's logic, about 110) and test lines (about
160) reported apart, against the spec's "about 10 + 170" (D7); the rule list of the
checker; the recorded limit of `--site`; the new `EXPECTED`; the new fixture `slow.js`
with its derivation and the count its red run gave; D2 and D6 as decided at review; what
was not run.

---

# Part 2: the inline private define (PR 2, 7 tasks)

**Amended after approval (2026-12-16, user decision; D15):** PR 2 has an eighth task, added
after Task 7's first measurement: "Task 8", after Task 7 below.

**Preconditions.** PR T's head is reviewed (it need not be merged: this branch is stacked
on it). Worktree `private-define-inline` from the head of `census-tooling`; `BD` and its
record. Search issues and PRs for `init_elem`, `InitHiddenElem`, `NightPurgeMovableCaches`,
#102 and #103 again, before starting and before opening the draft.

**Out of scope for PR 2** (spec 10): the presence check (PR 3); private reads and writes;
a baseline-tier arm; a helper-side table behind the arm; rows for privates-only classes;
`static` privates, private methods and accessors; the fill rules of the named rows and the
other caches' purge (they stay with #102); the helper type check of the snapshot tool
(#103); the slice callback's lifetime at teardown (an issue the coordinating session
files); any test-only switch in the runtime (D3).

## Step 0 (no commit): settle what could fail a task

Record every result under `/home/user/nm-logs/slice2/pr2-step0/`.

- [ ] **0.1 Base and build.** Make `BD`, check that a restored rebuild reproduces its
      hashes ("Engine builds and their provenance"), record provenance for `BASE` and
      `BD`. Base totals on `BASE`: the four cargo commands;
      `python3 scripts/test-layout-table.py` (`layout-table: 105 passed`; `EXPECTED = 105`,
      `scripts/test-layout-table.py:14`); `python3 scripts/test-build-level.py` (PR T's
      head: 24); the five tiers (167); full jit-tests in both lanes and the scoped jstests
      of Verification 6, counted as "Counting" says; the differential smoke.
- [ ] **0.2 Collector testing functions: settled (run).** Use `startgc(1)` **after
      building a retained heap as the probes did** (`var keep = []; for (...20000...)
      keep.push({a: i, b: [i]})`, `gc1.js:1`; without it `"Mark"` after one unit of work
      was not observed) and assert `gcstate() === "Mark"`; step with `gcslice(1)` where the
      collection must stay unfinished and `finishgc()` where it must end. If the branch's
      build disagrees with the table at the top, stop and report.
- [ ] **0.3 A collection inside the fill: settled; no work (D3, the user's decision).**
      The `gcparam("maxBytes")` route was run and does not work (`gc3.js`, `gc4.js`,
      `gc5.js`). No other route is tried, no switch is built, no fixture is written. The
      generation comparison is tested by the predicate's unit test (Task 4) and reviewed;
      "generation test dropped" is a recorded survivor at the JavaScript level.
- [ ] **0.4 (removed.)** It sized the test-only switch's build change; there is none.
- [ ] **0.5 A range-claimed layout with a leading private** (spec 8.2 first row, RANGES).
      The allocation word has RANGES only when the layout has a range claim
      (`compiler/src/wasm/mir/stamp.rs:50-54`, `:78-83`); no per-field int32 range was
      found in the facts dump (a grep of `compiler/src/likelier/dump.rs` shows only array
      element claims and slot-table kinds; the file was not read in full), so use a
      mutant patch: make the vouch clear nothing (`runtime/NightRuntime.cpp:2365-2366`,
      set both masks to 0), rebuild, and probe `nightClassWord(this)` as the first body
      statement of candidates `class R { #p = 0; constructor(i) { probe; this.a = <expr> } }`
      with the pref on, for int32 expressions with a known range (`i & 7`, a constant, a
      loop counter). Bit `0x40000000` (`runtime/NightObjectWord.h:77`) on the probed word
      means the layout has the claim. Reverse the patch and restore the build as the
      mutant rule says. At most one hour. Outcomes:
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
- [ ] **0.7 Counts under `--mir-stress 3`: settled for one fixture (run): they do not
      hold.** D2: the runner makes no census run under an active stress (Task T2). The PR
      says so. If review of PR T decided otherwise, follow that decision here.
- [ ] **0.8 One lowered site per (script, block).** Spec 11 leaves open whether a function
      lowered twice or an inlined copy can make two slow-call lines share a block. After
      Task 3 (the first build that prints the record) run every fixture's census once and
      look for the checker's fail-closed lines. If one appears, stop: the fixture or the
      record needs a change that the spec did not size.

## The expected matrix (PR 2)

`N0` is the base's file count (167, re-counted in 0.1). `n` is the number of new files:
15, plus one each for `-word-range` (0.5), `-mask-ranges` and `-foreign-key` if they exist.
`c` of them carry a `census=` directive (13 plus the same optional ones); 2 are controls
with no directive (`-gc-teardown`, `-dropped-class`). `w` is the number of files that need
case 2: the word files (3 or 4) and `-foreign-key` (0 or 1). Each cell is the file's state
**in tiers A and B**; in C, D and E every new file passes by results at every stage, with
the one exception marked.

| File | After Task 1 and 2 | After Task 3 | After Task 4 | Task 5, second red commit | After Task 5 |
|---|---|---|---|---|---|
| `-word-pa`, `-word-ppa`, `-word-apb` (`-word-range`), `-foreign-key` | FAIL: `rule 5: no site has record js.rt.initelem:hidden` | FAIL: rule 5, every executing site all slow | FAIL: the same (their defines arrive with SLOTS and case 2 does not exist) | FAIL: the same, and `the compiled module lacks entry L`; **also FAIL in D and E** on that `mir-has` line | pass |
| `-shape`, `-key`, `-mask-slots` (`-mask-ranges`), `-fixed-free`, `-gc-major`, `-gc-minor`, `-gc-inprogress`, `-barrier` | FAIL: no site has record | FAIL: all slow against the bound | pass | pass | pass |
| `-fixed-full`, `-nonextensible` | FAIL: no site has record | pass (their bound is "all slow") | pass | pass | pass |
| `-gc-teardown`, `-dropped-class` (controls: results only, no red claimed) | pass | pass | pass | pass | pass |

The runner's two lines, per tier:

| Stage | A and B: summary | A and B: census line | C | D and E |
|---|---|---|---|---|
| Task 1, Task 2 | `N0 + 2 passed, c failed` | `census-checked c files, 0 passed` | `N0 + n passed, 0 failed` | `N0 + n passed, 0 failed`; `census-checked 0 files, 0 passed` |
| Task 3 | `N0 + 4 passed, c - 2 failed` | `c files, 2 passed` | as above | as above |
| Task 4 | `N0 + n - w passed, w failed` | `c files, c - w passed` | as above | as above |
| Task 5, second red commit | as Task 4 | as Task 4 | as above | `N0 + n - w passed, w failed` |
| Task 5 | `N0 + n passed, 0 failed` | `c files, c passed` | `N0 + n passed, 0 failed` | `N0 + n passed, 0 failed` |

A cell that differs is a finding to explain before the task's change is committed: a file
that passes where the matrix says FAIL has a bound that cannot fail, and a results failure
in C, D or E is a broken fixture, not a red test. Not verified: that the word assertions
hold in D and E as they do for the existing `tests/jit-test/night/private-vouch.js:37-40`
(sentinel, SLOTS and TYPES asserted in every AOT tier); a word assertion that differs
under baseline or stress is guarded and the header says why.

## Task 1: red

**Goal.** The fixtures of spec 8.2 exist with their bounds and fail for the stated reason;
the allocator's unit test fails.

**Files (all new unless noted).** Under `tests/jit-test/night/`. Each file states, in its
header comment, the sequence it runs, the bound derived from it and the mutant it exists
to kill. Every file that reads a word starts with
`// |night-test| lane-marker=required` and guards word assertions with
`nightTestLane() === "aot"`, as `tests/jit-test/night/private-vouch.js:1-13` does. Every
file that needs the inlined form has
`// |night-test| setpref=experimental.inline_simple_field_initializers=true`. **No file
carries a `mir-has` for the hint yet**: that directive is added in Task 5 with the hint's
text, because the runner checks `mir-has` in four tiers (Global constraints) and would
otherwise fail these files in D and E from here on for a reason that is not this task's.
Bounds are of the form `// |night-test| census=--site js.rt.initelem:hidden=EXEC:MIN..MAX`.

| File | Spec 8.2 row | Sequence and bound | Its mutant is shown in |
|---|---|---|---|
| `private-define-word-pa.js`, `-word-ppa.js`, `-word-apb.js` (and `-word-range.js` if 0.5 found a layout) | helper and arm leave the same word; hint text | typed int32 inlined-form class, one per file, `nightClassWord(this)` first in the body, a public store after it. W constructions, `gc()`, one construction, W more; the three probed words equal, each with the sentinel, the row's early key, every private bit and TYPES. Per define: `=2W+1:2..2` | Tasks 5 and 6 |
| `private-define-shape.js` | shape compare | `class S extends B { #s = 0 }` over returned `{}` (W times), `{a: 1}` (W times), `{}` once; `o.a`, `Object.keys(o)`, the private on all. `=2W+1:3..3` | Task 6 |
| `private-define-key.js` | key compare | one function returning `class extends B { #x = 0; static has(o) { return #x in o } }`, called twice (A, B); W of `new A(o)`, then `new B(o2)`; `B.has(o2) && !A.has(o2)`. `=W+1:2..2` | Tasks 4 and 6 |
| `private-define-mask-slots.js` | case 1's mask: SLOTS | a stamped receiver after one named add, word asserted with SLOTS and neither CLOSED nor RANGES just before the define, at a warmed site; result as the helper's. Bound: one slow call per such receiver, read from the sequence | Task 6 |
| `private-define-mask-ranges.js` | case 1's mask: RANGES | a word with RANGES and neither SLOTS nor CLOSED, asserted, at a warmed site; RANGES cleared. If no such word is reachable (spec 11), no file: a recorded survivor | Task 6 |
| `private-define-foreign-key.js` | case 2 needs the word's key | a hinted site reached by a receiver under construction for another row; words as on the helper path; its bound read from the sequence; a `guard` exit it takes on purpose is listed with `--allow-exit`, read from its red run. If no inlined-form class reaches it, no file: the Rust test of Task 5 covers the constant and the mutant is "not killed by behaviour" | Task 6 |
| `private-define-fixed-free.js`, `private-define-fixed-full.js` | fixed-slot only | `class F extends B { #p = 0 }`; file 1 over fresh receivers with a free fixed slot, `=W:1..1`; file 2 over full receivers (0.6), field readable, `=W:W..W` | Task 4 |
| `private-define-nonextensible.js` | vouched only | fresh `Object.preventExtensions({a: 1})` receivers with a free fixed slot; field present on each; `=W:W..W` | Task 4 |
| `private-define-gc-major.js` | a major collection empties the row | warm; then k times `gc()` and one construction. `=W+k:1+k..1+k`. No `minorgc()` | Task 4 |
| `private-define-gc-minor.js` | a minor collection | the same with `minorgc()`: results; `=W+k:1..1+k` | none claimed |
| `private-define-gc-inprogress.js` | no fill while a collection is in progress | the retained heap of 0.2; warm; `startgc(1)`, assert `"Mark"`; n constructions (n = 3), assert still `"Mark"`; `finishgc()`; m constructions. `=W+n+m:1+n+1..1+n+1` | Task 4 |
| `private-define-gc-teardown.js` | teardown with a collection pending | the retained heap of 0.2; the last statements are `startgc(1)` and an assertion of `"Mark"` (D4: not `"Prepare"`); pass is the expected output and status 0. A control: no directive, no mutant claimed | none |
| `private-define-dropped-class.js` | a dropped class | a class and its symbol dropped and collected, the site reused by a new evaluation; results only. A control | none |
| `private-define-barrier.js` | value barrier | a return override over an object made old by `minorgc()`; the value is a fresh nursery object referenced only from the private slot; `minorgc()`; read it back through the private. Bound allows one extra miss per `minorgc()` call | Task 6 |

There is no `private-define-gc-infill.js` (D3).

W is 20 unless a file says otherwise (small enough that no minor collection happens by
itself, spec 8.1). All counts are fixed from each file's own red and green runs and written
into the directive; a count that differs from the derivation is explained in the header or
the fixture is wrong.

Three rules of spec 8.1 that every file follows: warm in a group, then mismatch on purpose;
know the field form (a base class or a non-literal initializer means the
initializer-function form and case 1 only); an expected throw is an exit and needs
`--allow-exit SID:PC` (no PR 2 fixture expects a throw).

**`private-define-gc-teardown.js` on base code.** With `"Mark"` the start of marking has
already happened when the shell tears the context down; what remains at teardown is the
existing slice callback's path into `NightPurgeMovableCaches` on destroyed state, which
spec 7 records as read, unfiled and not reproduced. So if this file fails in Task 1, on
code this PR has not changed, that is **a reproduction of that pre-existing defect**, not a
broken fixture: stop, report it to the coordinating session with the output (it files the
issue spec 10 names), and leave the file out of this PR with that reason in the
description. It passes or fails on the engine's teardown, not on this PR's hook.

**The allocator's unit test (Rust).** In `compiler/src/wasm/mir/lower.rs` (a test module;
the file has none today), for a small type `PrivateRows` that Task 3 gives the lowering, a
map from the lowered instruction to its site index over a `next` source:

- asking for the same instruction twice returns one index, and `next` was called once;
- two different instructions get two different indices, and `next` was called twice;
- **for one instruction, the index does not depend on which of its two askers comes
  first**: a sequence "check asks for D, then D asks" and a sequence "D asks, then its
  check asks" each call `next` once and return one index both times. (Which numbers two
  different instructions get does depend on who asks first, since the indices are
  sequential; nothing asserts otherwise.) *Removed in PR 3's review round 1: the case
  asked one map for one key twice, which the first case already does, so it showed
  nothing about order. The order is tested where it can differ, in the lowering (Part 3
  Task 3's same-site case, whose second function is lowered define first).*

The red commit adds `PrivateRows` as a stub whose `row` calls `next` every time. Nothing
but the test uses the type until Task 3, so **in the red commit the stub is under
`#[cfg(test)]`** (inside the test module, or with the attribute on the item): otherwise
`cargo clippy --workspace --all-targets --locked -- -D warnings` fails the commit on
dead code. Task 3 removes the attribute when it gives `Lower` the field. The same holds
for any other red-commit stub that only its test calls: `#[cfg(test)]`, or a scoped
`#[allow(dead_code)]` with a comment naming the task that removes it; never a
crate-wide allow.
The lowering-level test of spec 5.1 (four distinct indices, with an inlined copy) cannot
be written before the helper has a site argument to read them from; it is Task 3's red
test (D14).

**Commands and what red looks like.**

- Tiers A and B: the matrix's "Task 1" column and row. Every file with a directive fails
  with `census: FAIL rule 5: no site has record js.rt.initelem:hidden`. Right reason: no
  hidden define makes a slow-call record before Task 3.
- Tiers C, D and E: `N0 + n passed, 0 failed`.
- `cargo test --workspace --locked private_rows`: the "same instruction twice" and the
  "either asker first" assertions fail (two different indices, `next` called twice).
  Right reason: no map.

**Kills.** None yet; this task is the red side of Tasks 3 to 5.

**Commit.** `test: red fixtures and allocator test for the inline private define`.

## Task 2: the helper's signature, the row constant and the ABI bump

**Goal.** Everything of PR 2 that the ABI version covers is in one commit with the bump:
`night_runtime_init_elem` takes `cacheIdx`, the accessor helper keeps its own
six-parameter signature, the key's offset in a transition row is a region-shape constant,
and `NightAotAbiVersion` is 15. No behaviour changes (spec 5.5). Spec 9 has the constant
and the bump in task 3; they are here so that no commit has a seven-parameter helper at
version 14 (D11).

**Files, every one in the same commit.**

| Where | Change |
|---|---|
| `runtime/NightRuntime.cpp:4686-4687` (definition), `runtime/NightRuntime.h:756-758` (declaration) | one more `uint32_t cacheIdx`, unused in this task; the comment at `:4684-4685` gains the sentence `night_runtime_init_prop` has (`:4618-4619`) |
| `compiler/src/wasm/translate.rs:3614-3625` | `init_elem_sig` gains a trailing `Type::I32` |
| `compiler/src/wasm/translate.rs:3626-3633` | `night_runtime_init_elem_getset` gets its own `init_elem_getset_sig` with today's six parameters; the comment "(= init_elem_sig shape)" goes |
| `compiler/src/wasm/translate.rs:389-391` | the helper's doc line, **the whole signature**: today it reads `(cx, obj, key, val, attrs)` and already omits `top`; it becomes `(cx, top, obj, key, val, attrs, cacheIdx)` |
| `compiler/src/wasm/baseline/codegen/op_objects.rs:57`, `:65`, `:72` | each call passes `u32::MAX` last, as `:44-45` does for `init_prop` |
| `compiler/src/wasm/mir/lower/inst_runtime.rs:74-75` | passes `u32::MAX` last for every attrs value (the site index comes in Task 3) |
| `runtime/NightRegionShape.h:50-53` (the site-row entries of the macro) | one new entry for the key's offset in the transition row, value 16, with a comment that the word is a private-name symbol's cell address in a private-define row and prototype pointer 0 in a named row; a `static_assert` that it is 4-aligned and inside `inlineIcTransBytes`. `compiler/build.rs:145-210` turns it into a `crate::region_shape` constant |
| `compiler/src/wasm/mir/abi.rs:401-407` | `IC_TRANS_KEY` from the generated constant, with `const _: () = assert!(IC_TRANS_KEY == IC_TRANS_PROTO0);` (the two rows share the word, spec 5.1; the assertion also keeps the constant used in this commit) |
| `runtime/NightRegistration.h:33` | `NightAotAbiVersion` 14 to **15**. The compiler's and the snapshot reader's copies are generated (`compiler/build.rs:50`, `:88`; `snapshot/build.rs:35-49`). At execution, grep `tests/` and `scripts/` for a literal that tracks the version (none was found by a grep for the constant's name outside `tests/runtime/layout_table_test.cpp:1181`, `:1390`, which use the constant) |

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
once as a mutant.) This test reads the compiler's stub module, not the shipping one: it
cannot show that every real call site has the new arity. The call-form runs below do.

**The call-form program** (evidence, kept in the part's log directory, reused in Task 7):
a program with `main()` that, in `main()` and in a loop long enough to be compiled,
executes each call form of the two helpers and prints a result that depends on each:

- a class with two private fields, constructed (`InitHiddenElem` through
  `night_runtime_init_elem`);
- an array literal `[a, b]` (`InitElemArray`) and one with an element after a spread,
  `[x, ...xs, y]` (`InitElemInc`: the emitter uses it only after a spread,
  `ff:frontend/BytecodeEmitter.cpp:11741-11749`, opened in `/home/user/ffwork/ff`);
- an object literal with a computed key, `{[k]: v}` (`InitElem`), and a class with a
  computed-key method (`InitHiddenElem` with a non-private key, spec 5.9);
- an object literal with a computed-key getter and setter (the six-parameter
  `night_runtime_init_elem_getset`), both called.

Its expected output is the interpreter lane's (`NIGHT_INPROCESS_OFF=1`, a copy with a
trailing `main();`).

**Green check.**

- The Rust test.
- Rebuild `BD`, new provenance record. `python3 scripts/test-layout-table.py "$BD"`:
  `layout-table: 105 passed`; its version-mismatch case
  (`tests/runtime/layout_table_test.cpp:1390`) builds a descriptor of version
  `NightAotAbiVersion - 1` and must still be refused with "environment descriptor ABI
  mismatch" (`runtime/NightLayoutTable.h:596-601`).
- **Each call form, in each tier that has its own call site.** The call-form program (with
  the trailing `main();`) under tier A's and tier D's options with `NIGHT_INPROC_STRICT=1`
  through `"$BD/bin/inproc-shell.sh"`: status 0 and the interpreter's output. A caller
  with the wrong arity is a module that does not validate, which fails only the functions
  that hold that call: it need not fail any existing night test, which is why this
  program runs here. That the check can fail is shown once: a mutant that leaves
  `op_objects.rs:65` with six arguments must fail the tier D run (predicted: the batch is
  rejected and the strict run fails), and one that leaves `inst_runtime.rs:74-75` must
  fail the tier A run.
- **The shipping snapshot flow, here** (spec 9 names it for this task; helpers resolve by
  name with no type check in that lane, #103):
  `WASMTIME=... scripts/snapshot-roundtrip.sh "$BD" /abs/callforms.js /abs/callforms.expected`
  exits 0 (the script requires exactly the expected output from the raw snapshot and from
  the AOT module, `scripts/snapshot-roundtrip.sh:1-16`), and the script's built-in fixture
  too (`scripts/snapshot-roundtrip.sh "$BD"`).
- The five tiers: the matrix's "Task 1, Task 2" row (no file changes state).

**Kills.** The shared-signature mutant; the two missed-caller mutants above.

**Commits.** `test: night_runtime_init_elem has its own seven-parameter signature` (red),
then
`feat: cacheIdx on night_runtime_init_elem, its own signature, the row's key offset; NightAotAbiVersion 15`.

## Task 3: the allocator and the arm with case 1

**Goal.** Every hidden define has a site row and an inline arm (case 1 only). The populate
is not called yet, so no row is ever filled and every define still takes the helper: slow
calls equal executions (spec 9, PR 2 task 3).

A Task 2 runtime with a Task 3 compiler, both at version 15, is sound: the arm reads rows
that nothing fills (zero matches no shape) and the helper ignores `cacheIdx`. Read, not
run; the two commits are never shipped apart (the PR is squashed).

**Files.**

- `compiler/src/wasm/mir/lower.rs:360` (`struct Lower`): a `PrivateRows` field (the
  type loses the `#[cfg(test)]` of Task 1's red commit), and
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
  3. `row.key == the key's cell address` (the word at `IC_TRANS_KEY`), else miss;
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

**Red tests.** Task 1's (the unit test and the fixtures), plus the lowering-level test of
spec 5.1, added red here in the `translate.rs` test module with `lower_mir_into` (`:6281`)
and `masked_eq_consts` (`:6314`). Parsed MIR of one function with:

- two hidden `js.rt.initelem` on different keys (D1, D2);
- **a third hidden `js.rt.initelem` with D1's operands**: what an inlined or otherwise
  copied define is to the lowering, a different instruction;
- one named add with a site of its own, a `js.rt.initprop` with `INIT_ATTR_ENUMERATE`,
  whose helper call carries its site index as its last argument
  (`compiler/src/wasm/mir/lower/inst_runtime.rs:47-54`);
- one `js.rt.initelem` with `INIT_ATTR_ENUMERATE`.

Asserted on the lowered body: the last arguments of the three hidden helper calls and of
the named add's call are **four distinct constants**, none `u32::MAX`; the enumerable
`InitElem` carries `u32::MAX`; each hidden define's case-1 compare is
`i32.eq(i32.and(w, SLOTS | CLOSED | RANGES), 0)`.
Red before the change: the three hidden indices are all `u32::MAX`, so they are not
distinct. Right reason: no allocation.

**Green checks, and what is still red.**

- `cargo test --workspace --locked private_rows` and the lowered-body test pass.
- Rebuild `BD`, new record. `python3 scripts/test-layout-table.py "$BD"`: still 105.
- The five tiers: the matrix's "Task 3" column and row. In A and B every fixture now
  **has** the record; `-fixed-full` and `-nonextensible` pass; every other directive file
  fails with rule 5 naming a site whose slow calls equal its executions (for example
  `executing site sid#S bN: ran 21, 21 slow calls` against `21:2..2`). That is the right
  reason for this task: an empty row never hits.
- Step 0.8: no fail-closed line in any fixture's census.

**Kills (shown now).** Allocator returns a fresh index per request (the unit test);
allocator keyed by operands instead of by instruction (the lowered-body test: the copy
gets D1's index); the hidden define does not call `slow_census` (every fixture: "no site
has record"); attrs test dropped so that an ordinary element store gets a row (the
lowered-body test).

**Commits.** `test: hidden defines lower to distinct site rows` (red, the lowered-body
test), then `feat: site rows and the inline arm (case 1) for the hidden define`.

## Task 4: the collector rules and the populate

**Goal.** The helper fills a private-define row under rule G1; the site rows are emptied
at the start of marking (spec 5.5 "The fill", spec 5.7).

**The boundary between the two files.** The environment and its generation word are
file-local to `runtime/NightRuntime.cpp`: `RtEnv` is `static` (`:176`, defined `:8195`),
and so are `InlineTransRow` and `InlineGen` (`:802-810`); `InlineGen` dereferences the
word without testing that the environment has one (`:808-810`; the one existing guarded
read tests `propicGenPtr` first, `:5312`). The populate belongs beside the other populates
in `runtime/NightInlineCaches.cpp`, which cannot see any of them. So:

- `runtime/NightRuntime.cpp`, beside `InlineGen`: one new file-local accessor

  ```cpp
  // The site generation word, or null when the environment has no generation
  // word or no site region (nothing may then be sampled or filled).
  static inline const uint32_t* InlineGenWord(JSContext* cx);
  ```

  It returns null unless `RtEnv(cx).propicGenPtr`, `propicPtr` and `propicLen` are all
  nonzero. **Availability is tested here, before any read of the word.**
- `runtime/NightInlineCaches.h` (near `:58`) and `.cpp` (beside
  `NightPopulateAddTransition`, `:71-146`):

  ```cpp
  // Fill site row `row` for the private define that just succeeded on `obj`,
  // if the fill rule (NightSiteRows.h) and the exact fixed-slot append hold.
  // `genWord` is the live generation word; the samples were taken before the
  // define. Makes no call that can collect.
  void NightPopulatePrivateDefine(JSContext* cx, JS::HandleObject obj, JS::HandleId id,
                                  uint32_t oldShape, uint32_t oldSpan,
                                  bool busyBefore, uint32_t genBefore,
                                  const uint32_t* genWord, uint32_t* row);
  ```

  The caller supplies addresses and the before-samples; **the populate alone** reads the
  after-samples (`*genWord`, `JS::IsIncrementalGCInProgress(cx)`), calls the predicate and
  writes the row. The fill rule (the predicate and the exact append) has that one owner.
  **One gate is the helper's, and is named in "Owners": whether the define is offered to
  the populate at all**, `cacheIdx != UINT32_MAX && vouched` below. `vouched` is the
  helper's own knowledge of its store (it is not derivable from the object afterwards),
  so it stays where it is computed and is not passed down; the `-nonextensible` mutant
  ("the fill without the vouch test") is a patch of that line of the helper, not of the
  populate.
- `runtime/NightRuntime.cpp:4725-4741` (the end of `night_runtime_init_elem`):

  ```cpp
  const uint32_t* genWord = (cacheIdx != UINT32_MAX && vouched) ? InlineGenWord(cx) : nullptr;
  // if (genWord): g0 = *genWord; busy0 = JS::IsIncrementalGCInProgress(cx);
  //               shape0 = NightObjectShape(o); span0 = NightObjectSlotSpanIfShared(o);
  // ok = JS_DefinePropertyById(...);
  // if (ok && genWord): NightPopulatePrivateDefine(cx, o, id, shape0, span0, busy0, g0,
  //                                                genWord, InlineTransRow(cx, cacheIdx));
  ```

  (`NightObjectShape`, `NightObjectSlotSpanIfShared`: `runtime/NightInlineCaches.h:46-47`;
  `JS::IsIncrementalGCInProgress`: engine `include/js/GCAPI.h:1022`.) The samples are
  taken **before** `JS_DefinePropertyById`. The helper adds no root.

**Files.**

- New engine-free header `runtime/NightSiteRows.h` (about 15 lines): the predicate
  `NightSiteRowFillAllowed(bool busyBefore, uint32_t genBefore, uint32_t genAfter,
  bool busyAfter)`, true only for (idle, equal, idle). A new header, not
  `runtime/NightLayoutTable.h`, because that one is "the layout table's pre-install check"
  (`runtime/NightLayoutTable.h:4-6`); the unit-test program includes headers directly
  (`tests/runtime/layout_table_test.cpp:22`), so no CMake change is needed (D9).
- `tests/runtime/layout_table_test.cpp` (cases are listed with `CASE(...)`, `:1440-1448`;
  105 of them today, counted): one case with a 16-row table: `busyBefore` and `busyAfter`
  each false and true, and the generation pair one of (0, 0), (7, 7), (7, 8), (8, 7).
  **Two rows are true** (idle, an equal pair, idle: the zero pair and the nonzero pair)
  and **fourteen are false**. `scripts/test-layout-table.py:14`: `EXPECTED` 105 to
  **106**.
- `runtime/NightRuntime.cpp:3825-3836`: the first two steps of `NightPurgeMovableCaches`
  (the generation bump under `propicGenPtr`, the zeroing of the site region under
  `propicPtr && propicLen`) become `js::night::NightInvalidateSiteRows(JSContext* cx)`,
  which `NightPurgeMovableCaches` calls first; declared in `runtime/NightRuntime.h`.
- `runtime/NightHooks.cpp:174-182` (`TraceRoots`): inside the existing state test, after
  the stack trace: `if (state->runtime && JS::RuntimeHeapIsMajorCollecting())
  NightInvalidateSiteRows(cx);` (`JS::RuntimeHeapIsMajorCollecting`, engine
  `include/js/HeapAPI.h:460`). No tracer is registered.
- `NightPopulatePrivateDefine` writes the row only if the predicate holds for
  (`busyBefore`, `genBefore`, `*genWord` now, `JS::IsIncrementalGCInProgress(cx)` now) and
  the transition is the exact fixed-slot append of spec 5.5 (native, shared shape before
  and after; new span = old span + 1; the last property is this key, a data property at
  the old span, below the fixed-slot count, writable, configurable, not enumerable; no
  `addProperty` class hook; not watched). Between the collector tests and the last store
  it makes no call that can collect. The row is written with the old shape last, as
  `FillTransRow` does (`runtime/NightRuntime.cpp:911-926`): new shape, slot offset,
  absolute slot, **the symbol's address at the word the region-shape constant of Task 2
  names** (`row[Night_<key offset> / 4]`, with a `static_assert` beside it that the
  constant equals the offset of `FillTransRow`'s first prototype word, `:922`, so the C++
  side is tied to the same constant as the compiler), the remaining words zero. The
  `static_assert` on
  `!IsNurseryAllocable(AllocKind::SYMBOL) && !IsCompactingKind(AllocKind::SYMBOL)` sits
  here. The dictionary-conversion heuristic gets no test and no assertion: a comment at
  the append test states why it cannot apply (spec 5.5;
  `runtime/NightInlineCaches.cpp:197-202`: the new slot is a fixed slot, so the span is
  below 16 and the map is far short of the 32 previous maps at which the engine first
  considers a conversion). (Amended in code review round 2: this step asked for a debug
  assertion on the previous-map count; round 1 deleted the one that was written, which
  no build compiled.)

There is no test-only code in the runtime (D3).

The prototype's populate (`scratch-variants.diff`, the hunk on
`runtime/NightInlineCaches.cpp`, its lines 85 to 124) is the shape of the append test; it
lacks the collector rule and writes no row.

**Red tests first.**

1. The C++ unit case, with `NightSiteRowFillAllowed` as a stub that returns `true`, and
   `EXPECTED` already 106. Command: rebuild `BD`,
   `python3 scripts/test-layout-table.py "$BD"`. Red: the test program prints
   `layout-table tests: 105 passed, 1 failed` and returns 1
   (`tests/runtime/layout_table_test.cpp:1573-1574`); the script checks the status before
   it reads that line and prints **`layout-table: FAILED (exit 1)`**
   (`scripts/test-layout-table.py:32-34`). Right reason: the stub accepts the fourteen
   rows that must be refused.
2. Task 1's fixtures, as left by Task 3 (slow calls equal executions).

**Green checks.**

- `python3 scripts/test-layout-table.py "$BD"`: `layout-table: 106 passed`.
- The five tiers: the matrix's "Task 4" column and row. Still red, for Task 5: the `w`
  files that need case 2.
- Step 0.6: the full-receiver property count is fixed here, with its control.

**Kills (each shown red now, on the committed fixtures; first diagnostic recorded).**

| Mutant | Killed by |
|---|---|
| each of the three predicate conditions dropped alone (idle before; generation equal; idle after) | the unit case (rows of the table) |
| the populate without the fixed-slot test (admits a dynamic slot) | `-fixed-full`: slow calls drop to 1 |
| the fill without the vouch test (`&& vouched` dropped from the helper's gate) | `-nonextensible`: slow calls drop to 1 |
| the row not purged by a major collection (`NightInvalidateSiteRows` zeroes nothing and the slice callback's purge skips the site region) | `-gc-major`: below `1 + k` |
| both in-progress tests dropped | `-gc-inprogress`: the sum drops to 3 |
| key not written to the row (the key word left zero) | `-key`: every define slow |
| the availability test dropped from `InlineGenWord` | none by a test: no lane installs an environment without a generation word. Covered by review; listed |

Recorded survivors (spec 8.2, spec 11), to be listed in the PR, not re-argued: each
in-progress test dropped alone, "idle before" dropped **and the generation test dropped**
at the JavaScript level (the unit case kills all of them as a pure function; D3); a sample
taken at the wrong moment (review only); the `TraceRoots` call dropped (the slice
callback's purge also runs); the teardown and dropped-class files claim no mutant.
Revision 1 of this plan also listed "the populate accepts an enumerable or non-append
transition": it is not in spec 8.2's list and has no reliable witness (a computed-key
method never has a private key, so its row is never filled either way), so no kill is
claimed for it; the conditions are covered by review.

**Commits.** `test: the site-row fill predicate's truth table` (red), then
`feat: fill private-define rows across an idle collector; empty site rows at the start of marking`.

## Task 5: the hint and case 2

**Goal.** The op carries an optional `(K, i)`; the lowering validates it and emits case 2
(spec 5.2, 5.4). The task has **two red steps** (D12), because a test of the lowering
cannot fail for its own reason before the hint can be parsed: first the syntax, then the
meaning.

**Files.**

- `compiler/src/mir/ops.rs:265-269`: `InitElem(u32, bool, Option<(LayoutKey, u32)>)`.
  Every pattern and constructor of the variant is updated: `compiler/src/mir/ops.rs:432`,
  `compiler/src/mir/print.rs:420-421` and `:642`, `compiler/src/mir/parse.rs:1333` **and
  `:1824-1825`** (the two template ops, hinted `None`),
  `compiler/src/mir/ops/signature.rs:786`,
  `compiler/src/wasm/mir/build/op_objects.rs:106`, `:120`, `:134`,
  `compiler/src/wasm/mir/lower/inst_runtime.rs:56` (grep `InitElem(` at execution for any
  other). Effects are unchanged (`compiler/src/mir/ops/effects.rs:196`, the `JsRt` arm).
- Text: after the attrs, `, entry L<K>, <i>`; a site without the hint prints as today, so
  only hinted sites change their dump (`guard.ctor`'s `L0, 1` is the precedent,
  `compiler/src/mir/print.rs:597`).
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
  `compiler/src/mir/types.rs:380`), returning an error whose text names the hint (like
  the one of `compiler/src/wasm/mir/lower/inst_construct.rs:200-201`); then case 2 before
  the miss:
  `w & (SENTINEL | KEY_FIELD | SLOTS) == SENTINEL | early_key(K) << EARLY_KEY_SHIFT | SLOTS`
  and `row.slot_off == FIXED_SLOTS_BASE + 8 * i`, with `w' = (w & !RANGES) | 1 << i`,
  the word `init_field` writes (`props.rs:713-722`). Case 1 is tried first; a word that
  fails both is a miss.
- Comments naming each other at `NightAddPropCheck`'s D6 branch
  (`runtime/NightRuntime.cpp:7844-7850`, `:7887-7892`), at `AutoVouchedStore`
  (`:2354-2376`) and at the arm (spec 7, tie 4).
- The fixtures of Task 1 that need the hint (the `w` files) gain
  `// |night-test| mir-has=entry L`.

**First red step: the syntax.** Round trip, in `compiler/src/mir/tests/mod.rs` (beside
`priv_roundtrips`, `:1370`): a hinted define prints and parses to the same module; an
unhinted one prints as today. The red commit adds the variant's third field, always
`None`, and nothing else, so the test compiles. Command:
`cargo test --workspace --locked` filtered by the test's name. Red: a parse error at
`entry`. Right reason: the syntax does not exist. Then the first change: printer and
parser. No builder emits the field and no lowering reads it yet.

**Second red step: validation and case 2.** Every test below **unwraps the parse**
(`.expect("the MIR parses")`) and asserts on the lowering's result, so a parse error is a
test failure of its own and cannot pass for a rejection:

1. Negative lowering, in the `translate.rs` test module (`lower_mir_into`, `:6281`):
   parsed MIR whose hint names a real K with a **named** entry at `i` returns `Err` whose
   text is the validation's; so does an unknown K; so does `i = 16`. Red: the lowering
   returns `Ok` (the field is parsed and ignored). Right reason: no validation.
2. Case 2 on a field that is not last: a hinted `(K, 1)` of a three-entry row lowers to a
   compare under the mask `SENTINEL | KEY_FIELD | SLOTS` with the constant
   `SENTINEL | early_key(K) << 18 | SLOTS` (`masked_eq_consts`, `:6314`) and to an update
   `& !RANGES | 1 << 1`. Red: `masked_eq_consts` finds no such compare.
3. Case 2 needs the slot: the same body compares the row's slot offset with
   `FIXED_SLOTS_BASE + 8 * 1` before any store. Red: no such compare.
   **Strengthened in code review round 1** (the first form read address construction and
   "some branch consumes the compare"): the test reads the body's `i64.store` and
   `i32.store` instructions into a cell and the control flow. No such store in the
   guard's block or before it; the equal edge reaches the value, shape and word stores
   and no helper call; the unequal edge reaches the helper's call with no such store
   before it.
4. The `mir-has=entry L` directive on the `w` files. Red: `the compiled module lacks
   entry L` in tiers A, B, D and E (the builder emits no hint), and the files' census
   bounds still fail in A and B as after Task 4: the matrix's "second red commit" column.
5. If 0.5 found a layout: the allocation word of that layout's `new` has RANGES
   (`alloc_word_of`'s pattern, `:6394`). It may pass while red; it is the evidence spec
   8.2 asks for, not a red test, and says so.

Record each red line. Then the second change: the prediction function, the builder's
emission, the validation, case 2, the comments.

**Green checks.** The Rust tests. The five tiers: the matrix's last column and row:
**every** Task 1 file is green, `census-checked c files, c passed` in A and B. Existing
fixtures with a `mir-has` or `mir-lacks` on `js.rt.initelem` text: none exists today
(grep of `tests/jit-test` for the directives with `initelem`: no line); grep again at
execution.

**Kills (shown now).**

| Mutant | Killed by |
|---|---|
| hint not emitted by the builder | the `w` files' `mir-has` |
| validation dropped | Rust test 1 |
| wrong mask, key or bit in case 2 | Rust test 2 |
| slot compare dropped | Rust test 3 |
| the slot guard's successors reversed; the shape store hoisted above the guard (round 1; both passed the first form of test 3) | Rust test 3 as strengthened |
| a hint on a define that is not hidden is lowered (round 1) | Rust test 1, two rows added |
| case 2 sets no bit, or another bit | the word files (arm-built word differs from the helper-built one) |
| the arm clears TYPES | the word files (TYPES asserted on all three words) |
| the prediction function ignores the `Ty::Ctor` form (or the `Ty::Val` form) | the word files' `mir-has`, or the existing `private-ctor-hint*.js`; if neither, a survivor to report |

**Commits.** `test: the hint on js.rt.initelem prints and parses` (red), then
`feat: an optional (K, i) field on js.rt.initelem, printed and parsed`; then
`test: the hint is validated and selects case 2` (red), then
`feat: the builder's (K, i) hint, its validation and the arm's case 2`.

## Task 6: mutants and existing fixtures (tests only)

**Goal.** Every mutant of spec 8.2 is shown red for its reason on the committed tests, or
recorded as a survivor with the reason; the existing word fixtures also assert on an
arm-built object, where one can be shown.

**Existing fixtures.** Eleven of the eighteen `tests/jit-test/night/private-*.js` call
`nightClassWord` (grep): `private-add-check.js`, `private-ctor-path.js`,
`private-facts-prefoff.js`, `private-fallback.js`, `private-readers-own-add.js`,
`private-readers-own-table.js`, `private-readers.js`, `private-restamp-slot-names.js`,
`private-stamp-keyless.js`, `private-stamp-matrix.js`, `private-vouch.js`. A warmed loop
alone does not make an object arm-built: several of these files use receivers that are
ineligible on purpose (a foreign private, a stamped word with CLOSED, a non-plain
receiver). So, per word assertion on an object whose private define ran once:

- *the receiver is one the arm can serve* (case 1, or case 2 on a hinted site): add a
  warmed group at **that site** and repeat the same assertion on its last object. The
  repeat is **credited as arm-built only if the file shows it**: the file gets
  `census=--site js.rt.initelem:hidden=...` arguments for all of its executing
  hidden-define sites (rule 5 needs every executing site matched), with the extended
  site's slow calls below its executions by the warmed count. A file where that listing
  is not practical gets the warmed group without a directive and is listed in the PR as
  "warmed; arm not shown";
- *the receiver is ineligible by design*: no change, and the PR lists the assertion with
  the reason.

No existing assertion is weakened or removed. List every changed file in the PR, in those
three groups. If an assertion would differ between the helper-built and the arm-built
object, stop: that is a finding about the arm, not a fixture to adjust. A file that gains
a directive is added to the matrix's `c` from here on.

**Mutants still to show** (those not shown in Tasks 3 to 5), one patch each:

| Mutant (spec 8.2) | Where | Must go red |
|---|---|---|
| shape compare dropped in the arm | `props.rs`, step 2 | `-shape`: the `{a: 1}` receiver loses `a` |
| key compare dropped in the arm | step 3 | `-key`: `A.has(o2)` |
| SLOTS dropped from case 1's mask | step 4 | `-mask-slots` |
| RANGES dropped from case 1's mask | step 4 | `-mask-ranges`, or the recorded survivor |
| CLOSED dropped from case 1's mask | step 4 | none: recorded as equivalent in results (spec 8.2) |
| case 2's key test dropped or compared with another K | Task 5 | `-foreign-key`, or "not killed by behaviour" with Rust test 2 |
| post barrier dropped | step 5 | `-barrier` |
| add hook: D6 sets no bit, or clears SLOTS, for a private key at an opaque entry (`runtime/NightRuntime.cpp:7847-7850`, `:7887-7892`) | C++ | the word files: the helper-built word changes, the arm-built does not |
| vouch also clears TYPES (`runtime/NightRuntime.cpp:2365-2366`) | C++ | the word files |
| vouch clears nothing; arm keeps RANGES | C++; `props.rs` | `-word-range`, or both recorded survivors (0.5) |

Report per mutant: the files that failed and the first diagnostic line. Any survivor not
in the spec's list (as amended by spec 12 item 13) is a finding for the user.

**Commit.** `test: warmed groups in the private word fixtures` (the only committed change).

## Task 7: verification and measurement

No production change. Everything below is run at the head, on `BD` rebuilt from it under a
new provenance record, **after the last mutant's restore check**; the base numbers are
Step 0.1's, on `BASE`.

### Verification (`AGENTS.md` "Verification")

1. `cargo fmt --all -- --check`; `cargo check --workspace --locked`;
   `cargo test --workspace --locked` (base totals plus this PR's Rust tests: the
   allocator's unit test, the signature test, the lowered-rows test, the round trip and
   the three or four of Task 5's second step; report exact totals per `test result:` line,
   0 failed); `cargo clippy --workspace --all-targets --locked -- -D warnings`.
2. `python3 scripts/test-layout-table.py "$BD"`: `layout-table: 106 passed`
   (**107 after Task 8**, amended 2026-12-16).
3. `python3 scripts/test-build-level.py "$BD"`: `ok: ran 24 of 24, 0 skipped, 0 failed`
   (this PR adds no method to its two modules). `python3 -m unittest discover -s
   scripts/tests`: the base's failures and no other.
4. Night tests, the five tiers: each `night tests: N passed, 0 failed` with N = 167 plus
   this PR's new files (15 to 18, by Step 0's outcomes), and in A and B
   `census-checked K files, K passed` with K the directive files (13 to 16, plus the
   files Task 6 gave one). A tier whose passed count is below N fails.
5. **`scripts/run-aot-differential.sh smoke "$BD"`**: status 0 and no difference outside
   the allow list. The hosted PR checks run it over `tests/jit-test`
   (`.github/workflows/engine-release.yml:170-173`), and every new file without
   `lane-marker=required` is compared bit for bit in both lanes
   (`scripts/run-aot-differential.sh:84-96`): the collection fixtures, `-shape`, `-key`
   and the two controls among them. A difference here is found before the push, not by
   the hosted run.
6. jit-tests, both lanes, the whole suite:
   `scripts/run-jit-tests.sh "$R" "$BD" -- --format=automation` and
   `NIGHT_INPROCESS_OFF=1 ...`, counted as "Counting" says: the wrapper's verified
   execution total, the `^TEST-PASS` count and the code-59 count each equal to the
   base's, 0 `^TEST-UNEXPECTED`. (1b's record at its head: 14297 and 14453 `^TEST-PASS`.)
7. Scoped jstests, both lanes, each filter separately:
   `scripts/run-jstests.sh "$R" "$BD" -- --format=automation <filter>` and its
   `NIGHT_INPROCESS_OFF=1` counterpart, for `non262/PrivateName`,
   `test262/language/statements/class/elements`,
   `test262/language/expressions/class/elements`. Read the `NIGHT-JSTESTS completed=1`
   line: at 1b's head `passed=4`, `passed=1531 ... skipped=3`, `passed=1426 ...
   skipped=2`, `failed=0 timeout=0`, in both lanes. A run without `completed=1` is not a
   pass. State filter and counts in the PR.
8. The shipping snapshot flow, again at the head: Task 2's two
   `scripts/snapshot-roundtrip.sh` commands with `WASMTIME` set, both status 0.
9. No-change gates (spec 8.5), with an adapted copy of the 1b gate kept with the evidence
   (`/home/user/nm-logs/slice2/nochange-s2.sh`, from
   `/home/user/nm-logs/1b-plan/r5/nochange-1b-r5.sh`; D13). The 1b script cannot be used
   as it is: it fails when the old build writes `private_inits` (its line 87; the base
   writes them now), strips those lines before comparing (line 77), and requires the MIR
   text byte-equal (lines 97-98; line 96 is the comparison of the program output, which
   stays), which PR 2 changes on purpose. The copy differs in exactly
   this:
   - *facts*: per program, `python3 tools/diff-facts.py --fail-on-diff OLD.facts
     NEW.facts` on the unstripped dumps (the tool takes two dump paths,
     `tools/diff-facts.py:68-69`, and is not executable, so it is run with `python3`);
     no `private_inits` exception in either direction;
   - *MIR text*: before the comparison, on the new side only, the hint is removed from
     lines that are a `js.rt.initelem` instruction (one `sed` on the text Task 5 fixed,
     anchored on the indent, the optional result and the mnemonic, as the script already
     does for `method.load`, its lines 83-84). The script counts the lines it changed,
     requires that count to equal the number of `entry L` occurrences in the new dump
     (so a hint anywhere else fails), and prints every changed line for the PR;
   - *manifest*: `git ls-tree -r --name-only 3a3e6b6 -- tests/jit-test | grep '\.js$' |
     LC_ALL=C sort` (167 lines; the script's own rule for its manifest, its lines 6-8);
     modes `off` and `default`; `OLD_BUILD` is `BASE`, `NEW_BUILD` is `BD`.

   Negative controls, each of which must fail and is recorded: the script's own
   `NOCHANGE_DOCTOR` on one facts line and on one MIR line; and a run with the hint mask
   switched off, which must fail on the hinted programs with "MIR differs" (it shows the
   gate sees the hint).

**The evidence scripts are part of the evidence** (D13). `nochange-s2.sh`,
`stamp-blocks.py` and the extended `analyzeS.py` (and `timeS.sh`, unchanged) are not in
the repository, so: every evidence log that one of them produced starts with
`sha256sum <script>` as run, the provenance record of the run lists the same hashes, and
**the full text of each script is posted with the PR** (a comment or a collapsed block
of the description, with its sha256), so that reviewers can read the checks behind the
two stop conditions and the no-change gate. A script edited after a run it is quoted for
invalidates that run: the hash in the log no longer matches the posted text, and the run
is repeated.

### The census of the timed programs (spec 8.4; evidence, run by hand)

Programs: `/home/user/nm-logs/slice2/progs/` and `/home/user/nm-logs/1b-step0/r4/progs/`.
For each of Priv, PrivSum, W3priv, W3lead, Lpriv, P2, P5priv, with N = 14,100,000:

```sh
NIGHT_OPTIONS="--mir-exit-census --block-census" "$BD/bin/inproc-shell.sh" /abs/prog.js > census-prog.log 2>&1
python3 tools/census-check.py <--site rules> census-prog.log
python3 /home/user/nm-logs/slice2/stamp-blocks.py census-prog.log <expectation>
```

**Hidden defines** (the checker): no `--allow-exit` (0 exits taken); each hidden-define
site as `--site js.rt.initelem:hidden=14100000:1..141000` (two sites for the 2N programs,
one for Lpriv and P5priv). **B = 141,000 is 1% of a site's executions.**

**Stamp blocks** (an evidence script, not the checker; D13). `--op`/`--count` cannot state
spec 8.4's table: rule 3 sums over every block that holds the mnemonic
(`tools/census-check.py:96-101`), so Lpriv's two blocks at 2N and 0 pass like N and N; and
it cannot state absence (a count of 0 is refused, `:115-118`, and a mnemonic no block
holds fails, `:98-99`), so an unexpected stamp in P2 would go unseen with no rule given.
`stamp-blocks.py` (about 30 lines, kept beside `analyzeS.py`; it is evidence tooling like
the timing harness, so PR T keeps its two tasks) reads one census log, takes every static
block line whose ops include `publish_layout` or `ctor.publish` with its kind-98 count (an
absent count is 0), and passes only if the sorted list of (mnemonic, count) over **all**
such blocks equals the expectation exactly:

| Program | Expectation |
|---|---|
| Priv, PrivSum, W3lead | `publish_layout=14100000` |
| W3priv | `ctor.publish=14100000` |
| Lpriv | `ctor.publish=14100000,14100000` |
| P2, P5priv | `none` |

Red controls, run before the script is used and recorded (they need no build; the logs
are the prototype's, `/home/user/nm-logs/slice2/census-l1-*.log`):

- `census-l1-Lpriv.log` passes its expectation; a copy with the count of `sid#48 b11`
  doubled and that of `sid#48 b14` set to 0 (the same sum) must **fail**;
- `census-l1-P2.log` passes `none`; a copy with one `publish_layout` block line and a
  count for it appended must **fail**;
- `census-l1-Priv.log` against `ctor.publish=14100000` must **fail** (wrong mnemonic).

**Stop condition (spec 5.7, spec 12 item 2):** if on any timed private program more than
1% of the hidden defines are slow calls (a `--site` line fails on its MAX), **stop and
return to the user with the counts.** A count that passes but is near B is reported to the
user as well.

### Timing (spec 8.7; a measurement, reported apart from correctness)

`/home/user/nm-logs/slice2/timeS.sh TAG PASSES VARIANTS PROG...` and `analyzeS.py LOG`.
Put the head's `js-inproc` and `wasm-jit-runner` (from `BD`, under the head's provenance
record) in `variants/pr2/` and `BASE`'s (under its record) in a fresh
`variants/base3a3e6b6/`, each with its hashes; at least 6 passes; the 15 programs of the
1b set plus the `K*` set; the matrix runs alone on the host. First extend `analyzeS.py`
(outside the repository, kept with the evidence) to print, per pass,
`best(Priv) / best(Pub)`, the median and range of those ratios, a verdict line, and to
exit non-zero when the median is above a threshold given on the command line; show it red
on a synthetic log.

- **PR 2's threshold is 1.50.** Above it, **stop and return to the user** with the table.
  The prototype's 1.37 (range 1.34 to 1.49) is the expectation, not a gate.
- 1.25 is not asked of PR 2.

Report: the 15 programs on both builds, Priv/Pub and PrivSum/PubSum with ranges, build
identities, and the census above.

## Task 8: the helper skips a populate that would store what the row holds

**Added after approval (2026-12-16, user decision "Skip the refill"; spec 5.5 step 0, spec
12 item 15; D15).** Task 7's census found P5priv's one define site all slow (14,100,000 of
14,100,000) and the program about 38 to 44 ns slower than the base: its row fills at the
first call and the arm declines every receiver by its class word, so each call sampled
the collector and ran the populate for a row that already held the same shape and key
(`/home/user/nm-logs/slice2/pr2/p5priv-investigation/`,
`/home/user/nm-logs/slice2/pr2/task7/p5priv-probe/NOTES.txt`).

**The change.** `night_runtime_init_elem`, before its samples: if the site's row already
holds (the receiver's shape, the key), it takes no sample and does not call the populate.
No new word case, no layout change; rule G1 and what a row may hold are unchanged.

- `runtime/NightSiteRows.h`: `NightPrivateDefineRowHolds(rowOldShape, rowKey, shape,
  key)`, true only when both pairs are equal (the arm's two compares).
- `runtime/NightInlineCaches.cpp`, `.h`, beside the populate:
  `NightPrivateDefineRowHeld(row, obj, id)` reads the row's old shape and its key word
  (the region-shape constant) and calls the predicate.
- `runtime/NightRuntime.cpp`, the helper: `genWord` is cleared when the row is held, with
  the soundness argument in a comment (a skipped write changes no row; the same old shape
  and key give the same add, spec 5.8).
- `tests/runtime/layout_table_test.cpp`: one case, two defines against the nine rows of
  (empty, this, other shape) x (zero, this, other key), one true of each nine;
  `scripts/test-layout-table.py`: `EXPECTED` 106 to **107**.
- `tests/jit-test/night/private-define-key.js`: the second key is defined twice (22
  executions, 2 slow calls), so that the refill after a miss on the key is observed.

**Red first.** The unit case with the predicate as a stub that returns `false` (today's
behaviour): `layout-table tests: 106 passed, 1 failed`, `layout-table: FAILED (exit 1)`.
No behaviour fixture can show the skip itself: a skipped and a repeated populate leave the
same row, and the census counts slow calls, not populates. **"Never skip" is a timing-only
survivor.** The opposite direction is shown instead: "always skip" must be killed by the
existing fixtures.

**Kills.**

| Mutant | Killed by |
|---|---|
| the predicate always true (always skip: no row is ever filled) | the unit case; and the census of every fixture with a warmed define (tier A: 22 files fail) |
| the predicate ignores the key | the unit case; `private-define-key.js` (3 slow calls for 2), with the second define of the second key added here |
| the predicate ignores the shape | the unit case; `private-define-shape.js` (21 slow calls) |
| the predicate always false (never skip) | **none: timing only**, recorded |

**Verification.** Task 7's items again at the new head, the census and the timing again,
and the investigation's three probes. P5priv's census line is expected all slow (spec
8.4, amended): `--site js.rt.initelem:hidden=14100000:14100000..14100000`.

**Commits.** `test: the private-define row's holds predicate's truth table` (red), `feat:
the helper skips the populate when the row already holds the define`, `test: the key
fixture defines its second key twice`, then the documents.

## PR 2: description

"Stack: 2/3, depends on #T. Part of #53." Then:

- production lines and test lines apart (`git diff --numstat` against the parent branch,
  split by the file lists of this plan), and the spec's figure (240 to 320) beside them;
- **ABI:** `NightAotAbiVersion` 14 to 15 (a new region-shape constant, a helper
  parameter), in the commit that changes both; what refuses a mismatched pair;
- **Refs #102, in part:** the site rows are now emptied and the generation word
  incremented at the start of marking from the root-tracing hook, so they no longer depend
  on the slice callback. The fill rules of the named add-transition rows and the purge of
  the other caches are unchanged and stay with #102. (No closing keyword: the issue stays
  open.)
- Refs #103 (the snapshot tool's helper type check is not added here);
- the user's recorded exception to the single-owner rule for the class-word rule (spec 7);
- the fixtures, the mutants with their killers, and every survivor with its reason,
  including "generation test dropped" at the JavaScript level (spec 12 item 13);
- the outcomes of Step 0;
- that the census run is not made under `--pipeline baseline` and an active
  `--mir-stress` (D2);
- the files of Task 6, in their three groups;
- verification totals per line; the call-form program and its output;
- under a heading "Measurement": census counts per program, the stamp-block check with
  its controls, Priv/Pub against 1.50, and that 1.25 is PR 3's target;
- the text and sha256 of each evidence script (D13, a coordinator default, named as
  such).

---

# Part 3: the presence check from the define's row (PR 3, 4 tasks)

**Preconditions.** PR 2's head is reviewed and its two stop conditions did not fire. D1 is
decided (the host-constant block; spec 6.2, spec 12 item 12). Worktree `private-check-row`
from the head of `private-define-inline`; `BD` and its record (the disk rule may require
removing `census-tooling`'s build directory first). Search issues and PRs for
`CheckPrivateField`, `canAddPrivateElement` and `hostBuiltinCellsOff` before starting and
before opening the draft.

**Out of scope for PR 3** (spec 6, 10): `ThrowHasNot` and `OnlyCheckRhs` checks (no arm,
not counted); a `guard.private_absent` op; any MIR text change (the dumps must not
differ); private reads and writes; baseline; any test function that reads the runtime's
host block (D10).

## The expected matrix (PR 3)

`N2` and `c2` are PR 2's final file and directive counts. Five new files: four with a
bound (`-key`, `-shape`, `-stop`, `-hook`) and one control (`-in`).

| Stage | A and B: summary | A and B: census line | C, D, E |
|---|---|---|---|
| Task 1, Task 2 | `N2 + 1 passed, 4 failed`, each with `rule 5: no site has record js.rt.checkprivatefield:throwhas` | `census-checked c2 + 4 files, c2 passed` | `N2 + 5 passed, 0 failed` |
| Task 3 | `N2 + 5 passed, 0 failed` | `c2 + 4 files, c2 + 4 passed` | `N2 + 5 passed, 0 failed` |

**As run (2026-12-17).** `N2` = 184 and `c2` = 24. Task 1 and Task 2: A and B
`185 passed, 4 failed`, `census-checked 28 files, 24 passed`; C, D, E
`189 passed, 0 failed`.
Task 3: `189 passed, 0 failed` in all five, `census-checked 28 files, 28 passed` in A and
B. After Task 4's pairing fix (D21) there is a sixth file with a fifth bound
(`private-check-typed.js`): red `189 passed, 1 failed`, `29 files, 28 passed` in A and B;
at the head `190 passed, 0 failed` in all five and `29 files, 29 passed` in A and B.

## Task 1: red

**Goal.** The fixtures of spec 8.3 with their bounds, the test-only shell function for the
hook, and the Rust tests of pairing.

**Files.**

- `shell/nightshell.cpp`, inside the `NIGHT_TEST_HOOKS` block (`:121-233`) and
  `DefineGlobals` (`:235-248`): one global, `nightTestPrivateHook(mode)`, with modes
  `"refuse"` (installs a hook that throws its own error and returns false), `"null"` and
  `"default"` (restores the engine's default callback), through
  `JS::SetHostEnsureCanAddPrivateElementHook` (engine `include/js/Context.h:99-100`).
  `"default"` needs the callback's address, so **the `extern` declaration of
  `DefaultHostEnsureCanAddPrivateElementCallback` is first used here** (spec 6.2 gives it;
  the runtime repeats it in Task 2). **If the shell does not link against that name,
  stop: the rule of spec 6.2 returns to the user.** There is no mode that reads what the
  runtime published: the shell cannot reach the host block (`RtEnv` is file-local,
  `runtime/NightRuntime.cpp:8195`), and the interpreter lane has none (D10).
- `scripts/tests/test_no_test_hooks.py:37-38` (`GLOBALS`, `NATIVES`) and the hooks probe of
  `scripts/run-night-tests.sh:47`: the new global joins both lists. No test method is
  added, so `scripts/test-build-level.py`'s `EXPECTED` stays 24; its run must still print
  `ran 24 of 24`.
- New night files, `tests/jit-test/night/`. None calls `nightTestLane()`, so all five are
  also compared in both lanes by the differential smoke.

| File | Spec 8.3 | Sequence and bound |
|---|---|---|
| `private-check-key.js` | key compare with the other key present | A and B from one class-returning function, `#x` over a return override: `new A(o1); new A(o2); new B(o1); new A(o2)` must throw `TypeError`. `--site js.rt.checkprivatefield:throwhas=4:3..3`, one `--allow-exit` |
| `private-check-shape.js` | shape compare on a paired check | `class S extends B { #x = 0; static set(o) { o.#x = 5 } }`: W constructions over fresh objects, construct over `o`, set 5, construct over `o` again: `TypeError` and `#x` still 5. `=W+2:2..2` (the cold miss and the second construction over `o`), one `--allow-exit` |
| `private-check-stop.js` | execution stops at the failed check | `class T extends B { #x = f(); y = g() }`, a log. **A warm group first**: W constructions over fresh objects; then one over `o`, then a second over `o`: `f` has run, `TypeError`, `g` has not; same in the interpreter lane. `=W+2:2..2`, one `--allow-exit`. Without the warm group the two slow calls would be there with no pairing at all |
| `private-check-in.js` | `#x in o` unchanged | results only; a control |
| `private-check-hook.js` | the hook rule | four phases at one check site, class `H extends B` with a later field that logs: (1) W constructions over fresh objects: 1 slow call; (2) `nightTestPrivateHook("refuse")`, then R = 3 constructions: each throws the hook's own error and the later field has not run: R slow calls; (3) `"default"`, then D = W constructions: **0 slow calls** (hits resume; the row was not touched); (4) `"null"`, then M = 3 constructions: results as the interpreter, M slow calls. `=2W+R+M:1+R+M..1+R+M`, one `--allow-exit` for the refusal. A site left permanently slow after phase 2 reads `1+R+W+M` and fails; a hook rule that is skipped fails phase 2's results. **W is at least 3** (with M = 3), so that `2W != 1+M`: Task 3's zero-default mutant reads `2W+R` and must not equal the bound |

**Amended 2026-12-17 (D18, D19).** Each throwing fixture lists **two** `--allow-exit`
values, not one: a helper's throw is taken as an exit by the initializer function (the
check's) and again by the constructor that called it. `-stop` and `-hook` pass their
callbacks and classes as arguments and run their loops at the top level: a function that
reads a global binding leaves compiled code at `check.binding`, and its check would not
run as MIR. `-key` reads `=4:3..3` as planned; `-shape` and `-stop` `=22:2..2` (W = 20);
`-hook` `=46:7..7` (W = 20, R = 3, M = 3).

- `tests/jit-test/night/private-semantics.js` (existing): its double-initialization cases
  (`:64-76`) each gain a warm group over fresh objects before the second initialization
  (spec 8.3: they "stay as well", warmed). No assertion changes.
- Rust, in the `translate.rs` test module (`lower_mir_into`, `:6281`), with **a harness
  that turns the census on**: `module_with_helpers` gives `census: None` (`:4068`) and
  `lower_mir_into` passes default options (`:6297`), and `slow_census` returns at once
  without both (`compiler/src/wasm/mir/lower/props.rs:149-151`; the option is
  `LowerOpts::exit_census`, `compiler/src/wasm/mir/lower.rs:567`, `:726`). So the test
  adds a census stub function to the helpers and a variant of `lower_mir_into` that takes
  the options. Cases:
  - **an unpaired check has no arm and is counted**: parsed MIR in which a `ThrowHas`
    check's success block does not end in a hidden define lowers to a census call with
    kind 97 followed by the helper call, and no load from a site row;
  - **a paired check and its define use the same site index**, whichever is lowered
    first (*as built after review round 1:* blocks are lowered in reverse postorder and
    the check's success edges lead to the define's block, so the define is lowered first
    only where those edges are back edges; the second function is such a loop, and the
    test asserts the order the two helper calls were emitted in);
  - a `ThrowHasNot` and an `OnlyCheckRhs` check lower to the helper call with **no**
    census call.

**Red.** Rebuild `BD` first (the shell function). The five tiers: the matrix's first row.
`--allow-exit SID:PC` values are read from this red run (the helper's throw is the same
exit before and after). The hook fixture's results pass in every lane already: the helper
and the interpreter run whatever hook is installed. Rust: the first case fails (no census
call: the check is not counted before Task 3), the second fails (the check has no site
index), the third passes and is the guard for Task 3's "arm also taken for `cond != 0`"
mutant. Right reasons: no record, no pairing.

**Commit.** `test: red fixtures and shell hook switch for the presence check arm`.

## Task 2: the hook words in the host-constant block

**Goal.** The runtime publishes the address of the engine's hook word and the engine's
default callback where compiled code can load them without an engine offset; the builtin
cells move to make room; the ABI version moves in the same commit (spec 6.2, as decided).

**The layout** (read: `runtime/NightRegionShape.h:83-94`; the writes from
`runtime/NightRuntime.cpp:1797`). The block is packed up to the builtin cells: +0 the
generation, +8 and +12 the two function classes (`:1797-1801`), +16, +20, +24, +28, the
three 8-byte string-method cells at +32, +40 and +48, +56, +60, then the cells at +64. Only
+4 is unnamed, and two words are needed. So:

| Word | Before | After |
|---|---|---|
| `hostPrivHookAddrOff` (new): the address of the value inside `cx->runtime()->canAddPrivateElement` | | **64** |
| `hostPrivHookDefaultOff` (new): the address of `DefaultHostEnsureCanAddPrivateElementCallback` | | **68** |
| `hostBuiltinCellsOff` | 64 | **72** |
| typed-array class block (`NightTaClassBase`) | +304 | +312, derived |
| arguments block (`NightArgsClassBase`) | +344 | +352, derived |
| string block (`NightStrLitBase`, `strlit_slot`) and, on the Rust side, `this_cells_base` and what follows it | +360, +416 | +368, +424, derived |

Nothing behind the cells has a literal of its own: C++ derives the three bases from
`Night_hostBuiltinCellsOff` (`runtime/NightRegionShape.h:246-255`; the cells' own base at
`runtime/NightRuntime.cpp:1998-1999`), and Rust from `HOST_BUILTIN_CELLS_OFF`
(`compiler/src/wasm/mod.rs:1211`, `:1229`, `:1235`, `:1240-1241`).

**Files.**

- `runtime/NightRegionShape.h`: the two entries, `hostBuiltinCellsOff` 72, and
  `static_assert`s beside the existing ones (`:210-242`): each new offset is a multiple
  of 4; `hostPrivHookAddrOff >= hostArrayClassOff + 4`; `hostPrivHookDefaultOff ==
  hostPrivHookAddrOff + 4`; `hostPrivHookDefaultOff + 4 <= hostBuiltinCellsOff`;
  `hostBuiltinCellsOff % 8 == 0`. **No assertion on `NightTaClassBase(0)`**: revision 2
  had one that restated the function's own body (`runtime/NightRegionShape.h:246-249`)
  and could not fail; the derived base is checked against a literal by the unit case
  below (`72 + 8 * 30`).
- `compiler/src/wasm/mod.rs`, beside `:1211`: the same **offset** relations as `const`
  assertions on the generated `shape::` constants. The bases there are locals computed
  from a run-time `prop_ic_gen_base` (`:1229-1241`), so they cannot be `const`
  assertions and none is added for them; the comments at `:1208` and `:1239` (they spell
  64).
- The compiler's tests address the block with literals in the test helpers
  (`compiler/src/wasm/translate.rs:4047-4062`, `:4222-4226`): the pattern
  `64 + 8 * BC_COUNT` on **ten** lines (`:4047`, `:4049`, `:4053`, `:4055`, `:4057`,
  `:4061`, `:4062`, `:4222`, `:4223`, `:4226`), **and the bare `builtin_cells_base: 64`
  at `:4224`**, which is not of that form: left alone it would put the test helpers'
  cells on top of the two new words. All eleven become the constant
  (`HOST_BUILTIN_CELLS_OFF`, and sums from it) in this commit (test lines); grep the
  test module for a remaining `64` that addresses the block before the commit.
- `runtime/NightRuntime.cpp`, with the block's other words (`:1797-1804`): the `extern`
  declaration, and the two writes. Written unconditionally at install, before any
  compiled code runs.
- `runtime/NightRegistration.h:33`: `NightAotAbiVersion` 15 to **16**.
- The compiler needs no new `Helpers` field: the arm of Task 3 addresses the words as
  `self.h.prop_ic_gen_base + shape::HOST_PRIV_HOOK_*_OFF`, as the generation word is
  addressed today (`compiler/src/wasm/translate.rs:523`;
  `compiler/src/wasm/mir/lower/construct.rs:127`).

**An unwritten block.** Zeroed words would make the arm load address 0 and compare what
it finds with a recorded default of 0. No test for that is added to the arm (it would be a
fourth compare on every check for a state that cannot occur): the words are written at
install with the function-class words that compiled code already trusts, and a runtime
that does not write them has another ABI version and is refused
(`runtime/NightLayoutTable.h:596-601`). A failed install returns false to the shell
(`runtime/NightInproc.cpp:328-333`, `shell/nightshell.cpp:274-276`); that no compiled code
runs after it was read at those two places and not traced further.

**Red test first.** One new case in `tests/runtime/layout_table_test.cpp` (the program is
engine-free and includes runtime headers directly, `:22`), written against constants that
exist today so that it needs no stub: the builtin cells start at 72, a multiple of 8;
every pre-existing named word of the block before them ends at or before 64; `NightTaClassBase(0)` is
`72 + 8 * 30`. `scripts/test-layout-table.py:14`: `EXPECTED` 106 to **107**
(**amended 2026-12-16, D15: PR 2's Task 8 added a case, so 107 to 108 here, the red line
reads `107 passed, 1 failed` and the green line `108 passed`, also in Task 4 below**).
Red: the program prints `layout-table tests: 106 passed, 1 failed`, the script
`layout-table: FAILED (exit 1)`. Right reason: the cells are at 64 and nothing is
reserved. This is a test of layout values, not of behaviour; the behaviour is Task 3's
(D10).

**Green check.** Rebuild `BD`, new record. `python3 scripts/test-layout-table.py "$BD"`:
`layout-table: 107 passed`; the version-mismatch case
(`tests/runtime/layout_table_test.cpp:1390`) still refuses. `cargo test --workspace
--locked`: totals unchanged (the lowered-body tests that read block addresses follow the
constant). The five tiers: the matrix's first row, unchanged: nothing reads the words
yet, and every existing reader of the builtin cells and the three blocks behind them
found them at their new places (a wrong derived base fails the tests of typed arrays,
`arguments` and string literals across the suite). The differential smoke, status 0.

**Kills (shown now).**

| Mutant | Killed by |
|---|---|
| the cells left at 64 with the two entries present (overlap) | the C++ `static_assert`: the runtime does not build; with that assertion removed, the Rust `const` assertion: the compiler does not build; each shown once |
| the cells moved to 68 (misaligned) | both assertions, and the unit case |
| `NightTaClassBase` derived from another constant (for example the old 64 as a literal) | the unit case's `72 + 8 * 30` |
| `builtin_cells_base: 64` left in the test helpers | no build failure; a lowered-body test that reads a builtin cell's address, if one does; else review, and the grep above. Stated, not claimed as a kill |
| one side's literal changed alone | not constructible: both sides read one header (`compiler/build.rs:145-210`); stated, not shown |

**Commits.** `test: the host block reserves two words before the builtin cells` (red),
then
`feat: publish the private-element hook word and the engine's default in the host block; NightAotAbiVersion 16`.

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
- the arm, for `cond == 0` with a pair: tags (object, symbol); the hook rule: load the
  hook word's address from `prop_ic_gen_base + HOST_PRIV_HOOK_ADDR_OFF`, load the word,
  load the recorded default from `prop_ic_gen_base + HOST_PRIV_HOOK_DEFAULT_OFF`; unequal
  is a miss; `row.old == shape(obj)` and `row.key == key` on
  `private_define_row(define)`; then `self.edge(inst, 0, &[boxed false])`. It writes
  nothing. On a miss, and for an unpaired `ThrowHas`: `self.slow_census(inst)`, then
  today's call. `cond` 1 and 2 are untouched.

**Red tests.** Task 1's, and one added red here to the paired case of the Rust test: the
arm's first two loads are from the constant addresses `HOST_PRIV_HOOK_ADDR_OFF` and
`HOST_PRIV_HOOK_DEFAULT_OFF` (the test helpers' base is 0,
`compiler/src/wasm/translate.rs:4204`), and they precede the row compares. Red: no such
load.

**Green checks.** The Rust tests (all cases). The five tiers: the matrix's second row.
`--dump-mir` of the fixtures is byte-equal to PR 2's head (no MIR change): diff them.

**What shows that the right words were published** (the compiled lane only; the
interpreter lane installs no environment, `shell/nightshell.cpp:272-277`). It is
`private-check-hook.js`'s bound in tiers A and B: phase 3 reads 0 slow calls only if the
arm loaded the real hook word through the published address and found it equal to the
published default, and phase 2 and phase 4 read all slow only if it loaded the **live**
word. The same file's results in tier C show the hook's behaviour where nothing is
published.

**Kills (shown now).**

| Mutant | Killed by |
|---|---|
| key compare dropped | `private-check-key.js`: no `TypeError` on `new A(o2)` |
| shape compare dropped | `private-check-shape.js`: no `TypeError`, `#x` reset to 0 |
| hook rule dropped | `private-check-hook.js`: the refusing hook is skipped (phase 2's results) |
| the runtime publishes another word's address (the generation word's) as the hook word | `private-check-hook.js` in A and B, by its census bound only (results stay correct: every check goes to the helper). Derived per phase, not run: the arm compares the generation's value with the default in every phase, so no check hits: W, R, W, M. The count reads `2W+R+M` (every execution slow) against the expected `1+R+M`. The two values (the generation's and the default callback's) are recorded with this mutant's run: both are small integers in the wasm32 build, and were they equal the checks would hit and the bound would not kill |
| the runtime publishes 0 as the default | **its own witness**, `private-check-hook.js` in A and B, by the census bound only. Derived per phase, not run: (1) the live word is the engine's default, not 0: all W slow (expected 1); (2) the refusing hook is not 0: R slow, results correct; (3) the default again: all D = W slow (expected 0); (4) the null hook's word **is** 0 and equals the published 0, so the arm answers from the warmed row over fresh receivers: 0 slow (expected M). The count reads **`2W+R`** against the expected **`1+R+M`**. The results do not differ (with a null hook the engine calls nothing, so an inline `false` is what the helper would return), so the bound is the only killer, and **it kills only if `2W != 1+M`: W = 2 with M = 3 would pass.** The fixture's W is therefore fixed above `(1+M)/2` (any W of 3 or more with M = 3), and the header says why |
| the runtime publishes the two words exchanged (+64 the default callback, +68 the hook word's address) | `private-check-hook.js` in A and B; **the failure mode is recorded from the run, not claimed here.** The arm's first load then takes the callback's value as a linear-memory address and reads through it. Predicted, not run: in the wasm32 build a function's value is a table index, a small number inside linear memory, so the read does not trap but returns unrelated bytes, which are compared with the hook word's address and differ: every check is slow, `2W+R+M`, results correct. A trap, a wrong result or another count is equally a kill and is reported as observed; a pass is reported as a survivor with what the load returned |
| the arm loads the two words from each other's offsets | the Rust test; and the same fixture |
| the default recorded by reading the word at install instead of by name | **survivor, covered by review**: a test cannot install a hook before the tier is set up |
| pairing returns another define's row | results stay correct by design; only a slow-call bound may change: shown and reported as such |
| the arm also taken for `cond != 0` | `private-check-in.js` or an existing `ThrowHasNot` fixture; else the Rust test's third case |
| unpaired `ThrowHas` not counted | the Rust test's first case |

**Commits.** `test: the check arm loads the published hook words` (red), then
`feat: answer a paired ThrowHas check from its define's row`.

## Task 4: mutants, verification, measurement

Mutants: any of Task 2's and Task 3's tables not yet shown; report per mutant as in PR 2.
All evidence below is taken after the last mutant's restore check, under a new provenance
record.

Verification: the nine lines of PR 2's Task 7, with these differences:

- Rust totals plus this PR's tests; `layout-table: 107 passed`; `test-build-level.py`
  `ran 24 of 24`;
- **`bash -n scripts/run-night-tests.sh`** (Task 1 edits its hooks probe), and
  `actionlint` if available;
- night tests: N = PR 2's N plus 5, K = PR 2's K plus 4;
- the differential smoke compares the five new files in both lanes;
- the snapshot flow is run again (the ABI version moved and the block's layout changed),
  with the call-form program extended by a loop in `main()` that constructs a
  private-field class of the initializer-function form often enough to be compiled, and
  by one double initialization whose `TypeError` it prints: **the arm then runs in the
  shipped module after activation**, against words the restored runtime published;
- the no-change gate reads **empty** for both facts and MIR text (spec 8.5): the adapted
  script with its hint mask off, `OLD_BUILD` PR 2's head (a build of it: `BD` of
  `private-define-inline`, re-recorded) and `NEW_BUILD` this head.
  - **Manifest: the list at PR 2's head**, not the `3a3e6b6` list of PR 2's Task 7:
    `git ls-tree -r --name-only <PR 2's head> -- tests/jit-test | grep '\.js$' | LC_ALL=C sort`
    (N2 lines; the script must print that count and it must equal PR 2's N). With the
    inherited list, PR 2's 15 to 18 new fixtures, the ones that exercise the define
    this PR pairs with, would not be compared.
  - **Space, before the two builds are used together.** The gate needs the build of
    PR 2's head and the build of this head at the same time, beside `BASE`: with the
    directory of `census-tooling` removed that is three directories (about 5.7 GB in
    all). Before the run: `df -h /home/user` and `du -sh` of each of the three; if PR 2's
    directory has to be remade (about 1.9 GB) the free space must be at least 4.9 GB
    before the configure, and in every case at least 3 GB must be free once both exist.
    The gate's own output (two dumps and two logs per program, N2 programs) is written
    under `/home/user/nm-logs/slice2/` and its size is read with `du` after the first
    program and multiplied before the full run. If the space is not there, stop and tell
    the coordinating session with the figures; do not delete `BASE`, do not point one
    directory at two trees, and do not compare against saved outputs of a build that no
    longer exists unless they were taken under a provenance record for PR 2's head.
  - **Addresses in the MIR text.** This PR moves every region behind the host block by
    8 bytes (Task 2), so any run-time address printed in the MIR text differs between
    the two builds. Today exactly one token is such an address: the method cell of
    `method.load` (`method_cells_base`, derived behind the block,
    `compiler/src/wasm/mod.rs:1667`, `:1687`). **The inherited mask cannot be used as it
    is**: its `sed` (`/home/user/nm-logs/1b-plan/r5/nochange-1b-r5.sh:84`) replaces any
    decimal address with `CELL` and the script then counts replacements on the new side
    only (`:85`), so a cell that moved by 16 bytes, or by 0, passes. The copy for this
    PR does this instead, per program, **before** masking:
    1. extract the address token of every `method.load` line of the old and of the new
       MIR text, in line order, with the same anchored pattern (the indent, the
       optional result, the mnemonic, the operand, then the decimal token);
    2. require the same number of tokens on both sides (else
       `nochange: <prog> method.load lines <o> -> <n>`);
    3. pair them by position and require `new - old == EXPECT_SHIFT` for every pair,
       with `EXPECT_SHIFT=8` for this PR; a pair that differs fails the program with
       `nochange: <prog> method.load cell <old> -> <new>, moved by <d>, expected 8`;
       the pairs are kept in a file per program and their total is printed;
    4. only then mask both sides to `CELL` and compare the text, so that a `method.load`
       line that differs in anything but its address still fails as "MIR differs".
    These four steps are a change to this PR's copy of the script only (a new sha256,
    its text posted, D13); PR 2's run in its Task 7 keeps the inherited mask, because
    nothing there fixes a displacement to expect. With `EXPECT_SHIFT` unset this copy
    refuses to run. "Empty" therefore means:
    empty after that one mask, **with every masked pair shown to have moved by exactly
    8**. A displacement that is uniform but not 8 means the block's own base moved
    between the two builds: a finding to explain in the PR, not a new `EXPECT_SHIFT`
    chosen to make the run pass. The worker then stops and reports to the coordinating
    session the pairs, plus one address that does not depend on the block layout, read
    from both builds, so that the base's own move can be separated from the layout's 8
    (the displacement control below would then read `d + 8` for that displacement `d`,
    not 16). If the diff shows another address token, it is **not**
    masked ad hoc: name the instruction, add the same pair check and mask anchored on
    that instruction's line, print the pairs for the PR, and report the new mask in the
    description. A difference that is not an address shifted by exactly 8 is a finding,
    not a mask.
  - Negative controls for this run, each of which must fail and is recorded:
    - the script's `NOCHANGE_DOCTOR` (`<prog>|out|<sed script>`; it edits the new side's
      log before the pair check and the mask, the 1b script's lines 63-75) on one MIR
      line of one of PR 2's fixtures (it shows the new manifest entries are compared);
    - **the displacement control**: `NOCHANGE_DOCTOR` on one program that has a
      `method.load` line, with a `sed` script that rewrites that one line's address from
      the value `A` the clean run recorded for the new side to `A + 8` and changes
      nothing else (both numbers written out in the script; the pattern is plain `sed`,
      as the doctor runs it). The cell then stands 16 bytes from the old side's. The run
      must fail on that program with `moved by 16, expected 8`. With the inherited mask
      this control passes, which is the defect; if it fails with "MIR differs" instead,
      the pair check ran after the mask or not at all.

Census of the timed programs: PR 2's rules and stamp-block expectations, plus for every
program each check site as
`--site js.rt.checkprivatefield:throwhas=14100000:1..141000` (two sites for the 2N
programs, one for Lpriv and P5priv; PrivSum's `ThrowHasNot` reads are a different record
and are not counted). More than 1% slow on any site stops the work and goes to the user.

**As run (2026-12-17, D20, D21).** P5priv's define stays expected all slow (spec 8.4 as
amended; issue #106), so its line is restated as in PR 2 and its check is held to the
common bound: 2 slow calls of 14,100,000, as the spec's amendment projected. **The 1% rule
fired once**, at `2eba6dc`: W3priv's first check site and Lpriv's only one read 14,100,000
slow calls of 14,100,000 while their defines hit. The cause was a defect in Task 3's
pairing (it compared value ids; D21), fixed red first in two more commits; at the head
every check site of the seven programs reads 1 or 2 slow calls.

Timing: the same harness, variants base, PR 2's head and this head. **The threshold is
1.25, the parent spec's gate**: the median over passes of per-pass
`best(Priv) / best(Pub)`. Above it the PR is not reported ready: return to the user with
the table (the spec calls 1.25 a target pending measurement; 1.05 to 1.12 is its guess).

### PR 3: description

"Stack: 3/3, depends on #2. Part of #53." Production and test lines apart, against the
spec's 70 to 100; **ABI:** 15 to 16 and why (two words in the host-constant block, the
builtin cells and the three blocks behind them 8 bytes further; no helper signature
change); the hook rule as decided, with D1's outcome and D10 (a coordinator default, named as
such); that MIR text and facts are
unchanged; fixtures, mutants, survivors; verification totals; under "Measurement": the
census and Priv/Pub against 1.25, with PrivSum/PubSum for the read-side follow-up. No
closing keyword next to #53: reads and writes remain (spec 10).

---

## Estimates

Lines are this plan's estimates from the anchors above and the prototype
(`scratch-variants.diff`: 46 lowering, 40 helper, 27 populate lines). "Rev 1" is the
figure of this plan's first revision.

| PR | Task | Production lines | Test and tooling lines | Rev 1 |
|---|---|---|---|---|
| T | T1 checker | 0 | 75 tool; 95 tests; 1 (`EXPECTED`) | 75; 80 |
| T | T2 record, runner | 10 compiler | 35 runner; 65 tests | 10; 30; 45 |
| 2 | 1 red | 0 (an 8-line stub) | 15 to 18 night files, about 600; Rust 35 | the same; Rust 30 |
| 2 | 2 signature, row constant, ABI bump | 30 | Rust 15; the call-form program (evidence) | 22 |
| 2 | 3 allocator, case 1 | 77 to 92 | Rust 55 | 85 to 100; 45 |
| 2 | 4 collector rules, populate | 95 to 112 (the accessor and the wider signature are about 8 of it; no test-only code) | C++ 30 | 90 to 105, plus 30 for the switch |
| 2 | 5 hint, case 2 | 85 to 100 | Rust 115; 4 to 5 directive lines | 85 to 100; 110 |
| 2 | 6 mutants, fixtures | 0 | about 90 in existing files | 60 |
| 2 | 7 verification | 0 | evidence only (three scripts outside the repository, about 30 lines each changed or new) | evidence only |
| 2 | 8 the pre-check (**added 2026-12-16, D15**) | about 20 (as committed: 41 lines added and 3 removed in four runtime files, net 38; 23 of the added lines are comments) | C++ 32; one fixture, 12 lines added and 8 removed | none |
| 3 | 1 red | 0 | 5 night files, about 220; `private-semantics.js` 15; shell function 30; Rust 60 | 200; 30; 45 |
| 3 | 2 hook words | 25 to 35 | C++ case 15; 11 test literals | 25 to 35 |
| 3 | 3 pairing, arm | 45 to 60 | Rust 15 | 45 to 60; 0 |
| 3 | 4 verification | 0 | evidence only | evidence only |
| 3 | as built (2026-12-17; D22) | 192 added and 23 removed in six compiler and runtime files: 121 lines of code, 65 comment-only, 6 blank. Task 2: 56 added, 5 removed. Task 3 and the pairing fix: 136 added, 18 removed, of which the 18 removed and about 20 of the added are PR 2's define arm moved into two helpers the check shares | Rust 518 added, 14 removed (five tests and their two readers of the lowered body); six night files, 284; `private-semantics.js` 11; C++ case 41; shell function 44 (inside `NIGHT_TEST_HOOKS`); 4 script lines | |

Totals: PR T about 10 production lines and about 270 of tooling and tests (110 maintained
checker and runner logic, 160 tests), against the spec's "about 10 + 170": 1.6x, inside
2x (D7). PR 2 about 307 to 354 production lines over eight tasks: 287 to 334 for Tasks 1
to 7 (spec 240 to 320; rev 1 had 282 to 327) and about 20 for Task 8, added after approval
(D15). PR 3 about 70 to 95 (spec 70 to 100); as built 121 lines of code among 192 added
lines, 1.3x the estimate's upper end by code lines (D22). Task counts: 2, 8, 4 (the
spec's 2, 7, 4 and Task 8). Task 5 has four commits and two red steps; it is still one
task (D12).

## Deviations and open points

None is adopted silently. "Decision needed" names who decides. Points marked **for the
user** are in the report of this revision; points marked **coordinator default** were
reported to the user by the coordinating session and are not user decisions.

- **D1. Decided by the user (spec 12 item 12): the two hook words live in the
  host-constant block.** The spec's "context state that compiled code already reaches"
  does not exist: the compiler has no constant for the state pointer's offset in
  `JSContext` (its only two `JSContext` offsets are the zone and the realm,
  `compiler/src/wasm/mir/abi.rs:268-269`), and the property-cache base is a patched
  absolute address (`compiler/src/wasm/mir/lower/props.rs:6-16`). The words are at +64
  and +68, the builtin cells move to +72 (PR 3 Task 2). Spec 6.2, 3, 5.6 and 9 were
  edited for it.
- **D2. No census run under an active `--mir-stress`, as well as under `--pipeline
  baseline`.** Spec 8.1 item 4 skips baseline only and leaves stress as "not known". Run:
  the repository's one census fixture fails its bound under `--pipeline mir --mir-stress
  3`. That is one fixture at one setting: it does not show that every bound fails under
  every stress value, so the skip is **a proposed reduction of coverage**, scoped to
  values above 0 (`--mir-stress 0` is checked). Plain execution and the `mir-has` checks
  still run in that tier. **Decision: the reviewers of PR T**, reported to the user in its
  description.
- **D3. Decided by the user (spec 12 item 13): no test-only switch and no second runtime
  library.** "A collection inside the fill" is recorded as not buildable from JavaScript
  (`/home/user/nm-logs/slice2/plan-step0/gc3.js`, `gc4.js`, `gc5.js`). The fill rule is
  tested by the truth-table unit test of the pure predicate; "generation test dropped" is
  a survivor at the JavaScript level, covered by that test and by review. Spec 3, 8.2, 11
  and 12 were edited for it.
- **D4. `"Prepare"` was not reachable with `startgc`.** Spec 8.2's teardown row asks for a
  collection left in its prepare phase; `startgc(1)` on a retained heap leaves `"Mark"`.
  The fixture uses `"Mark"`. That is a weaker control and a different phase: marking has
  already begun, so it does not exercise "the engine reaches the start of marking after
  the runtime's state is gone". **The prepare-phase teardown of spec 5.7 is unverified by
  any test**; it stays covered by review. The in-progress fixture is not affected (it
  needs any unfinished collection).
- **D5. `AGENTS.md` links no gates document.** The task brief and org.md ("Hosted CI cost
  during PR review") expect one. Nothing here dispatches hosted CI by hand.
- **D6. The record of a hidden define drops `.ranges`.** Spec 8.1 item 1 gives the record
  as `js.rt.initelem:hidden`; the op's mnemonic is `js.rt.initelem.ranges` when its RANGES
  duty is set (`compiler/src/mir/print.rs:421`). One record for both, so that `--site`
  arguments match every hidden define. A clarification, decided at PR T's review.
- **D7. PR T's tooling and test lines are about 270 against the spec's "about 170".** The
  runner's cases (lane configuration, the skipped tiers, the argv, a failing census run)
  and the usage and live cases the review asked for account for it. 1.6x.
- **D8. The checker joins slow-call lines only when a `--slow` or `--site` rule is
  given.** Otherwise the commit between T1 and T2, and any old log, would fail on lines
  without a block. Fail-closed where a rule reads them.
- **D9. The fill predicate gets a header of its own** (`runtime/NightSiteRows.h`); the
  spec says "an engine-free runtime header" without naming one.
- **D10 (coordinator default, reported to the user 2026-12-16, no objection received; the
  user's Gate 2 approval of this plan covers it). "The published address reads the
  default after install" is shown one task later, by the hook fixture in Task 3, not by
  a check of its own in Task 2; no new accessor.** Spec 9 (PR 3 task 2) asked for "a
  C++-level check" in that task. With D1 and D3 together there is no place for one: the
  block is reachable only through `RtEnv`, which is file-local to the runtime
  (`runtime/NightRuntime.cpp:8195`); the test-hooks flag does not reach the runtime; and
  the interpreter lane has no block. Task 2 is verified by the offset assertions on both
  sides and a unit case of the layout values; publication is shown in the compiled lane
  by `private-check-hook.js`'s bound once the arm reads the words. **This is not a user
  decision.** The user was asked twice and did not pick; the coordinating session told
  the user that it proceeds with the recommended default unless they object, and none
  was received. It is recorded as spec 12 item 14 in those words, and spec 9 is edited to
  match. The alternative that was not taken, for the record: one always-compiled runtime
  accessor (about 6 lines and a declaration) and a `"state"` mode in the shell function
  (about 10 lines, AOT lane only), which would verify Task 2 by behaviour on its own. If
  the user objects before or at Gate 2, that alternative is added to PR 3 Task 1 and
  Task 2 and the plan goes back to review for it.
- **D11. The ABI bump and the row's key constant are in PR 2 Task 2, not Task 3.** Spec 9
  puts "the row constant with its ABI bump" in task 3 and the signature in task 2; the
  review showed that this leaves one commit with a changed helper signature at the old
  version. Everything the version covers is now one commit. The task count is unchanged;
  about 8 production lines move from Task 3 to Task 2. The spec's task list was not
  edited (it is not one of the user's decisions).
- **D12 (for the user). Task 5 has two red steps**, and the hint's `mir-has` directive is
  added there, not in Task 1. Spec 9 says "first the round-trip and negative tests,
  failing; then the rest". The negative and structural tests cannot fail for their own
  reason before the syntax exists, so the syntax goes in first. **With it, PR 2 is at
  org.md's limit of seven tasks while one of them holds four commits**, and its Step 0
  still has two items with real work (0.5, 0.6). org.md ("Proportion") makes a plan past
  about seven independently verifiable steps a point to tell the user before review
  ends: this is that notice. The plan keeps seven tasks (the spec's count) and does not
  split PR 2; the alternative is to move the hint's syntax (Task 5's first two commits,
  about 25 production lines, no behaviour) into a mechanical PR of its own ahead of
  PR 2.
- **D13 (coordinator default, reported to the user 2026-12-16, no objection received; the
  user's Gate 2 approval of this plan covers it). Three evidence scripts live outside
  the repository, with their hashes recorded and their text posted in the PR**, beside
  the existing `timeS.sh` and `analyzeS.py` in `/home/user/nm-logs/slice2/`:
  `stamp-blocks.py` (per block stamp counts and absence), `nochange-s2.sh` (the 1b gate
  adapted) and the extension of `analyzeS.py`. None is written yet; each has red controls
  named in Task 7 (and PR 3 Task 4 for the displacement check). They are not committed,
  like the timed programs themselves (spec 8.4). Because they decide two stop conditions
  and one gate, **each script's sha256 is recorded in every evidence log and provenance
  record of a run that used it, and its full text is posted with the PR** (Task 7, "The
  evidence scripts are part of the evidence"). **This is not a user decision**: the user
  was asked twice and did not pick, and the coordinating session told the user that it
  proceeds with this default unless they object. If the user or the reviewers want the
  per-block rule in `tools/census-check.py`, it is a third task for PR T and goes to the
  user. Closed by #113: the gate, the analyzer, the timing script and the timed
  programs are in the repository; `stamp-blocks.py` and the one-off launchers stay in the
  evidence archive (#53).
- **D14. The allocator has two tests in two tasks.** Spec 9 task 1 says "the allocator's
  Rust test of 5.1 failing". The unit test of the map is red in Task 1; the lowering-level
  test with four distinct indices needs the helper's site argument and is red in Task 3.
- **D15 (user decision, 2026-12-16: "Skip the refill"). PR 2 gets an eighth task after
  its first measurement: the helper's pre-check (Task 8; spec 5.5 step 0, 5.9, 8.4, spec
  12 item 15).** Task 7 at `da1062e` passed its stop conditions for Priv/Pub (median
  1.418) but found P5priv's define site all slow and the program slower than the base;
  spec 8.4's "a site that can never fill ... none is expected" was false for it, and spec
  5.9's guess for a populate (under 10 ns) was about four times too low. The user chose
  the smallest change: no refill of a row that already holds the define. Consequences
  recorded here: (a) **PR 2 is past org.md's seven-task limit by one task**; the user
  added the task, and it is one predicate, one call and one unit case; (b) P5priv's census
  line is **expected all slow** in PR 2 and is reported, not a stop; (c) "never skip" is a
  timing-only mutant survivor; (d) the unit-case count is 107 at PR 2's head, so PR 3
  Task 2 goes 107 to 108; (e) a define whose populate is *refused* (a dynamic slot) still
  pays the samples and the populate's tests on every call, which this decision does not
  change; (f) `private-define-key.js` was extended by one construction so that "the
  predicate ignores the key" is killed by a fixture and not by the unit case alone.
- **D16 (user decision, 2026-12-16: "Keep, record why"). The `Ty::Ctor` arm of
  `ctor_private_entry` stays as a recorded mutant survivor** (spec 5.2, amended; spec 12
  item 16). Mutant m7a of Task 5 survives every test and Task 6's seven fixture attempts
  (`/home/user/nm-logs/slice2/pr2/task6/ctor-form/NOTES.txt`): a class constructor is
  never inlined (`compiler/src/wasm/mir/build/calls/inline.rs:484-485`), so the check
  before a row entry's define is a fence in a standalone body with no `Ty::Obj` slot
  (`build/calls/emit.rs:162-169`) and demotes the receiver to the `Ty::Val` form
  (`build/exits.rs:9-25`); the `Ty::Ctor` form reaches the function only in an inlined
  initializer function, whose private is no row entry. No code change.
- **A stale comment in `NightAddPropCheck`, corrected in code review round 1**
  (`runtime/NightRuntime.cpp:7874` at `f3090ae`: "A keyless sentinel never seeds
  SLOTS"). The compiler does seed SLOTS on a keyless construct-time word
  (`compiler/src/wasm/mir/stamp.rs:93-98`); P5priv's word `c0030000` is one. The
  function's behaviour is unchanged by this PR: the PR adds a comment at its D6 branch
  (Task 5) and round 1 rewrote the stale one to say what is true.
- **D17. Recorded survivor: "RANGES dropped from case 1's mask"; there is no
  `private-define-mask-ranges.js`** (spec 8.2 allows it; Task 6 logged the survivor,
  `/home/user/nm-logs/slice2/pr2/task6/RESULTS.txt` line `t4`; the Rust test
  `hidden_defines_lower_to_distinct_site_rows` requires the full mask). The fixture needs
  a plain object whose word has RANGES and neither SLOTS nor CLOSED at a warmed define.
  Looked for again in code review round 1 (2026-12-16), by reading, with this result:
  - `NightSetConstructingSentinel` (`runtime/NightObjectWord.h:140`: RANGES and TYPES, no
    SLOTS) is called at one place, `runtime/NightOps.cpp:711`, when a sized construct
    (`nSlots` given) arrives with `stampWord == 0`. No compiled caller sends that pair:
    `New` passes `typed_alloc_word`, which always has SENTINEL and SLOTS
    (`compiler/src/wasm/mir/stamp.rs:51-55`, `:98`; MIR `build/op_misc.rs:128-139`,
    baseline `codegen/op_control.rs:80-91`), and `SuperCall` passes `(NO_NSLOTS, 0)` in
    both tiers (`build/op_super.rs:75-77`, `op_control.rs:80-81`), which is not a sized
    construct. The branch is unreachable from compiled code.
  - Every other word with RANGES starts with SLOTS (the two words above; the snapshot
    tool's stamps have SLOTS and no RANGES, `nightmonkey/src/main.rs:531`), and SLOTS is
    cleared only by `NightClearSlotsBit`, which only the add check calls
    (`runtime/NightRuntime.cpp:7880-7966`). Every add that reaches the add check also
    stores the slot through the engine's `initSlot`, whose store hook clears RANGES
    (`vm/NativeObject.h:1435-1437`, `vm/ExternalCompilerHooks.cpp:73`; under a vouch the
    mask is RANGES alone, `runtime/NightRuntime.cpp:2382`). Compiled adds never clear
    SLOTS: with SLOTS set they hit only a predicted slot and otherwise call the helper.
  - The array allocation word (`key | TYPES | RANGES`, `compiler/src/wasm/mod.rs:1461`)
    has the bits, but an array is not a `PlainObject`, so its define is not vouched and
    its shape never fills a row (`night_runtime_init_elem`): the arm's shape compare
    fails before the mask is read.
  So no receiver reaches case 1's mask test with RANGES and without SLOTS, and the mutant
  is equivalent in results today. It stays a survivor; no additional fixture or mutant
  run was made for it during round 1 (Task 6 ran the mutant itself).
- **D18. A throwing fixture of PR 3 lists two `--allow-exit` values, not one** (Part 3
  Task 1; spec 8.3). The helper's throw is taken as an exit twice: by the initializer
  function, at the check, and by the constructor that called it. Both are read from the red
  run, as planned for the one.
- **D19. The `-stop` and `-hook` fixtures pass their callbacks, logs and classes as
  arguments and loop at the top level.** A function that reads a global binding takes a
  `check.binding` exit, and a check behind it does not run as MIR; with the plan's literal
  form the bound would have counted nothing. `private-semantics.js` gained its two warm
  groups with two assertions about them (11 lines); no existing assertion changed.
- **D20. One instruction's two helpers are shared by the define's arm and the check's arm**
  (`private_operands`, `private_row_hit`, `compiler/src/wasm/mir/lower/props.rs`): the tag
  tests and the two row compares of PR 2's `private_define_inline` moved into them, with
  the same emitted operations (PR 2's lowered-body tests pass unchanged, and the no-change
  gate compares MIR text and facts, not wasm). `CHECK_THROW_HAS` names the condition 0 in
  one place for the arm and the record. The plan named one new function beside the arm.
- **D21 (reported to the coordinating session). The pairing of Task 3 compared value ids,
  and the census's 1% rule caught it.** At `2eba6dc` W3priv's first check site and Lpriv's
  only one read 14,100,000 slow calls of 14,100,000 with their defines hitting: where the
  receiver is typed (the inlined field form after a public field), the builder gives the
  check and the define each a `box` and `weaken` copy of it, two ids for one value, and
  `paired_define` left the check without an arm. Results were never affected (the pairing
  proves nothing, spec 6.1). **What followed departs from the plan's stop rule.** The rule
  says a site above 1% stops the work and goes to the user. The work did not stop: the
  cause was this PR's own defect against spec 6.1 ("the same receiver and key values"), it
  was fixed in the PR, red first, and the user was told afterwards, with the counts. **Ruling
  (2026-12-18, the design accepted by the user).** The fix stays. The handling was a breach
  of this plan as written: the rule had no exception, so the work was to stop and go to the
  user, and at least a notice with the counts was owed before `946d510`, the first commit
  after the firing. No rework follows: the cause was this PR's own defect against spec 6.1,
  a red test preceded the fix, and the census was run again in full with every site inside
  its bound (the census record above). Later plans write their stop conditions as
  `AGENTS.md` "Stop conditions in plans" says; a plan that marks such a condition `premise`
  lets a defect like this one go on after the notice, and one that does not stops. The fix:
  a Rust case and a sixth night file, `private-check-typed.js` (`=40:1..1` twice; red: 40
  slow calls at the first site), then `paired_define` follows each operand through `box` and `weaken`.
  **Task 4 therefore has two code commits**, and spec 6.1 and 8.3 are amended. None of the
  plan's fixtures could see it: all five use the initializer-function form, whose receiver
  is an untyped `this`.
- **D22. PR 3's size.** Before review, 121 lines of code among 192 added production lines
  (65 comments); after review round 1, 123 among 197 (68 comments). Against the estimate's
  70 to 95 that is 1.3x by code lines, inside org.md's 2x. The
  excess is the shared helpers' signatures and documentation (D20), the copy-following
  closure (D21, 10 lines) and four `const` assertions in two languages.
  **The tests grew far more, and that was not reported when it happened.** The plan
  estimated 75 lines of Rust tests; `translate.rs` has +558 -14 after review round 1, about
  7 times that. The 526 lines of the new block are two readers of the lowered body with
  their MIR helper (306 lines: `lower_checks`, which lists helper calls, slow-call counts
  and row addresses, 93; `check_mir`, 14; `check_arm_guards`, which spells the arm's guard
  chain, its miss paths and whatever on the way writes or calls, 199) and five tests with
  their doc comments (220 lines; the unpaired case has five MIR variants). The plan's
  estimate assumed assertions on call counts; reading guards, operands and stores off the
  body is what the review asked the arm's test to do. Org.md's growth rule (past about 2x:
  tell the user and get a decision) applied and is reported here late.
- **D23. Recorded survivors of PR 3** (corrected in review round 1). (a)
  "`builtin_cells_base: 64` left in the test helpers" (Task 2; predicted): no test reads a
  builtin cell's address through it. Its log reads `190 passed, 2 failed`; the two are the
  cases Task 1's red commit left failing until Task 3 (the unpaired-check case and the
  same-site case), so the mutant caused no failure beyond its red baseline. (b) "the
  default recorded by reading the word at install instead of by name" (Task 3;
  predicted): tiers A and B pass, 189 of 189 (the mutants ran in those
  two tiers only, not in all five); review covers it. **Three** of Task 3's mutants were
  killed at `2eba6dc` by Rust tests only, as the plan allowed: "the arm also taken for
  `cond != 0`", "unpaired `ThrowHas` not counted" and "pairing returns the first hidden
  define" (the Rust same-site case). The last one is no longer Rust-only: D21's fixture,
  added after that run, has two hidden defines in one constructor, and at `ba4ca0b` the
  mutant fails `private-check-typed.js` in A and B as well (its second check site reads 40
  slow calls of 40). "No fixture's bound changed under it" was true of the five original
  fixtures only.
- **D24. PR #107 (PR 2) was merged to `yurt` while PR 3 was being built** (squash,
  `6abbacb`, 2026-12-17). Until `25ff382` the branch started at `d4d8558`, PR 2's head, with
  nothing rebased or merged. `2bfea91` then merges `6abbacb` into the branch, so the PR
  targets `yurt` directly: it follows #107 (merged) and is no longer a stack. The merge
  changes no file: `6abbacb`'s tree equals `d4d8558`'s and `2bfea91`'s equals `25ff382`'s
  (`git rev-parse <commit>^{tree}`), so `git diff 6abbacb...HEAD` is the diff that was built
  and measured against `d4d8558`, and the evidence recorded at `9f2ed37` carries.
- **Open: where the hint's text goes in the op's line** (`, entry L<K>, <i>` here). The
  spec fixes only that it is printed and parsed.
- **Open: spec and plan commits.** They are on `slice-2`; which PR carries them is the
  coordinating session's call. `BASE` depends on that worktree staying at base code
  (the re-check before each part's first use shows it).
- **Closed: deleting `/home/user/nm-engine/build-p1b`.** The user authorized it; the
  coordinating session deleted the directory and remade it in place on 2026-12-16
  ("Engine builds and their provenance"). No sibling directory, no tighter disk limit.
- **The seven-task limit of PR 2** is D12, for the user; the eighth task is D15.

## Not verified by this plan

- No cargo command and no build was run: every Rust and C++ statement is from reading.
  Base test totals are 1b's records at its head, to be re-recorded in each part's first
  step.
- The fixtures were not run; counts in the tables and both expected matrices are
  derivations. Fixtures the spec marks *not run* stay so until Task 1 of each part, and
  the ones that may not exist (`-mask-ranges`, `-foreign-key`, `-word-range`) are named
  with their fallbacks.
- That a restored rebuild reproduces a build directory's hashes on this machine (the
  mutant rule rests on it; checked in each part's first step, with a fallback).
- The exact argparse messages of T1's red run, and that a wrong-arity caller makes the
  strict run of the call-form program fail (both predicted).
- That the word assertions of the new word files hold under `--pipeline baseline` and
  `--mir-stress 3` (the precedent is `private-vouch.js`).
- That a failed environment install is followed by no compiled code (read at two call
  sites only).
- The object-literal fixed-slot count (Step 0.6) is a prediction from memory of the
  engine's allocation kinds; no engine source was opened for it.
- Whether an initializer function is inlined into its constructor at the MIR level, and so
  whether a fixture's "one site" is one executing site among several lowered copies, was
  not traced; `--site` counts executing sites only, and Step 0.8 checks the join.
- Of the `ff:` sources, only `frontend/BytecodeEmitter.cpp:11730-11750` was opened (in
  `/home/user/ffwork/ff`, not compared with the release); of the engine headers, only
  `include/js/Context.h:88-101`, `include/js/HeapAPI.h:460`, `include/js/GCAPI.h:1022`,
  `include-private/vm/Runtime.h:477` and
  `include-private/threading/ProtectedData.h:155-160`.
- That `DefaultHostEnsureCanAddPrivateElementCallback` links by name is the spec's `nm`
  result, not repeated; PR 3 Task 1 is where it is first linked.
- The evidence scripts (`stamp-blocks.py`, `nochange-s2.sh`, the `analyzeS.py` extension)
  are described, not written.
- `tests/fixtures/census/slow.js` is described, not written or run: that its read lowers
  to `getprop.data`, that `get`'s script has exactly one block with that op and that the
  block runs 400 times, and its slow count, are predictions (T2 has the cross-check and
  the fallback).
- T1's red total of 20 failure entries is a count of the cases as listed, not a run.
- The remake of `BASE` was done and recorded by the coordinating session; this revision
  read its record and `df`, and re-ran neither the build nor the settings `diff`. That
  the remade `BASE` gives the same test totals as the old hand-moved directory did is
  not known; no number from the old directory is evidence (the table at the top records
  what was run on it for planning only).
- The per-phase counts of the two publication mutants (`2W+R+M`, `2W+R`) and the
  exchanged-words failure mode are derivations; that a function's value is a small
  table index in this build was not checked in the engine's link.
- That the `method.load` cell moves by exactly 8 between PR 2's head and PR 3's head
  (it does if the block's own base is the same in both builds; the base is a patched
  absolute address and was not traced to its allocation).
- How much the shared host cargo directory grows per worktree.
- Lines of `runtime/NightRuntime.cpp` cited from the spec only (the named rows' fills of
  #102, the nursery flag) were not opened beyond `:4004-4012`.

## Review log

### Round 1, at `2368623`: Claude, Codex, Astra; all "changes required", no design objection

Every finding was checked against the code before it was acted on. "Moot" means the
user's decision of 2026-12-16 (D3) removed the thing the finding was about.

**Claude**

| Finding | Disposition |
|---|---|
| I1: `scripts/test-build-level.py` pins `EXPECTED = 18` | **Resolved**, T1 and T2: confirmed (`:20-21`, `:33`; 6 + 12 methods counted). 18 to 23 to 24, in the red commits, with the demonstration that an omitted case fails; PR 3 adds no method |
| I2 (a): D1 option (a) names no words; `hostBuiltinCellsOff` is 64 | **Resolved**, PR 3 Task 2: +64 and +68, cells to +72, assertions on both sides. **Rebutted in part**: the plumbing does not need two `Helpers` fields; the block's base is already one (`compiler/src/wasm/translate.rs:523`, used at `mir/lower/construct.rs:127`). The free words of the string block (+20, +24, `NightRegionShape.h:113-114`) are real but the user chose the host block |
| I2 (b): the `"state"` probe cannot reach the published word | **Resolved** by removing the mode (confirmed: `RtEnv` is `static`, `NightRuntime.cpp:8195`). D10 puts the consequence to the user |
| I2 (c): "passes in both lanes" is false | **Resolved**: what was published is shown in A and B only; hook behaviour in every lane (PR 3 Task 3) |
| I2 (d): zeroed words fail open | **Rebutted with a stated reason**, PR 3 Task 2 "An unwritten block": no compare is added; the words are written at install and a runtime without them has another version. The untraced part is listed in "Not verified" |
| M1: the layout script prints `FAILED (exit 1)` | **Resolved**, Task 4 and PR 3 Task 2 (confirmed: `scripts/test-layout-table.py:32-34`, `layout_table_test.cpp:1573-1574`) |
| M2: T1's red text; usage cases pass while red | **Resolved**, T1: each usage case asserts its message; the red text is corrected (`tools/census-check.py:124-125`) |
| M3: no `--site` case for "no site of the record" | **Resolved**, T1 case 2 and its mutant |
| M4: the census run's `--setpref` | **Resolved**, T2: stated, with an argv case and a mutant |
| M5: the live test cannot fail for a mis-parsed record; Preconditions contradict it | **Resolved**, T2 case 3 (a positive rule read from the run) and Part T's Preconditions |
| M6: the differential smoke is not run locally | **Resolved**: in every part's verification (confirmed: `engine-release.yml:170-173`, `run-aot-differential.sh:84-96`) |
| M7: the teardown fixture exercises the existing slice-callback path | **Resolved**, Task 1: what a failure on base code is and what to do |
| M8: Task 5's negative tests can pass on a parse error | **Resolved**, Task 5: two red steps; each test unwraps the parse and asserts the lowering's error (D12) |
| M9: the populate indexes the key by a literal | **Resolved**, Task 4: the region-shape constant with a `static_assert` |
| M10: the snapshot flow was deferred to Task 7 | **Resolved**: run in Task 2, as spec 9 says, and again in Task 7 |
| M11: the default callback's declaration is needed in Task 1; no `bash -n`; `private-semantics.js` | **Resolved**, PR 3 Task 1 (declaration and the link stop; the warmed cases) and Task 4 (`bash -n`) |
| M12: 0.4's stop threshold | **Moot** (D3): no switch, no 0.4 |
| Nit: the allocator test's order claim is false | **Resolved**, Task 1: the invariant is per instruction, either asker first |
| Nit: three assertions fail in T2's red; `getprop.data` | **Resolved**, T2 (confirmed: `compiler/src/mir/print.rs:487`) |
| Nit: the task of the `-fixed-full` and `-nonextensible` mutants | **Resolved**: Task 4, in Task 1's table |
| Nit: spec 5.1's inlined copy | **Resolved**, Task 3's red test (D14) |
| Nit: `compiler/src/mir/parse.rs:1824-1825` | **Resolved**, Task 5's file list (confirmed) |
| Nit: the bump is one commit after the signature | **Resolved**, D11 |
| Nit: the Project | **Resolved**, Global constraints: the coordinating session's |
| Nit: PR 2 at seven tasks, Step 0 with eight items | **Noted** as an open point; 0.3 and 0.4 are gone |

**Codex**

| Finding | Disposition |
|---|---|
| 1: the build-level count | **Resolved**, as Claude I1 |
| 2: D1 needs a layout and another interpreter test | **Resolved**, PR 3 Task 2 and Task 3: Codex's example offsets are the ones adopted; the member-movement mutant is replaced by overlap, misalignment and wrong-publication mutants (the block is raw memory, there is no member to move) |
| 3: 0.3's acceptance criterion measures the whole construction; the switch fixture's red | **Moot** (D3): no route is accepted, no switch, no fixture |
| 4: the allocator test omits the copy; the order assertion | **Resolved**, Tasks 1 and 3 |
| 5: the red/green matrix contradicts the runner | **Resolved**: both expected matrices; the hint's `mir-has` is staged in Task 5; the census run is independent of the MIR text checks (T2); controls are counted apart; the census line has a "passed" count (confirmed: `scripts/run-night-tests.sh:95-96`) |
| 6: the stamp gate cannot state per-block counts or absence | **Resolved**, Task 7: `stamp-blocks.py` with three red controls on existing logs (confirmed: `tools/census-check.py:96-101`, `:115-118`; the Lpriv log's two blocks). Outside the repository (D13) |
| 7: the populate crosses a file-local boundary | **Resolved**, Task 4 "The boundary": `InlineGenWord` and the populate's signature (confirmed: `NightRuntime.cpp:176`, `:808-810`, `:5312`, `:8195`) |
| 8: red tests that cannot fail for the stated reason | **Resolved**: T1 (messages, a call without options: the helper substitutes defaults, `test_census_check.py:58`), Task 5 (two steps), PR 3 Task 1 (a census stub and `exit_census`; confirmed: `translate.rs:4068`, `:6297`, `lower.rs:726`) |
| 9: a lane is missing; skips counted as passes; PR T's scoped jit-tests; `bash -n` | **Resolved**: five tiers; "Counting" (confirmed: `scripts/check-test-log.py:17-19`, `:35`); PR T runs the whole suite; PR 3 Task 4 |
| 10: the snapshot and no-change gates are not runnable as written | **Resolved**: the call-form program with `[x, ...xs, y]` (confirmed in the emitter, `ff:frontend/BytecodeEmitter.cpp:11741-11749`); run in Task 2 and Task 7 through `scripts/snapshot-roundtrip.sh` with `WASMTIME`; the adapted gate with its manifest, comparison, hint mask and controls (confirmed: the 1b script's lines 77, 87, 96; `tools/diff-facts.py:68-69`) |
| 11: two of sixteen rows are true; the diagnostic | **Resolved**, Task 4: sixteen rows with equal-zero, equal-nonzero and two unequal pairs; two true |
| 12: the stress skip is too broad | **Resolved**, T2 and D2: values above 0 only, with a zero case (confirmed: `compiler/src/options.rs:225-228`) |
| 13: the switch's build cost is overstated | **Moot** (D3) |
| 14: the Mark fixture needs the probes' heap; the prepare phase | **Resolved**, 0.2, Task 1 and D4 (confirmed: `gc1.js:1`) |
| 15: the extra populate mutant; arm-built objects in existing fixtures; the stop fixture; the hook fixture's bound | **Resolved**: the mutant is no longer claimed (Task 4); Task 6's three groups; the warm group and `=W+2:2..2`; the four phases and `1+R+M` |
| 16: `parse.rs:1824-1825`; the doc line; the missed-caller prediction; the declaration in Task 1; the bump | **Resolved**: Task 5; Task 2's table (confirmed: `translate.rs:389` already omits `top`); the call-form runs per tier in Task 2; PR 3 Task 1; D11 |
| Nits: estimates; "incremented"; workflow | **Resolved**: the table; PR 2's description; Global constraints |

**Astra**

| Finding | Disposition |
|---|---|
| 1: D1's layout and a lane-correct test | **Resolved**, as Codex 2 (confirmed: +12 is written at `NightRuntime.cpp:1799-1801`; the 8-byte cells at +32, +40, +48; the interpreter lane makes no install, `shell/nightshell.cpp:272-277`). The snapshot run exercises the arm after activation (PR 3 Task 4). Option (b) is off the path by the user's decision |
| 2: the generation is read before its word is known to exist; the file boundary | **Resolved**, Task 4, as Codex 7 |
| 3: the build-level count; `SLOW`'s `census sites` line | **Resolved**, T1 (confirmed: `tools/census-check.py:59`, `:77-78`) |
| 4: 0.3's criterion; price a per-file test build | **Moot** (D3) |
| 5: the timed census does not establish the stamp gate | **Resolved**, as Codex 6 |
| 6: the lane matrix and executed totals; the scope of the stress skip | **Resolved**, as Codex 5, 9 and 12 |
| 7: reds that cannot distinguish their defect; controls counted apart; the allocator's order | **Resolved**: Task 5's two steps, the matrices' control rows, Task 1's unit test. The switch's `ReferenceError` is moot (D3) |
| 8: the helper ABI changes a commit before its version | **Resolved**, D11: one commit; the snapshot flow and the per-form runs at that commit; the stub-signature test's limit is stated |
| 9: build provenance; the blanket `git checkout` | **Resolved**, Global constraints: no cache edits, one directory per source tree, provenance records, mutants as reversible patches on a committed head with a hash check, the disk budget from measured sizes |
| Minor: predicted diagnostics; the wrong 500 control | **Resolved**, T1 (the Lpriv control is gone; the unchanged tests are the control) and Task 4 |
| Minor: commands as printed | **Resolved**: `python3 tools/diff-facts.py` with two paths; `"$WASMTIME"`; the one-file red record under "Counting" (confirmed: `tools/diff-facts.py` is mode 644; `run-night-tests.sh:14`, `:33`) |
| Minor: D4 to D9 and estimates | **Resolved**: D4 records the prepare-phase teardown as unverified; PR T's description separates maintained logic from tests; D7 |

**Consequences for size.** Task counts unchanged: 2, 7, 4. PR T's tooling and tests grow
from about 230 to about 270 lines (the usage, argv, stress-zero and live cases). PR 2's
production estimate moves from 282 to 327 to 287 to 334 (the accessor, less the test-only
switch that is no longer possible); 8 lines move from Task 3 to Task 2. PR 3 is unchanged.
One fixture fewer in PR 2 (`-gc-infill`); three evidence scripts outside the repository.

### Round 2, at `6234af6`: Claude, "changes required"; three minor findings and nits, no design finding

**One reviewer at the time of revision 3.** When that revision was written, Codex and
Astra had not run in round 2: their service reported a usage limit until 2026-12-19.
**Corrected in revision 4: they did run, on 2026-12-16, after a re-login**, and reviewed
revision 3 at `40dd55c`; their findings are in "Round 2, continued" below. Round 2 is
therefore covered by all three reviewers, Claude on `6234af6` and Codex and Astra on
`40dd55c`.

The review (`plan2-r2.claude.final` in the session's scratchpad) confirmed the design,
the host-block layout, the populate interface, both matrices and both pinned counts, and
found round 1 otherwise resolved. Every point below was checked against the code or the
files it names before it was acted on.

| Finding | Disposition |
|---|---|
| M1: `BASE` (`build-p1b`) breaks the provenance rule the plan states: moved from `pr-1b` by a hand edit of its cache, then built prototype-patched sources (residue of Astra 9) | **Resolved**, Global constraints: confirmed (`diff` of `CMakeCache.orig.txt` against the cache: lines 272 and 359 only; `buildv.sh` runs `sed -i` on `slice-2`'s `NightRuntime.cpp` and builds in that directory; `pr-1b` is not in `git worktree list`). `BASE` is remade once before its first use, in place after an authorized deletion; the old directory is never evidence. **Done since, in revision 4's time**: the user authorized the deletion and the coordinating session remade the directory in place on 2026-12-16; revision 3's sibling-directory option is dropped |
| M2: T2 red test 3 names `ctor.js`, which has no executing slow-call site; the fallback did not cover that | **Resolved**, T2: confirmed (the five `slow_census` call sites; the constructor's recorded ops). A third fixture, `tests/fixtures/census/slow.js`, with a by-name read on k shapes, the count pinned from its red run and required to be above 0; a fallback of two other forms and then stop-and-report; no `0..0` substitute. `exits.js` is not used: reading did not show that it has such a site |
| M3: the spec's section 9 (PR 3 task 2) was edited beyond the three decisions; D10 is still for the user | **Resolved by marking, not decided** in revision 3: spec 9's sentence was marked pending the answer to D10. **Revision 4**: no answer came; D10 is recorded as a coordinator default, not a user decision, as spec 12 item 14 ("Round 2, continued") |
| Nit: PR 3 Task 4's no-change gate names no manifest; the 8-byte shift and address tokens | **Resolved**, PR 3 Task 4: the list at PR 2's head; the one counted `method.load` mask (confirmed: the 1b script's lines 83-84), and the rule for another address token |
| Nit: the `static_assert` on `NightTaClassBase(0)` cannot fail; Rust bases are locals | **Resolved**, PR 3 Task 2: removed (confirmed: `NightRegionShape.h:246-249`; `compiler/src/wasm/mod.rs:1229-1241`); the unit case's literal is the check; Rust asserts the offset relations only |
| Nit: `builtin_cells_base: 64`; the pattern is on ten lines | **Resolved**, PR 3 Task 2: named (confirmed: `translate.rs:4224`; ten lines counted by grep); eleven literals in the estimate |
| Nit: owner wording for the `vouched` gate | **Resolved**: an Owners row for the helper's gate, Task 4's text and the mutant's location. `vouched` is not passed to the populate |
| Nit: red-commit stubs and clippy | **Resolved**, PR 2 Task 1: `#[cfg(test)]` on `PrivateRows` in the red commit, removed in Task 3; the general rule for test-only stubs. T2's `slow_record` stub is called by `slow_census` and needs none |
| Nit: the MIR comparison is the 1b script's lines 97-98 | **Resolved**, Task 7 item 9 (confirmed: line 96 compares the program output) |
| Nit: D12 and the seven-task limit are not marked for the user | **Resolved**: D12 is "for the user", with the notice org.md asks for and the alternative |
| Nit: D13, the scripts' sha256 and text | **Resolved**, Task 7, D13 and PR 2's description |
| Nit: spec section 12's item order | **Resolved** in the spec: 9, 10, 11, 12, 13 |
| Nit: the cargo directory's growth is not in the disk budget | **Resolved**, "Disk": named, measured per part, with a stop |

**Consequences for size.** Task counts unchanged: 2, 7, 4. PR T gains one fixture file
(about 12 lines) and no test method beyond the one already counted (`EXPECTED` stays 24).
PR 3 Task 2 loses one assertion and names two more test literals. No production estimate
changes.

### Round 2, continued: Codex and Astra, at `40dd55c`; both "changes required", no design finding

Both ran on 2026-12-16 after a re-login (the usage limit reported earlier did not hold),
read-only, on revision 3. The reviews are `plan2-r2.codex.final` and `plan2-r2.astra.final`
in the session's scratchpad. Both confirmed the host-block offsets and derived bases, the
placement of the two ABI bumps, the availability check before the generation word is
sampled, the populate's ownership of the predicate and the publication, both matrices and
the pinned sequences 18, 23, 24 and 105, 106, 107. Every finding below was checked against
the code or the file it names before it was acted on.

| Finding | Disposition |
|---|---|
| Codex 1, Astra (minor): T1's red commit edits two expectations of the existing `test_usage`, which then fail too; the gate counts failed subtests one by one, so the stated "5 failed" is wrong | **Resolved**, T1: confirmed (`scripts/tests/test_census_check.py:164-173`: two cases pin argparse's "required" messages, inside `subTest`; `tools/census-check.py:124-125`: two required options; `scripts/test-build-level.py:29-35`: `len(result.failures)` and `testsRun`). The two expectation changes move to the checker's implementation commit; `EXPECTED = 23` stays in the red commit; the red total is stated in cases: 20 failure entries in the 5 new methods (4, 6, 5, 1, 4), with the rule for a split or merged case |
| Codex 2, Astra (minor): T2's live fixture reads E from the red output and asks whether the record's block ran, but the red slow-call record has no block | **Resolved**, T2: confirmed (`compiler/src/wasm/mir/lower/props.rs:148-170`: id, script, mnemonic and name only; `lower/flow.rs:67-85`: the block records have ids of their own). E is 400 by construction, cross-checked through the unchanged block census (the unique `getprop.data` block of the record's script); the fixture is selected by a positive kind-97 count of the one `getprop.data x` slow call; red must show the missing-block diagnostic; the joined counts are verified in green; the `E + 1` and `S + 1` variants and the exact one-line missing-record assertion are green-only. Astra's form was taken, not Codex's one-off build that prints block ids: it needs no build outside the two commits |
| Codex 3: the zero-default publication mutant has another witness than the wrong-address mutant; exchanged words dereference a callback value | **Resolved**, PR 3 Task 3: re-derived per phase. Zero default: W, R, W, 0, that is `2W+R` against `1+R+M`, killed by the bound only and only if `2W != 1+M`, so the fixture's W is at least 3 (stated in Task 1's row). Exchanged words: a row of its own; the failure mode is recorded from the run, with the prediction and its basis. **Also corrected while re-deriving** (not in either review): the wrong-address mutant's row said `1+R+W+M`; phase 1 is all slow as well, so it reads `2W+R+M` |
| Astra (important): PR 3 Task 4's inherited mask replaces any address, so a 16-byte move passes the gate | **Resolved**, PR 3 Task 4: confirmed (`/home/user/nm-logs/1b-plan/r5/nochange-1b-r5.sh:84`: any decimal token becomes `CELL`; `:85` counts the new side only). The copy keeps every old/new pair, requires `new - old == 8` before masking, then masks and compares; a `NOCHANGE_DOCTOR` control moves one address by another 8 and must fail with `moved by 16, expected 8`. PR 2's run keeps the inherited mask |
| Astra (minor): option (b) for `BASE` leaves room for one PR build, while PR 3 Task 4 needs two | **Moot, and a check added**: the user authorized the deletion and the coordinating session remade `BASE` in place on 2026-12-16 from `slice-2` at `40dd55c` (code identical to `3a3e6b6`; record `/home/user/nm-logs/slice2/base-rebuild/provenance.txt`, `js-inproc` `19972d9d...2c26`). Option (a) is recorded as done, option (b) and its tighter limit are dropped, the re-check before first use in each part stays. PR 3 Task 4 still gets an explicit free-space check before the two-build comparison |
| Codex nit: spec 6.2 lists the derived block bases under assertions on both sides; the plan removed the assertion that restated `NightTaClassBase` | **Resolved** in the spec, 6.2: three separate items, the offset assertions (both sides), the derived arithmetic (no assertion; `runtime/NightRegionShape.h:246-255`, `compiler/src/wasm/mod.rs:1229-1241`) and the independent layout test |
| Both: D10 and D13 remain with the user | **Recorded as coordinator defaults, not as user decisions**: the user was asked twice and did not pick; the coordinating session told the user that it proceeds with the recommended defaults unless they object (D10: publication shown one task later by the hook fixture, no new accessor; D13: evidence scripts outside the repository, hash recorded, text posted in the PR). Reported to the user 2026-12-16, no objection received; the user's Gate 2 approval of this plan covers both. D10 is spec 12 item 14, and spec 9 (PR 3 task 2) is edited to match |

**Not done in this revision.** No build, no cargo command and no test was run for it. The
remake of `BASE` is the coordinating session's work and record. The three evidence scripts
and `slow.js` are still described, not written.

**Consequences for size.** Task counts unchanged: 2, 7, 4. No production estimate changes.
T1 moves two edited test lines from its red commit to its green commit. PR 3's copy of the
no-change script gains the pair check (about 15 lines, evidence, outside the repository).

### Round 3, at `364cfb0`: Claude, Codex and Astra all APPROVED; nits applied in this commit

### After the approval: Task 8 and the `Ty::Ctor` survivor (2026-12-16)

No review round on this document; the amendments are reviewed with PR 2. They follow two
decisions of the user, made after Task 7's first measurement at `da1062e` (spec 12 items
15 and 16).

| Point | Edit |
|---|---|
| "Skip the refill": P5priv's row fills and never hits, and every slow call repeated the populate | Task 8 added after Task 7; an Owners row; D15; the Estimates row; Task 7 item 2 and PR 3 Task 2 and Task 4 for the unit-case count (107, then 108) |
| "Keep, record why": the `Ty::Ctor` arm of `ctor_private_entry` | D16; no task |
| A stale comment found while reading (`NightAddPropCheck`) | noted under "Deviations and open points"; not changed then, corrected in code review round 1 (below) |

**Consequences for size.** PR 2: eight tasks, about 20 production lines more (41 lines
added and 3 removed with comments, net 38), one unit case, one fixture extended. PR T and PR 3: unchanged, but
for PR 3's unit-case count.

### PR 2 code review, round 1, at `f3090ae`: Claude, Codex and Astra; all "changes required"

A review of the code, not of this document; its edits here are listed so that the plan
stays true. No design finding; no production behaviour changed except the new rejection.

| Finding | Resolution |
|---|---|
| Astra 2, Codex 1: `private-define-dropped-class.js` kept every private name alive (`old` got each field; a top-level `var` kept the last receiver) | **Fixed**: each round's class and receivers are locals of a function that returns before `gc()`; the reference receiver never gets a field; weak references show the class and its last receiver were collected. Still a control: no directive, no mutant claimed (none ever killed it) |
| Astra 3, Codex 2: a hint on a define that is not hidden was parsed and ignored | **Fixed**, red first: the lowering rejects it (`BUG: js.rt.initelem's hint: attrs N is not a hidden define`); two rows in the negative table, which now covers five rejections. The builder gives a hint to `InitHiddenElem` only |
| Astra 4, Codex 3: the slot-guard test passed with the guard's successors reversed or the shape store hoisted | **Fixed** (test only): `a_hinted_define_stores_only_past_the_slot_guards_equal_edge` reads the stores and the control flow. Both mutants passed the old test and fail the new one |
| Claude: the populate's `#ifdef DEBUG` assert named a member of the wrong class and no build defines `DEBUG` | **Fixed**: the block is gone; a comment states why the dictionary heuristic cannot apply |
| Claude: `InlineGenWord`'s availability test has no state that needs it | **Not changed** (rule G1 asks for the test). Found: one environment per process, installed before any compiled entry is armed and never removed; the generation word's base is never 0; a module with a site has a site region. Reported to the coordinating session |
| Claude: a `-mask-ranges` fixture through `NightSetConstructingSentinel` | **Not possible**: D17. The mutant stays a recorded survivor |
| Astra 5: spec 5.5, 5.9 and the helper's comment overstated the refusal case | **Fixed**: "a refusal writes nothing, and any permitted refill for this shape and key would reproduce the held transition" |
| Astra 7, Codex 5, 6: totals said seven tasks and 287 to 334 lines; `NightAddPropCheck` "untouched"; Task 8's runtime lines given as 39, 41 and 38 | **Fixed**: eight tasks, 307 to 354; "behaviour unchanged"; 41 added, 3 removed, net 38 everywhere |
| Astra 7: "A keyless sentinel never seeds SLOTS" | **Fixed**: the comment says the bit can be there and why it goes |
| Astra 6, Codex 4, 7: the PR draft's claims and survivor inventory | **Fixed** in the draft (outside the repository) |
| Astra 1: the helper does not bound `cacheIdx` by the region; a second cleanup (the row allocator) | **Not changed here**: answered by the coordinating session on the PR |
| Claude: case 2 loads the row's slot offset twice (`props.rs`, the guard and the store) | **Left**: the guard's value is not in scope in `private_define_store`; passing it would change the emitted code of every hinted define for one load |

**Consequences for size.** One production line of logic and its message (the rejection);
the rest is comments, tests, one fixture and documents. Task and PR counts unchanged.

### PR 2 code review, round 2, at `6ea7b55`: Claude approved; Codex and Astra "changes required"

Again a review of the code. No production finding and no production change: one Rust
test, one fixture's header and documents.

| Finding | Resolution |
|---|---|
| Astra (medium): the slot-guard test read the unequal edge's events off the set of blocks it reaches, so an edge that could also branch past the helper still read `["helper"]` | **Fixed** (test only): the test follows the one path from the unequal successor, through unconditional branches only, up to the call of `night_runtime_init_elem`; any other terminator on the way, or a block seen twice, is listed and fails the compare. A third production mutant (a second edge from the mismatch path to the define's continuation) passes the round-1 test and fails this one with `unequal: ["cond_br"]`; round 1's two mutants still fail it |
| Codex (medium): spec 5.5 and Task 4 still required the debug assertion that round 1 deleted | **Fixed**: both state the fixed-slot argument of the code's comment instead and note the amendment; the earlier review entries stay |
| Codex (low): spec 5.9, "It never holds the refused shape" | **Fixed**: scoped to dynamic-slot refusals; the general invariant stays |
| Codex (nit): D17, "nothing was run for it" | **Fixed**: no additional fixture or mutant run was made during round 1; Task 6 ran the mutant |
| Claude (low): the dropped-class fixture does not say why `round` must stay a real call | **Fixed**: its header names the two facts it rests on (the AOT value stack is traced from base to top without liveness; a callee with a loop is not inlined at a call that is in a loop) |
| Claude (low): jit-tests and the three jstests directories were not repeated after round 1 changed `js-inproc` | **Done** at the round's head, both lanes, as in Task 7; totals in the PR description |
| Astra (low): the PR draft's "+9 -2" for round 1 and "JavaScript cannot reach either word case" | **Fixed** in the draft (outside the repository) |

### PR 2 code review, round 3, at `62d2e0a`: Claude and Astra approved; Codex "changes required"

No production or test finding. One finding on evidence and two on wording.

| Finding | Resolution |
|---|---|
| Codex (medium), Claude (nit): round 2's helper-bypass mutant branched on `none`, which is already false on that path, so its bypass edge could never be taken | **Evidence corrected**, no repository change to the test: the mutant was run again with its successors exchanged (`cond_br(none, miss, done)`), so a slot mismatch does skip the helper; the round-2 test is red under it (1 passed, 1 failed: `unequal: ["cond_br"]`). The test reads control flow, not values, so both forms fail it the same way |
| Astra (low): the dropped-class fixture's header said the WeakRef assertions fail "every run" if either loop changes | **Fixed**: it now says they fail if `round` is inlined and its slots still hold `K` or `o` at the collection |
| Claude (nit): one over-long line in spec 5.9 | **Fixed**: re-wrapped |

### PR 3 as built (2026-12-17), on `private-check-row` from `d4d8558`

Not a review round: the record of what Part 3's tasks did, with the plan's passages that
turned out wrong marked where they stand (D18 to D24). Logs:
`/home/user/nm-logs/slice2/pr3/`.

| Task | Commits | Red, then green |
|---|---|---|
| 1 | `279c7c8` | A and B `185 passed, 4 failed`, `census-checked 28 files, 24 passed`, each failure `rule 5: no site has record js.rt.checkprivatefield:throwhas`; C, D, E `189 passed, 0 failed`. Rust: two of the three new cases fail (no census call; one row address where two are expected), the third passes. The shell links against `DefaultHostEnsureCanAddPrivateElementCallback` |
| 2 | `532936b`, `c5b7468` | `layout-table tests: 107 passed, 1 failed`, `layout-table: FAILED (exit 1)` ("the builtin cells start at 64"); then `layout-table: 108 passed`, the tiers as in Task 1, the smoke `tests=176 same=175 allowed=1 failing=0` |
| 3 | `d0a0e3b`, `2eba6dc` | Rust `190 passed, 3 failed` (the guard list is empty); then `193 passed`, A and B `189 passed, 0 failed`, `28 files, 28 passed`; `--dump-mir` of the new files byte-equal to PR 2's build |
| 4 | `946d510`, `9f2ed37` (D21) | Rust `193 passed, 1 failed`, A and B `189 passed, 1 failed` (`private-check-typed.js`: 40 slow calls of 40 at its first site); then `194 passed`, `190 passed, 0 failed` in all five tiers, `29 files, 29 passed` in A and B |

**Mutants** (each a patch on a committed head; `git apply -R`, a rebuild and equal hashes
after the batch; tiers A and B, of 189):

| Mutant | Result |
|---|---|
| cells left at 64; cells at 68 | neither side builds: the C++ `static_assert`s and the Rust `const` assertions, each shown; with the assertions weakened, the unit case (`107 passed, 1 failed`) |
| `NightTaClassBase` from the literal 64 | the unit case, on `72 + 8 * 30` |
| `builtin_cells_base: 64` in the test helpers | **survivor** (D23) |
| key compare dropped | `private-check-key.js` (188/1), and the Rust guard list |
| shape compare dropped | `private-check-shape.js`, `-stop`, `private-semantics.js`, `private-add-check.js` (185/4), and the Rust guard list |
| hook rule dropped | `private-check-hook.js` (188/1), and the Rust guard list |
| the generation word's address published as the hook word | the four bounds (185/4); `-hook` reads 46 slow calls of 46, as derived (`2W+R+M`). Recorded values: the generation 0, the default callback 15 |
| 0 published as the default | the four bounds (185/4); `-hook` reads 43 of 46, as derived (`2W+R`) |
| the two words exchanged | the four bounds (185/4); `-hook` reads 46 of 46, results correct, no trap: the callback's value is 15 and the word read at address 15 is 0, against the hook word's address 68123004 |
| the arm loads the words from each other's offsets | the Rust guard list, and the four bounds (185/4) |
| the default read from the word at install | **survivor** (D23): 189/0 |
| pairing returns the first hidden define | at `2eba6dc`: the Rust same-site case only (189/0 in the tiers). Repeated at `ba4ca0b` (review round 1): the Rust same-site case, and `private-check-typed.js` in A and B (189/1 of 190; its second site reads 40 slow calls of 40) |
| the arm for every condition | the Rust third case only (189/0) |
| unpaired `ThrowHas` not counted | the Rust first case only (189/0) |
| every define's operands compare as the same (after D21's fix; Rust only) | two Rust cases, `192 passed, 2 failed` |

The mutants of Task 3 ran at `2eba6dc`, in tiers A and B only. After D21's fix, which
changes `paired_define` alone, only the pairing mutant was repeated, with two more on the
fix itself, in review round 1 (below).

**Verification at `9f2ed37`.** `cargo fmt --check`, `check`, `clippy -D warnings`: status 0;
`cargo test`: 214 passed, 0 failed, 1 ignored (194 in the compiler); `layout-table: 108
passed`; `ran 24 of 24, 0 skipped, 0 failed`; tiers as above; smoke `tests=177 same=176
mismatch=1 allowed=1 failing=0`; the snapshot flow on the extended call-form program and on
the built-in fixture, passed (the extended program against PR 2's expected output fails);
the no-change gate against PR 2's head, `184 of 184 manifest programs, 184 equal, 0
failed` in both modes, 29 and 31 `method.load` cells each moved by 8, and four controls
red (no `EXPECT_SHIFT`: refused; `EXPECT_SHIFT=0`: 7 programs; a doctored MIR line: 1; the
displacement control: `moved by 16, expected 8`); jit-tests 13655 and 13809 verified, 0
failed; the three jstests directories in both lanes, 4, 1531 (3 skipped) and 1426 (2
skipped), 0 failed. `python3 -m unittest discover -s scripts/tests` fails 22 of 245 on this
machine. The run it was compared with was made at `da1062e` (PR 2's Task 7 head, not
`d4d8558`): the same 22 names, all in `test_snapshot_roundtrip`, each with `rm: command
not found` (this machine's `rm` is a guard).

**Measurement at `9f2ed37`** (6 passes, three builds in one run, 396 cells). Priv/Pub per
pass 0.997 0.993 1.030 0.984 0.973 1.006, **median 0.995** against the 1.25 gate (PR 2's
head in the same run: 1.323; the base: 3.014). PrivSum/PubSum 1.670 (PR 2: 2.011). P5priv
243.4 ns against 269.5 at PR 2's head and 266.4 at the base. The refused-populate probe tD
(issue #106), 12 passes: 432.5 against 435.0 ns, paired median -2.4 [-11.3..+8.3].

**The public programs against PR 2's head** (restated in review round 1 from
`task4/paired-heads.txt`; paired difference per pass, median [min..max], passes in which
it is positive). In 6 of 6: PubSum +5.2 [+3.0..+5.3], Kpub2 +3.7 [+2.4..+5.3], Kpub4 +4.4
[+3.1..+8.5]. In 5 of 6: Pub +3.2 [-0.3..+5.5], Kpub1 +3.8 [-0.6..+4.9], W3pub +3.6
[-2.1..+5.2], E +0.9 [-0.9..+2.4], K0 +1.8 [-2.5..+6.2], W1 +1.0 [-0.5..+2.2]. In 4 of 6:
Q +2.0 [-0.7..+4.2]. Lpub (-1.0, 0 of 6) and P5pub (-0.2, 3 of 6) do not move. Against the
base, the ten read between -2.4 (Kpub1) and +1.3 (W3pub) by paired median. None of them has
a private name, so none runs a check, and `--dump-mir` of all twelve is byte-equal between
PR 2's build and this one (26 or 27 functions each, no `method.load`;
`review-r1/h4-public-mir/`; the no-change gate's manifest does not contain the timed
programs). **The shift is already there at the layout commit.** `c5b7468` alone
(the two words, the cells 8 bytes further, no check arm), built from its sources in this
build directory and timed with the two heads (6 passes, 216 cells, `review-r1/h6/`), is
slower than PR 2's head in 6 of 6 for PubSum +4.9 [+3.3..+6.4], Kpub1 +3.9, Kpub2 +2.7,
Kpub4 +3.6 and P5pub +2.7, while this head against `c5b7468` is positive in 6 of 6 for no
program (medians -1.5 to +2.7; Kpub2 +1.0 and positive in 5 of 6). Six passes do not show
that the later commits add nothing: what they add, if anything, is unresolved. It does not
separate the moved addresses from the binary's own layout, which changes with any rebuild
of the runtime. Cause not isolated further.

### PR 3 code review, round 1, at `2bfea91`: Claude approved; Codex and Astra "changes required"

No reviewer found a production soundness defect. The findings are on two tests and on the
record. Fixed at `ba4ca0b` (three commits, tests and nits; `js-inproc` and `js` hash-equal
to `9f2ed37`'s), documents after it. Logs: `/home/user/nm-logs/slice2/pr3/review-r1/`.

| Finding | Resolution |
|---|---|
| Codex 4, Astra (important): the structural test of the check's arm ignored stores and looked at calls on the miss paths and the hit block only, and spelled both unboxed operands `ptr` | **Fixed**, `5cc181d`: the reader lists every instruction of the chain's blocks and the hit block that does more than read memory, and names the value a tag or a pointer is taken from (`tag(p1)`, `ptr(p2)`). Three production mutants pass the old reader (214 passed, 0 failed, each) and fail the new one in that test: the hit clears `row.old` (an `i32store` entry before `hit:`); the row compares take the key as the receiver (`load+0(ptr(p2))`, `== ptr(p1)`); the tag tests take them exchanged (`tag(p2) == object`) |
| Codex 1 (important): the "either order" test exchanged block text only; lowering is in reverse postorder, so the check was first in both; `private_rows_either_asker_first` asked one map twice | **Fixed**, `f78f785`. The define can be lowered first: only where the check's success edges are back edges, which MIR text can say and the engine's bytecode does not. The second case is such a loop, and the test asserts the order of the two helper calls (`define, define, check`). Mutant "a fresh row when the define was lowered first": the old tests pass (214), the new case fails. The unit case is removed (it repeated `private_rows_one_index_per_instruction`) |
| Codex 3, Claude (minor): "pairing returns the first hidden define" was recorded as killed by no fixture, before the fixture with two defines existed; nothing mutates the `box`/`weaken` following | **Re-run** at `ba4ca0b`, Rust and tiers A and B. First hidden define: the Rust same-site case, and `private-check-typed.js` (189 passed, 1 failed of 190, `29 files, 28 passed`, each tier; the second site reads 40 slow of 40). "Follow `box` but not `weaken`" and the reverse: each fails the Rust copies case and `private-check-typed.js` the same way (the first site reads 40 of 40). D23 and spec 8.3 corrected |
| Codex 2, Astra (minor): D23 said five tiers, two Rust-only kills, and a survivor without its red baseline | **Corrected**, D23 |
| Codex 5, Astra (nit): D24 and the draft predate the merge of `6abbacb`; the `discover` baseline's SHA | **Corrected**, D24 and the verification paragraph (`da1062e`; the failing set at `ba4ca0b` is the same 22) |
| Astra (minor): "MIR text unchanged" is true only after the checked 8-byte move of `method.load` cells | **Corrected**, spec 8.5 |
| Astra (minor), Codex: "3 to 5 ns in all six passes" mixed medians with ranges, and the shift is wider than three programs | **Restated** above, with the layout commit timed alone |
| Claude (minor, as the coordinating session relayed it): D21 did not say it departed from the stop rule; the test growth was not reported | **Recorded**, D21 and D22 |
| Nits (Codex, Claude): the comment at the published words; "three globals"; history in a test's doc comment; the hook fixture leaves a null hook installed; `CHECK_THROW_HAS` is not tied to the engine's enum | **Fixed**, `ba4ca0b`: the last by a `static_assert` beside the helper (flipped to 1, the build fails on it) |

**Verification at `ba4ca0b`.** `cargo fmt --check`, `check`, `clippy -D warnings`: status 0;
`cargo test`: 213 passed, 0 failed, 1 ignored (193 in the compiler: one case removed);
`layout-table: 108 passed`; `ran 24 of 24, 0 skipped, 0 failed` (it runs
`test_no_test_hooks.py`); the five tiers `190 passed, 0 failed`, `29 files, 29 passed` in A
and B; smoke `tests=177 same=176 mismatch=1 allowed=1 failing=0`; both snapshot runs passed
and the control failed. Not repeated: the no-change gate, jit-tests, jstests, the census of
the timed programs and the timing matrix. The three commits change tests, comments and one
`static_assert`; `js` and `js-inproc` are hash-equal to the binaries those ran on
(`915d8d4e…`, `a82d9d80…`). The host tool's hash differs (`d7b28faf…` to
`e3fef254…`): rebuilt from `9f2ed37`'s sources it reproduces the old hash, and against that binary its
`.text`, `.rodata`, `.data` and `.data.rel.ro` are byte-equal; 39 internal symbol names
differ, in their `.llvm.<n>` suffix only (`review-r1/h5/host-binary-sections.txt`).

### PR 3 code review, round 2, at `f1594e6`: Claude and Codex approved; Astra "changes required"

No production or test finding that blocks. Wording only, in this plan and the PR description.

| Finding | Resolution |
|---|---|
| Astra (minor): "the shift comes with the layout commit, not with the arm" is stronger than six passes show (head against `c5b7468`: Kpub2 +1.0, positive in 5 of 6) | **Fixed**: the plan and the description report the two measured comparisons and leave any later contribution unresolved |
| Astra, Codex (minor): the description said all mutants ran in tiers A and B, although four ran against the Rust tests only | **Fixed** in the description |
| Codex (minor): D22's production counts were the pre-review ones | **Fixed**: both counts given |
| Codex (minor): the description's "everything in the table at `9f2ed37`" included the public-program MIR comparison made during review | **Fixed** in the description |
| Claude (nits): the check-arm reader's hit filter drops any spelling that starts with `p`, and spells a block parameter without its block | **Deferred**: precision of a test reader only, not reachable with the current fixture; left for a later change so that the pushed head is the reviewed one |
