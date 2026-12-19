# Agent instructions — Nightmonkey

Read [docs/agents/org.md](docs/agents/org.md) first. It is a verbatim copy of
YurtOS's shared policy; change the canonical kernel copy before syncing it.
`CLAUDE.md` points here. The Linux contract in that policy governs OS interfaces;
JavaScript semantics follow ECMAScript and the supported SpiderMonkey engine.

## Purpose and layout

Nightmonkey is a JavaScript-to-WebAssembly compiler layered on SpiderMonkey,
run ahead of time or, for YurtOS, inside the running instance as a JIT (the
compiler runs in the guest). Read `README.md`, `docs/DESIGN.md` and `docs/INTEGRATION.md` before
changing architecture or engine integration.

- `compiler/`: `night-compiler`; bytecode, likely-types analysis, facts and Wasm emission.
- `snapshot/`: snapshot/live-heap reader and registration/layout validation.
- `nightmonkey/`: host AOT tool; snapshot rewriting and optional Wizer integration.
- `runtime/`, `shell/`: C++ engine integration, runtime helpers and shell entry points.
- `guest/`: compiler/snapshot reader staticlib for the in-process lane.
- `wasm-jit-runner/`: Wasmtime host and function-injection hostcalls.
- `spidermonkey/`, `configs/`: engine build configurations.
- `scripts/`: build, opcode generation and test harness wrappers.
- `tests/jit-test/`: local JavaScript regressions; `tests/*excludes.txt`: annotated exclusions.
- `tools/`: profiling and benchmarking helpers.

The default branch is `yurt`; use `origin/yurt` as the starting base for new
work and PRs unless the task names another base. Do not infer the default from
the upstream CI workflow's `main` push trigger.

## Build

This repository uses stock Cargo and `wasm32-wasip1`, not `cargo-yurt` or the
Yurt guest SDK. The workspace declares Rust 1.82.0, but this is not the effective
minimum for the locked workspace: Wasmtime 45.0.3 and Cranelift 0.132.3 require
Rust 1.93.0. `rust-toolchain.toml` pins host Rust 1.98.1 for local and hosted
checks. Check dependency MSRVs when updating the lockfile. Use `--locked` for
reproducible host Rust commands.

```sh
cd /path/to/nightmonkey
cargo build --workspace --locked
scripts/fetch-engine-release.sh --jstests false /path/to/release
cmake -S . -B build -DSPIDERMONKEY_DIST=/path/to/release/spidermonkey \
  -DNIGHT_TOOLCHAIN_ROOT=/path/to/release/toolchain/clang \
  -DNIGHT_SYSROOT=/path/to/release/toolchain/sysroot-wasm32-wasi -DNIGHT_TEST_HOOKS=ON
cmake --build build
```

`-DNIGHT_TEST_HOOKS=ON` gives the test lane's shell (`js-inproc`) the test-only globals
that `scripts/run-night-tests.sh` requires; `js`, the snapshot flow's shell, never has them
(`scripts/tests/test_no_test_hooks.py`). A test that asserts on class words starts with
`nightTestLane()`, which needs the runner (it throws without its lane marker, and in an
AOT-lane run with `NIGHT_WARMUP` above 0), and declares it with the leading line
`// |night-test| lane-marker=required`. A shell that is making a snapshot defines no hook,
so an image has no hook global; an image made with a hooked `js-inproc` still holds the
hooks' code and names, and such an image is a test artifact, never shipped.

The engine is a published YurtOS/yurt-firefox release (the pinned Firefox
tag plus its patch queue, built and accepted against NightMonkey there),
pinned in `engine/ENGINE_RELEASE` by tag and digests (README "Building").
`scripts/fetch-engine-release.sh` downloads it, checks every digest before
extracting anything, and leaves the engine (`spidermonkey/`), the clang
toolchain and WASI sysroot (`toolchain/`) and the jit-test sources
(`testsrc/`, plus the jstests with `--jstests true`). Point the harnesses at
the test sources with `NIGHT_FIREFOX_TESTS`. Bump the release only with
`scripts/update-engine-release.sh <tag>`; `scripts/check-engine-release.sh`
guards the file and the workflow's fetch, build and test steps (exact text,
no `if:`). There is no source-build path here any more: changing the engine
is a YurtOS/yurt-firefox change and a new release. Do not assume a
neighboring repository's engine build is ABI-compatible.
A packaged (relocatable) engine also needs `-DNIGHT_TOOLCHAIN_ROOT` and
`-DNIGHT_SYSROOT` (README "Building"); `scripts/ci-suite.sh` reads the test
sources from `NIGHT_FIREFOX_TESTS` (default `firefox/` in the
repository root).

## Verification

For Rust changes, run the applicable workspace checks:

```sh
cargo fmt --all -- --check
cargo check --workspace --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Historical baseline caveats at `751695b` (the initial `yurt` head): workspace fmt reports
differences in the generated `compiler/src/opcodes/ff147.rs`. Do not run a
formatting rewrite on that generated file to hide the failure; repair the
generator in a separate change and regenerate its output. Clippy reports
`clippy::needless_late_init` in `compiler/src/wasm/regex.rs:1510` under
`-D warnings`. Both were reproduced unchanged from that base. The CI setup
repairs the generator's digest formatting, regenerates the table and initializes
the regex bounds as a tuple. Recheck the current base before attributing a
failure to a PR; historical failures do not waive applicable gates.
Documentation-only changes use the focused checks below.

Rust checks alone do not exercise C++ integration or prove JavaScript execution
correctness.

After a successful CMake build, confirm `build/bin/inproc-shell.sh` exists
before running execution tests. A missing wrapper is a setup failure, not a
JavaScript regression. Run local regressions and SpiderMonkey jit-tests in
both AOT and interpreter lanes:

```sh
scripts/run-night-tests.sh build
NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh build
scripts/run-jit-tests.sh /path/to/firefox build -- --format=automation
NIGHT_INPROCESS_OFF=1 scripts/run-jit-tests.sh /path/to/firefox build -- --format=automation
```

For affected language semantics, also run scoped jstests in both lanes with
`scripts/run-jstests.sh /path/to/firefox build -- <path-filter>` and its
`NIGHT_INPROCESS_OFF=1` counterpart. State the filter and test counts. Full
jstests can take hours. A zero-test run is not evidence: inspect harness totals,
including the local regression wrapper's pass count.

For snapshot reader/rewriter, runtime layout or entry changes, exercise the
shipping snapshot flow as well, using a representative program with `main()`:

```sh
build/bin/nightmonkey --shell build/bin/js /absolute/path/program.js -o build/program-aot.wasm
wasmtime run build/program-aot.wasm
```

Compare observable results with the interpreter. For shell/workflow edits run
`bash -n` on changed shell files and `actionlint` when available. Documentation
and skill-only changes need link/path, frontmatter and diff checks rather than
rebuilding the engine.

`.github/workflows/ci.yml` runs independent Rust fmt/check/test/Clippy jobs,
workflow lint and script checks on PRs, pushes to `yurt` and manual dispatch.
It calls `engine-release.yml` to fetch the engine release, build Nightmonkey and run local
regressions and jit-tests in both AOT and interpreter lanes: on a pull request
only the `JIT_SUBSET` paths, and all of them, in four shard jobs, on a push to
`yurt`, a dispatch, or a pull request labelled `ci:full`. `jstests.yml`
calls the same engine workflow nightly and manually with full jstests enabled
in the interpreter lane. `jstests-aot.yml` runs the AOT lane's jstests weekly
and manually: one engine build (`jit_tests: none`) and five shard jobs
(`jstests.py --this-chunk`; `run-jstests-checked.py` sorts the test walk so
the shards partition one list). Each workflow has a gate: a scheduled run of
an unchanged `yurt` repeats the newest scheduled or dispatched result of that
workflow on `yurt` in seconds, green as a skip and red as a failure naming
that run (`scripts/nightly-gate.py`); a dispatch always runs.
`scripts/ci-suite.sh`
owns lane selection, per-lane time limits and independent failure collection;
the upstream harness wrappers own nonempty-suite validation. Execution logs and the resolved
engine revision are uploaded as artifacts. Existing WASI-wide and AOT-only
exclusion lists still apply. The shipping snapshot flow is not a hosted gate.
Check live branch protection before describing any hosted job as required.
Report skipped lanes, missing prerequisites, test exclusions and
base-reproduced failures explicitly.

### No-change gate and timing harness

A change that must leave the compiled output of existing programs alone is
shown with `scripts/nochange-gate.sh`, run from the repository root on two
builds, once per mode (`$M` is the path of a new file, `OUT1` and `OUT2` new
directories, relative or absolute; no build or output path may have a `..`
component):

    git ls-tree -r --name-only <old commit> -- tests/jit-test | grep '\.js$' | LC_ALL=C sort > "$M"
    EXPECT_SHIFT=0 scripts/nochange-gate.sh OLD_BUILD NEW_BUILD OUT1 off     "$M" /dev/null scripts/nochange-tables.txt
    EXPECT_SHIFT=0 scripts/nochange-gate.sh OLD_BUILD NEW_BUILD OUT2 default "$M" /dev/null scripts/nochange-tables.txt

Exit 0 is a pass, 1 a difference, 2 a usage error. `EXPECT_SHIFT` is the
number of bytes the change is designed to move the regions behind the
host-constant block: 0 unless the spec says otherwise. The PR records the
summary line of both modes and one red control (`NOCHANGE_DOCTOR`, see the
script).

Timing comparisons use `tools/timing/timeS.sh` and `tools/timing/analyzeS.py`
on the programs of `tools/timing/progs/`; the plan names the programs, the
passes and the threshold. A new timed program is added there in the PR that
first measures it.

## Stop conditions in plans

A plan states each measured stop condition (a census bound, a timing
threshold) in three parts:

- **Trigger:** the measurement and its bound.
- **Premise:** in one sentence, the design assumption the bound protects.
- **Stops on:** `premise` or `any firing`.

A stop condition written without these parts stops on any firing. A committed
test that fails (a night fixture's census directive included) is a defect to
fix like any other (shared rules, "Red test first"); it does not start this
process by itself, and a stop condition the plan declares for the same
measurement still applies.

When a stop condition fires, the agent that ran the measurement posts a notice
as soon as it sees the firing, before anyone commits to that branch (or to any
branch for the same work) and before it ends its turn. The notice goes on the
pull request, or on the issue while no pull request is open, and tells the
user, through the coordinating session when there is one. It gives the
condition as the plan words it, the program or site with the measured value and
the bound, the head SHA and the log path, the cause or "not identified", and
what happens next.

Work continues without waiting for an answer only when all four hold:

1. the condition says `premise`;
2. the cause is a defect in this plan's own change: the code does not do what
   the approved spec says, and the notice quotes both;
3. the repair is test-first: once the notice is posted, the failing test for
   that cause is committed first, then the fix;
4. the repair changes no decision recorded in the spec, no bound or threshold,
   no ABI and no owner. A spec amendment that only states the meaning of the
   spec's existing words more exactly is not a changed decision; the notice
   names the amendment.

After the fix, the whole measurement that fired is run again. Every site and
program inside its bound: the pull request description records the firing, the
red test and both measurements. Any outside its bound: stop.

In every other case the work stops: nothing is committed to that branch, or to
any branch for the same work, until the user answers. Diagnosis that commits
nothing may go on. The one release before the user's answer: where the cause was
not identified, a second notice that quotes the code and the spec and shows
all four conditions hold lets the work go on as above. The other stop cases are
a condition that says `any firing`, the premise itself being wrong (the code
does what the approved spec says and the measurement is still outside its
bound), and any of the four conditions not holding. The growth rule of the
shared org rules ("Proportion") applies to the repair as to any other change.

## Correctness and integration rules

- Analysis predictions are speculative. Every specialization must be guarded,
  with a correct generic path when assumptions fail. Do not introduce runtime
  profiling as an input to the AOT analysis.
- Preserve JavaScript coercions, exceptions, evaluation order, observable side
  effects and GC behavior. Test through JavaScript execution and compare with
  the supported SpiderMonkey interpreter; Wasm validation alone is insufficient.
- Keep layout constants, engine assertions, snapshot ABI checks and the C ABI
  synchronized. Never silence a layout/version mismatch to make a build pass.
- Opcode tables are generated from `vm/Opcodes.h` by `scripts/gen_opcodes.py`.
  Regenerate them and review semantic lowering changes; do not hand-edit a table
  or bypass CMake's engine-table check. Forward new engine features through all
  consuming crates as described in `README.md`.
- Treat snapshot bytes, guest pointers/lengths and hostcall payloads as untrusted.
  Keep bounds checks, rooting, barriers and lifetime invariants at their owners.
  Narrow Rust `unsafe` blocks and document their invariants with `SAFETY` comments.
- Use Rust for compiler/reader/host work and C++ where engine integration needs
  it. Do not transplant kernel syscall policies or application workarounds here.
- Add behavioral regressions under `tests/jit-test/` for execution bugs and Rust
  tests for compiler/reader invariants. Establish the failure before fixing it.
- Exclusions document designed-out capability or an established harness limit;
  they must not hide a new miscompile. Keep WASI-wide and AOT-only lists distinct.
- Benchmark performance changes against the same engine revision, program,
  options and host. Separate correctness evidence from timing results.

## Skills and discovery

The four shared workflows live in `.agents/skills/`; `.claude/skills` links to
that directory so both clients use one maintained copy. Use issue-to-mergeable-pr,
drive-pr-to-mergeable, drive-pr-stack and drive-doc-to-approved for their named
workflows. Global plugins and CLIs are prerequisites, not vendored dependencies;
report unavailable reviewers rather than claiming their approval.

When codebase-memory-mcp is available, index the repository if necessary and
prefer `search_graph`, `trace_path`, `get_code_snippet` and `query_graph` for code
discovery. Use `rg` for literals, non-code files or insufficient graph results.
Never copy local permission grants, credentials, personal memory commands or
machine-specific MCP paths from another repository.

## Worktree hygiene

Every worktree's `target/` is tens of GB. `scripts/prune-worktree-targets.sh`
lists idle ones (dry run). Run `--apply` only after the owner of every worktree
it lists has confirmed, and pass any you cannot confirm with `--keep`. Delete
only your own worktrees and `target/` directories, never another session's.
The script is a copy of the one in the YurtOS kernel repository (where its
tests live); change it there first.
