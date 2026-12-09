# PR H: check the layout table once, before any write — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-h` (branch `pr-h`).

Revision 5 (after plan review rounds 1 to 4, all three reviewers approving at round 4; see
the review log at the end).

**Goal:** The serialized layout table is checked for internal consistency exactly once, before
any descriptor-directed write, into one owned block that install reads; the two writes H
controls (the layout cells, and in-process the string-literal copy) may not land on anything
install still reads. Both entry paths (in-process install, snapshot activation) delegate to one
owner. No behaviour change for a valid table.

**Spec:** `docs/superpowers/specs/2026-12-08-private-name-ctor-layouts-design.md`, section 6.2
("Step H: check the layout table once, before any write"), with 6.1 (`LayoutRowIsPrefix` only),
6.6/8 (the snapshot round-trip case), section 7 (owners) and the PR H row of section 9.
Approved by the user at `9d57590` (branch `finish53`); committed on this branch as `0b2c8fe`.
Issue: YurtOS/nightmonkey#53. Stack: 1/5 (H, K, T, 1a, 1b); H depends on nothing.

**Base:** `origin/yurt` at `330ea26`. Every `file:line` below was read in that tree (not copied
from the spec; where the spec's numbers differ, see "Spec deltas").

**Tech stack:** C++ (runtime, wasm32-wasi, engine release toolchain), Rust (compiler, tool),
CMake, Python (contract test wrapper), bash (round-trip script).

## Scope

1. `NightParseLayoutTable` with `LayoutRowIsPrefix` and the sorted bound recomputation,
   returning one owned contiguous block that install reads.
2. Overflow-safe `NightCountAtoms` (`clen <= remaining / 2`), shared with `BuildAtoms`.
3. `layoutCellsLen` appended to `NIGHT_ENV_REGIONS`, set by both producers; ABI 12 -> 13.
4. The overlap rule for the cells and the string-literal copy, with the in-process order.
5. Snapshot flow: the input range checks (64-bit: `base + len <= memorySize`,
   `base + len < 2^32`, `len <= PTRDIFF_MAX`) and the parse in `JS::NightActivate`, fatal on
   rejection; the round-trip case.

## Non-goals (do not plan or build any of this here)

- Anything about private names: opaque entries, the dense-`k` rule, `LayoutRowKey`, ABI 14,
  `row_is_prefix` in Rust, the snapshot tool's exclusion of private rows (PR 1a/1b).
- `early_key` (PR K). `NIGHT_TEST_HOOKS`, shell probes, census tooling (PR T).
- Any further check in H (spec 6.2, "Scope (round 7)": two things only, "no further check is
  to be added"). In particular: no check of the other tables' extents or contents, no check
  that a destination is inside linear memory or non-null, no build-time check in the tool.
  (The one addition, the write-range wrap rule, was confirmed by the user: spec delta 13.)
- No fault-injection hook, environment variable or test-only code path in the shipped
  binaries. Task 5.3 uses temporary, uncommitted edits in the worktree, built in a separate
  build directory.

## Global constraints

- Red test first, in its own commit, shown failing for the stated reason; then the fix.
- No amend, no force-push, no `--no-verify`. Do not push until the review loop says so
  (org.md "Review before you push").
- A zero-test run is not a pass: every command below names the total to read.
- H must not change behaviour for a valid table. Any jit-test or night-test that changes
  result in either lane is a bug in H or a spec delta: stop and report, do not exclude.
- Growth past about 2x of a task's estimate, or of the total (135-185), is a design signal:
  tell the user before continuing (org.md "Proportion").

## Owners (org.md "Single owner for every invariant")

| Invariant | Owner (new unless noted) | Entry paths that delegate |
|---|---|---|
| "The layout table is valid, and the writes H controls do not land on what install reads": the ordered sequence input ranges -> atom count -> parse -> write ranges -> overlap | `NightAcceptLayout` in `runtime/NightLayoutTable.h` (its last step is the pure `NightCheckWrites`). It alone marks a block accepted. | in-process: `BuildBatchImpl` (`runtime/NightInproc.cpp:171`, the one function both the eager and the deferred trigger reach through `BuildBatch`, `:438-470`, `:549-553`) through `NightInprocPrepare`; snapshot: `JS::NightActivate` (`runtime/NightRegistration.cpp:402`) |
| Table validity (internal consistency) | `NightParseLayoutTable`, called only by `NightAcceptLayout` (and unit tests) | as above |
| "An atom decodes completely" | `NightWalkAtoms` (`NightCountAtoms` is the walk with no visitor) | `NightAcceptLayout` (count), `BuildAtoms` (`NightRuntime.cpp:1578`) |
| A readable, representable input range | `NightInputRangeOk` | `NightAcceptLayout`, for the layout and atom inputs |
| Range overlap, 64-bit, over 32-bit wire values | `NightRangesOverlap` | `NightAcceptLayout` |
| Prefix relation over wire values | `LayoutRowIsPrefix` | the bound recomputation; the add hook (`NightRuntime.cpp:7820-7824`); the slot-table builder (`:7623-7627`) |
| The in-process pre-mount order (header, raw offsets against the descriptor, region words, accept, string-literal extent, copy) | `NightInprocPrepare` in `runtime/NightLayoutTable.h` | `BuildBatchImpl` |
| ABI version | `NightAotAbiVersion` (`runtime/NightRegistration.h:33`), existing | scraped by `compiler/build.rs:50,88` and `snapshot/build.rs:35-49` |
| Byte size of the cell table for `n` rows | `layout_cells_len(n)` in `compiler/src/wasm/mod.rs` | `layout_env` (`mod.rs:1223`, where no `EnvLayout` exists yet), `compiler/src/wasm/inprocess.rs:535`, `nightmonkey/src/main.rs:751` |

Install (`night_runtime_install_env`) is not an entry path of the check. **The block
contract, used consistently below:** install's parameter is `NightLayoutBlock&&`; install
release-asserts `accepted()` on it and then **explicitly** moves it into an owning local
(`NightLayoutBlock table = std::move(tableIn);`; `&&` alone transfers nothing), so install
owns the block and frees it when it returns. The move constructor and move assignment clear `accepted` in
the source. `accepted` has a private setter; `NightAcceptLayout` is the only friend.
`NightAcceptLayout` resets `*out` (frees it, clears `accepted`) as its first statement, so a
failed call never leaves an earlier acceptance behind. A default-constructed, parsed-only,
moved-from or rejected block (an accepted table may have zero rows, so "empty" is not the
test) fails install's assertion.

## Producers and consumers of the changed wire (grep'd at `330ea26`)

Command used: `grep -rn 'NightAotAbiVersion\|ABI_VERSION\|REGION_COUNT\|RegionWords\|regionTable\|REGION_TABLE_WORDS\|layoutCellsPtr\|night_runtime_install_env\|env_desc' runtime shell snapshot nightmonkey compiler guest wasm-jit-runner scripts tests tools docs/*.md README.md .github CMakeLists.txt`.
Re-run it before Task 2 and before the PR is opened; a hit not in this table is a missed site.

| Site | Role | Change in H |
|---|---|---|
| `runtime/NightEnv.h:33-62` `NIGHT_ENV_REGIONS` | source of truth of the region wire; generates `NightEnvDesc`, `NightEnvRegion`, and (through `compiler/build.rs`) `RegionWords`, `REGION_COUNT`, `REGION_NAMES`, `REGION_KINDS` | append `_(layoutCellsLen, Len)` after `methodCellsLen` (`:62`; entries may only be appended, `:22-23`) |
| `runtime/NightRegistration.h:33` | ABI version owner | 12 -> 13 |
| `runtime/NightRegistration.h:195` `regionTable[NightEnvRegionCount]` | snapshot-flow wire, sized from the macro | none (grows by one word; the fields after it shift) |
| `runtime/NightRegistration.cpp:51`, `:313` | write `abiVersion` | none (use the constant) |
| `runtime/NightRegistration.cpp:419-425` `JS::NightActivate` | consumer: copies `regionTable` into `NightEnvDesc`, calls install | Task 5 |
| `runtime/NightInproc.cpp:311-351` (in `BuildBatchImpl`) | consumer: header check (version, region count), region words | Task 5 |
| `runtime/NightRuntime.cpp:1666` `night_runtime_install_env`, declared `runtime/NightEnv.h:119-120` | consumer of `NightEnvDesc`; layout loop `:1762-1799` | Task 5 |
| `compiler/build.rs:50,88,94-128` | scrapes version and macro, generates `env_regions` | none (generated) |
| `compiler/src/wasm/inprocess.rs:520-550` | **producer** (in-process `env_desc`) | Task 2 |
| `compiler/src/lib.rs:291-298` `night_inproc_env_desc_ptr/len` | hands the descriptor to the runtime as pointer and length; opaque to the wire | none |
| `compiler/src/wasm/inprocess.rs:830-831` | test asserting `word(0) == ABI_VERSION`, `word(1) == REGION_COUNT` | Task 2 adds the `layoutCellsLen` assertion beside it |
| `nightmonkey/src/main.rs:736-766`, word loop `:767-769` | **producer** (snapshot `regionTable`): writes `to_words()` at `OFF_REGION_TABLE + 4*i` | Task 2 (the literal; the loop follows `REGION_COUNT`) |
| `snapshot/build.rs:35-49` | scrapes the version into `layout::ABI_VERSION` | none (generated) |
| `snapshot/src/layout.rs:17-18,52` | reader check of the layout descriptor's version | none |
| `snapshot/src/registration.rs:73-79,84` | `REGION_TABLE_WORDS`, `OFF_HEAP_OBJECTS = OFF_REGION_TABLE + 4 * REGION_TABLE_WORDS`, version check in `Registration::read` | none (derived) |
| `snapshot/src/ffi.rs:69-86` `night_snapshot_walk_live` | **live reader in the guest**: `Registration::read` on the running shell's registration, so the in-process lane also reads the fields that shift | none (derived); exercised by every strict in-process run in Task 2.3 |
| `guest/src/lib.rs:1-6` | re-exports `night_compiler` and `night_snapshot` into `js-inproc`: the guest follows ABI 13 through the two build scripts | none; must be rebuilt (CMake target `night_guest`) |
| `wasm-jit-runner/`, `shell/`, `tests/inproc-host/yurt.cpp`, `runtime/NightInprocHost*.cpp` | no reference to the region wire or the version | none |
| `compiler/src/wasm/mir/lower/props.rs:597-604` | compiled code reads cells by baked layout id from `this_cells_base` | none (the reason for the `8 * rowCount == layoutCellsLen` rule) |
| `compiler/src/wasm/mod.rs:188-226` `serialize_layout_table` | producer of the table bytes | none (H changes no table byte) |
| `docs/DESIGN.md:23,48` | prose on install/activate | Task 5: one sentence on the pre-install check and the fatal rejection |

## File structure

- Create `runtime/NightLayoutTable.h`: header-only, no engine symbol needed at link time
  (includes `runtime/NightEnv.h` and `runtime/NightRegistration.h` for `NightEnvDesc`,
  `NightEnvDescHeaderWords`, `NightAotAbiVersion`). Holds every owner in the table above
  except `layout_cells_len`. `ByteReader` (`NightRuntime.cpp:153-165`) and `LinMem`
  (`:126-129`) move here unchanged and stay in the **global** namespace, as today (`inline`
  instead of file-`static`); `NightRuntime.cpp` includes the header. `ByteReader::u32()`
  already reads with `memcpy`, which the parser needs: in-process tables are packed bytewise
  and not word-aligned (`compiler/src/wasm/inprocess.rs:503-519`). `NightEnv.h` gets a
  forward declaration `class NightLayoutBlock;` in `js::night` for install's signature.
- Create `tests/runtime/layout_table_test.cpp`: the hand-built-table unit tests. One
  executable, built by the engine release's clang for **wasm32-wasi**, linked without the
  engine, run under `build/bin/wasm-jit-runner` (a WASI preview1 runner with a `_start`
  entry, `wasm-jit-runner/src/main.rs:147-183`). It runs as wasm32 because the spec requires
  it: the "multiply instead of divide" mutant of the atom rule, and the row-extent wrap of
  Task 3, are invisible where `size_t` is 64 bits.
- Create `scripts/test-layout-table.py`: `python3 scripts/test-layout-table.py <build>`, in
  the style of `scripts/test-inproc-warmup.py`. Runs the executable, requires exit 0, the
  line `layout-table tests: <N> passed, 0 failed`, and `N` equal to the `EXPECTED` count kept
  in the script (so a build that silently drops cases fails).
- Modify `CMakeLists.txt` (after `night_shell(js-inproc ...)`, `:364-378`): target
  `night-layout-test`, only `if(NIGHT_INPROCESS AND NIGHT_INPROC_HOST STREQUAL "runner")`.
  Compile settings from `night_engine_target` (`:193-198`); **link options
  `${SM_CXX_CMD}`** (target and sysroot for the linker driver, as `night_shell` does at
  `:355`) plus `-Wl,--export-memory -Wl,--export-table -Wl,--growable-table` (what the
  runner's module rewrite expects of the shell); output in `${NIGHT_BIN_DIR}`. No clock
  library: the tests use no clock.
- `scripts/test-layout-table.py` always forwards the executable's stdout and stderr, and
  distinguishes three failures in its own last line: the runner or executable did not exit 0
  (`layout-table: FAILED (exit <n>)`), no summary line, and a count that is not `EXPECTED`
  (`layout-table: expected <E> tests, ran <N>`).
- Modify `.github/workflows/engine-release.yml`: one step after "Deferred in-process build
  contract" (`:131-133`), same `if:`, `run: python3 scripts/test-layout-table.py build`. The
  step mentions none of the words `scripts/check-engine-release.sh` bans; run that script and
  `actionlint` after the edit.
- Modify `runtime/NightRuntime.cpp`, `runtime/NightInproc.cpp`, `runtime/NightRegistration.cpp`,
  `runtime/NightEnv.h`, `runtime/NightRegistration.h`, `compiler/src/wasm/mod.rs`,
  `compiler/src/wasm/inprocess.rs`, `nightmonkey/src/main.rs`,
  `scripts/snapshot-roundtrip.sh`, `scripts/tests/test_snapshot_roundtrip.py`,
  `tests/fixtures/snapshot-roundtrip/{main.js,expected.txt}`, `docs/DESIGN.md`.

Interfaces (names are binding for later tasks; bodies are the tasks' work):

```cpp
// global namespace, moved: LinMem<T>(uintptr_t), struct ByteReader

namespace js::night {
// A range named by two 32-bit wire words; sums are formed in 64 bits and cannot wrap.
struct NightRange { uint32_t base = 0; uint32_t len = 0;
                    uint64_t end() const { return uint64_t(base) + len; } };

// len <= PTRDIFF_MAX (0x7FFF'FFFF), end <= memBytes, end < 2^32.
bool NightInputRangeOk(NightRange r, uint64_t memBytes);
// Half-open; an empty range overlaps nothing.
bool NightRangesOverlap(NightRange a, NightRange b);
// Non-strict: an <= bn and b[0..an) == a. A row is its own prefix; the empty row is a
// prefix of every row.
bool LayoutRowIsPrefix(const uint32_t* a, size_t an, const uint32_t* b, size_t bn);

// Visits each atom that decodes completely (clen <= remaining / 2; then advancing by
// 2 * clen cannot wrap), in order; returns how many. 0 when len < 4.
// Precondition: NightInputRangeOk({base, len}, memory size).
template <typename F> uint32_t NightWalkAtoms(uint32_t base, uint32_t len, F&& each);
inline uint32_t NightCountAtoms(uint32_t base, uint32_t len);

// The accepted words, one malloc'd contiguous block; move-only; a move clears accepted()
// in the source.
//   flags(), rowCount(), range() (the block itself, as a NightRange), accepted()
//   Cursor: sequential reader for install: next() -> {nfields, fields, bound, claims}.
// There is no by-index row accessor: the parser's sort uses a temporary index of row
// offsets that is freed before it returns, so nothing can rescan from the start per row.
class NightLayoutBlock;

// Pure. nullptr = the table is consistent (and *out filled, not yet "accepted");
// otherwise the reason, a static string. After check 1 the input is copied once into the
// buffer that becomes the block, and checks 2-7 (Task 3) read only that copy (delta 15).
// onCompare is called once per row comparison of the bound recomputation (ordering and
// prefix tests); production uses the default no-op, the work-bound test passes a counter.
struct NightNoOp { void operator()() const {} };
template <typename OnCompare = NightNoOp>
const char* NightParseLayoutTable(NightRange layout, NightRange cells, uint32_t atomCount,
                                  NightLayoutBlock* out, OnCompare&& onCompare = {});

// Pure; the last step of NightAcceptLayout. Each write range must end at or below 2^32
// and overlap none of: the five Table regions of env, extraProtected, block.
// An empty range is no write.
const char* NightCheckWrites(const NightEnvDesc& env, NightRange extraProtected,
                             NightRange cells, NightRange extraWrite, NightRange block);

// The one sequence. extraProtected: a further range no write may touch (in-process: the
// descriptor buffer). extraWrite: a second write to check (in-process: the string-literal
// destination when there is one). Both {} in the snapshot flow. Pure: writes nothing but
// *out; resets *out first, and publishes it (accepted) only when every check, overlap
// included, passed.
const char* NightAcceptLayout(const NightEnvDesc& env, uint64_t memBytes,
                              NightRange extraProtected, NightRange extraWrite,
                              NightLayoutBlock* out);

// In-process pre-mount work, in the spec's order; performs the string-literal copy as its
// last step, after every check. nullptr = ok.
const char* NightInprocPrepare(const uint8_t* desc, uint32_t descLen, uint64_t memBytes,
                               NightEnvDesc* env, NightLayoutBlock* table);

constexpr uint64_t NightPagesToBytes(uint32_t pages) { return uint64_t(pages) * 65536; }
uint64_t NightLinearMemoryBytes();   // NightPagesToBytes(__builtin_wasm_memory_size(0))
}
extern "C" bool night_runtime_install_env(JSContext*, const js::night::NightEnvDesc&,
                                          js::night::NightLayoutBlock&&);
```

Red-first technique for new functions: the red commit adds the declaration with a stub that
has **today's behaviour** (today nothing is checked, so the stub accepts; for the atom rule it
is today's multiply test moved verbatim), plus the tests. The tests then fail on assertions,
for the reason the fix addresses, not on a missing symbol. Tests never read or write memory
they do not own: every buffer is fully backed, and "past the end of memory" is an injected
`memBytes`, so a stub that accepts is safe to run.

The unit-test command, used by Tasks 1, 3, 4 and 5:

```sh
cmake --build "$B" --target night-layout-test wasm_jit_runner && python3 scripts/test-layout-table.py "$B"; echo "exit $?"
```

---

### Task 1: Test harness and the primitives

Production: about 38 new lines (+ about 25 moved). Tests: about 140 lines C++, 35 Python,
16 CMake, 4 workflow.

**Files:** create `runtime/NightLayoutTable.h`, `tests/runtime/layout_table_test.cpp`,
`scripts/test-layout-table.py`; modify `CMakeLists.txt`, `.github/workflows/engine-release.yml`,
`runtime/NightRuntime.cpp`.

- [ ] **1.1 Red commit: harness + failing tests.** Header with `ByteReader`/`LinMem` (moved),
  `NightRange`, `NightPagesToBytes`, and stubs with today's behaviour: `NightInputRangeOk`
  returns true; `NightRangesOverlap` returns false; `LayoutRowIsPrefix` is `an <= bn`
  **without the element comparison** (a deliberately incomplete stub, so its tests are red
  too); `NightWalkAtoms` with today's test `remaining() < size_t(clen) * 2`
  (`NightRuntime.cpp:1594`) moved in. `BuildAtoms` (`:1578-1619`) is rewritten in the same
  commit to `reserve(NightCountAtoms(...))` and then call `NightWalkAtoms` with its loop
  body as the visitor (behaviour-identical: today it reserves the header count and stops at
  the first incomplete atom; this is the move, not the fix). The two `std::equal` sites are
  **not** touched in this commit. Test cases (each a named function, counted by the runner):
  - range: `(0xFFFF_FFFC, 4, 2^32)` rejected; `(0xFFFF_FFF8, 4, 2^32)` accepted;
    `(0x10000, 0x8000_0000, 2^32)` rejected; `(0x10000, 0x7FFF_FFFF, 2^32)` accepted; end
    exactly at `memBytes` accepted; end one past `memBytes` rejected; `len = 0` accepted.
  - pages: `NightPagesToBytes(65536) == 0x1'0000'0000` (a 32-bit multiply gives 0);
    `NightPagesToBytes(1) == 65536`.
  - overlap: adjacent ranges do not overlap; one byte shared does; containment does; an
    empty range inside another does not; a range ending at `2^32` against one starting at 0
    does not.
  - prefix: equal rows are prefixes of each other (non-strict); the empty row is a prefix
    of any row; a strictly shorter prefix; same length differing in the last entry is not;
    shorter but differing in the first entry is not; longer `a` than `b` is not.
  - atoms: three good atoms -> 3 and the visitor sees each; header count 3 with the third
    atom cut -> 2; `len < 4` -> 0; **an atom whose length word is `0x8000_0001`** with 8
    bytes after it -> not counted (the count stops before it).
  - Command: the unit-test command above.
  - Red output: `FAIL range_end_at_4GiB_rejected`, `FAIL range_len_over_ptrdiff_rejected`,
    `FAIL range_past_memory_rejected`, `FAIL overlap_one_byte`, `FAIL overlap_containment`,
    `FAIL prefix_same_length_differs`, `FAIL prefix_shorter_differs`,
    `FAIL atoms_oversized_length` (on wasm32 `size_t(0x8000_0001) * 2` wraps to 2, so the
    stub counts it), then `layout-table tests: <P> passed, 8 failed` (exactly the eight
    named here: three range, two overlap, two prefix, one atom; the page cases are green
    because `NightPagesToBytes` is not a stub), forwarded by the wrapper, which ends with
    `layout-table: FAILED (exit 1)` and exits 1. If `atoms_oversized_length` is green here, the executable is not wasm32: stop.
- [ ] **1.2 Green commit.** `NightInputRangeOk`: the three comparisons on `r.end()`.
  `NightRangesOverlap`: `a.len && b.len && a.base < b.end() && b.base < a.end()`.
  `LayoutRowIsPrefix`: `an <= bn && std::equal(a, a + an, b)`.
  `NightWalkAtoms`: `clen <= br.remaining() / 2`. Replace the two `std::equal` uses
  (`NightRuntime.cpp:7625`, `:7822`) with `LayoutRowIsPrefix(atoms.data(), atoms.size(),
  cand.data(), cand.size())`; both sites keep their own `cand.size() <= atoms.size()` test
  (they want a strictly longer row; the relation is non-strict).
  - Green: `layout-table tests: <N> passed, 0 failed`; set `EXPECTED = N`.
  - Strict-versus-non-strict mutant, recorded in the PR: with `an < bn` in place of
    `an <= bn`, `prefix_equal_rows` goes red; revert.
- [ ] **1.3** Add the workflow step; `scripts/check-engine-release.sh`; `actionlint`;
  `python3 -m unittest discover -s scripts/tests -v` (the suite CI runs).
- [ ] **1.4** Show the wrapper can fail: run it against a build dir without the executable
  (must exit non-zero with a "missing" message, not pass), and with `EXPECTED` off by one.

### Task 2: `layoutCellsLen` in both producers, ABI 13

Production: about 12 lines. Tests: about 10 lines Rust.

**Files:** `runtime/NightEnv.h`, `runtime/NightRegistration.h`, `compiler/src/wasm/mod.rs`,
`compiler/src/wasm/inprocess.rs`, `nightmonkey/src/main.rs`.

- [ ] **2.1 Red commit.** In the existing test at `compiler/src/wasm/inprocess.rs:815-845`
  (it already decodes region words by name, `:832-838`), read the **serialized** row count:
  the `u32` at `region("layoutPtr") + 4` in `out.env_desc` (in-process `layoutPtr` is a byte
  offset into the descriptor). Assert `rows > 0` and
  `region("layoutCellsLen") == 8 * rows`. If that test's module has no layout row, do it on
  a module that has one (a constructor with two `this` stores, constructed once).
  - Command: `cargo test -p night-compiler --locked inprocess; echo "exit $?"`
  - Red output: a panic `called Option::unwrap() on a None value` at the `region` closure
    (`REGION_NAMES` has no `layoutCellsLen`), test result `FAILED`, non-zero exit.
  - **As built (user decision, 2026-12-08, option "unit + real path").** The toy module of
    that test has no layout row (it is a hand-built leaf add), and the crate has no
    hand-built constructor fixture; none is built. The test keeps the assertion
    `region("layoutCellsLen") == layout_cells_len(rows)` with the serialized row count
    (0 for the toy, so `rows > 0` is dropped), and a unit test checks
    `layout_cells_len` itself (0, 1 and `0x7FFE` rows), red against a stub returning 0.
    The producers' values for real tables are covered on the real path in two places:
    the strict in-process night tests that contain classes, once the in-process path
    calls `NightAcceptLayout` (Task 4 adds the `layoutCellsLen != 8 * rowCount` check;
    Task 5.2 makes `BuildBatchImpl` call it, so the cover starts there). It is shown not
    vacuous after Task 5.2 by a temporary `+8` in the in-process producer, which must make
    the strict run fail with `cells length does not match the row count`, then reverted;
    and snapshot runs S0 and S3 of Task 5.3.
- [ ] **2.2 Green commit.** Append `_(layoutCellsLen, Len)` to `NIGHT_ENV_REGIONS` after
  `methodCellsLen` (`NightEnv.h:62`). `NightAotAbiVersion = 13` (`NightRegistration.h:33`).
  Add `pub fn layout_cells_len(rows: usize) -> u32 { 8 * u32::try_from(rows).unwrap() }` in
  `compiler/src/wasm/mod.rs`; `mod.rs:1223` becomes
  `this_cells_base + layout_cells_len(layout_ctors.len())`; both `RegionWords` literals set
  `layoutCellsLen: layout_cells_len(env.layout_ctors.len())` (`inprocess.rs:520-550`,
  `main.rs:736-766`). The struct literal is exhaustive, so a producer that is not updated
  does not compile.
  - Green: `cargo test -p night-compiler --locked inprocess` passes;
    `cargo check --workspace --locked` passes. (Observe once, with only the in-process
    producer edited, that it fails with `missing field layoutCellsLen in initializer of
    RegionWords` for `nightmonkey`. That shows the literal was edited, not that its value is
    right: the value of the snapshot producer is checked in Task 5.3, run S3.)
- [ ] **2.3** Both installs accept ABI 13 with the shifted registration offsets
  (`snapshot/src/registration.rs:77-79`, read live by the guest through
  `snapshot/src/ffi.rs:83`): rebuild (`cmake --build "$B" -j4`), then
  `NIGHT_INPROC_STRICT=1 scripts/run-night-tests.sh "$B"; echo "exit $?"` (strict, so a
  descriptor the runtime refuses fails the run instead of falling back; read
  `night tests: <n> passed, 0 failed`, `n` equal to the base run's count) and
  `scripts/snapshot-roundtrip.sh "$B"; echo "exit $?"` (`snapshot round-trip passed`). A
  stale shell against a new tool must fail: with the base build's `bin/js`
  (`/home/user/nm-engine/build-prh-base/bin/js`, see Verification) the new tool reports
  `registration ABI version 12` (`registration.rs:84-86`).

### Task 3: `NightLayoutBlock` and `NightParseLayoutTable`

Production: about 78 lines. Tests: about 230 lines C++.

**Files:** `runtime/NightLayoutTable.h`, `tests/runtime/layout_table_test.cpp`,
`scripts/test-layout-table.py` (`EXPECTED`).

Wire (unchanged; `compiler/src/wasm/mod.rs:188-226`): `u32 flags, u32 rowCount`, then per row
`u32 nfields`, `nfields x u32 atomId`, `u32 bound`, `nfields x u32 claim`.

**Order of checks and reasons (binding; each is a distinct static string, asserted by the
tests).** Every count is checked before any arithmetic that uses it:

1. `layout.len >= 8`, else `layout table has no header`.
2. `rowCount < 0x7FFF` (`LayoutKey::LIMIT`, `compiler/src/ids.rs:132`), else
   `row count out of range`. Nothing is allocated or multiplied by `rowCount` before this
   (the one earlier allocation is the owned copy of the input, sized by the range-checked
   `layout.len`; delta 15).
3. Per row, in wire order, with a remaining-byte count:
   a. 4 bytes for `nfields`, else `partial row`;
   b. `nfields <= 16`, else `row has more than 16 fields`: **before** the row's extent
      `4 * (2 * nfields + 1)` is formed (on wasm32 that product wraps for
      `nfields >= 0x2000_0000`; after this check it is at most 132);
   c. the row's remaining `4 * (2 * nfields + 1)` bytes are present, else `partial row`;
   d. every atom id `< atomCount`, else `atom id out of range`.
4. No bytes remain, else `trailing bytes`.
5. `uint64_t(8) * rowCount == cells.len`, else `cells length does not match the row count`.
6. `cells.base % 8 == 0`, else `cells not aligned`.
7. Each serialized bound equals the recomputed one, else `wrong bound`.
8. Only now the owned copy is published as the block; a failed allocation (of the copy,
   or of the temporary row index, at most `0x7FFE` entries) is `out of memory`.
   The row index is a `malloc`'d array of `uint32_t` offsets sorted with `std::sort`, not a
   `std::vector`: exceptions are off in this build, so a failed vector allocation aborts
   instead of returning the reason.
   A rejected table therefore never causes an allocation sized by an unchecked length.

- [ ] **3.1 Red commit.** `NightLayoutBlock` (one `malloc`, move-only, `Cursor`) and a stub
  `NightParseLayoutTable` that copies `layout.len` bytes and accepts (today's install accepts
  every table, `NightRuntime.cpp:1762-1799`). Tests use a small builder in the test file that
  serializes rows exactly as `serialize_layout_table` does and computes correct bounds, so
  each rejection case is "a good table with one defect":
  - accepted: empty table (`rowCount = 0`, `cells.len = 0`); a clump `[a]`, `[a,b]`,
    `[a,b,c]`, `[a,x]`, `[d]` with bounds 40, 40, 40, 32, 24; two identical rows; a row of 16
    fields; **more rows than the early-key ceiling** (`EARLY_KEY_MAX = 0x0FFF`,
    `compiler/src/wasm/mir/abi.rs:94`: 0x1001 rows); the block's words equal the input words,
    `range()` covers exactly them, and the `Cursor` yields the rows in order; a table at an
    **odd address** (unaligned reads).
  - rejected, each with its reason string asserted: `layout.len < 8`; partial row (cut
    before `nfields`, inside the fields, before the bound, inside the claims); trailing
    bytes; `nfields = 17` with its full payload; **`nfields = 17` as the last word of the
    table, no payload** (must be `row has more than 16 fields`; with checks 3b and 3c
    swapped it is `partial row`: this is the case that kills the swap mutant);
    **`nfields = 0x2000_0000` followed by one word** (a plain exact-reason regression: the
    extent `4 * (2 * nfields + 1)` wraps to 4 on wasm32; must be
    `row has more than 16 fields`. It is not used as a mutant killer: with 3b removed the
    parser would walk atom ids past the fixture, which is not a deterministic verdict);
    atom id `== atomCount`; `rowCount = 0x7FFF` with an 8-byte table
    (must be `row count out of range`, not `partial row`); valid but short
    (`8 * rowCount != cells.len`, both directions); `cells.base` not 8-aligned; wrong bound
    (too small, too large, and a row whose bound ignores a longer extension that sorts far
    from it in table order).
  - order of reasons: a table with `nfields = 17` in row 0 **and** trailing bytes reports
    the row reason; a table with a bad atom id **and** a wrong `cells.len` reports the atom
    reason.
  - work bound, deterministic: `0x7FFE` rows (`LIMIT - 1`) of mixed lengths including 1,000
    identical rows; accepted, and the number of row comparisons is at most `64 * R`
    (`R log2 R` is about `15 R`; a quadratic recomputation needs about `R^2 / 2`, five
    hundred million). The count comes from the `onCompare` argument of
    `NightParseLayoutTable` (a defaulted template parameter; production passes nothing and
    the no-op inlines away); the test passes a counting lambda. No macro, no clock.
  - Command: the unit-test command.
  - Red output: one `FAIL parse_rejects_<case>: expected "<reason>", got accepted` per
    rejection and order case; the acceptance cases and the work bound pass (the stub
    compares nothing); `... passed, <k> failed`, exit 1.
- [ ] **3.2 Green commit.** One forward pass in the order above, recording each row's word
  offset in a temporary index (freed before return; not part of the block). Bound
  recomputation: sort the row indices lexicographically by fields (a prefix sorts before its
  extensions); one pass with a stack of open prefixes: pop while the top is not
  `LayoutRowIsPrefix` of the current row, **propagating the popped row's maximum into the
  new top on each pop**, then push the current row with maximum = its own length; drain the
  stack the same way. (Propagating on pop, not on push, keeps the pass linear when many
  rows are identical.) Each row's bound must equal `16 + 8 * max`.
  - Green: `layout-table tests: <N> passed, 0 failed`; update `EXPECTED`.
- [ ] **3.3** Mutation check, recorded in the PR (each must turn a named test red, then
  revert): `nfields <= 16` to `<= 17`, and check 3b removed: both red on the
  deterministic killers `parse_rejects_17_fields_no_payload` (`partial row`) and
  `parse_rejects_order_row_before_trailing` (`trailing bytes`), each run by name (the test
  executable takes an optional case-name argument; the wrapper and `EXPECTED` are
  unchanged). As built (code review round 1): the fully backed 17-field case is an
  exact-reason regression, not a mutant killer. Under a cap mutant it reaches the 16-word
  scratch copy, which before delta 15 overran it (a verdict through undefined behaviour)
  and now aborts in `fieldsOf`. Checks 3b and 3c swapped (red on the
  `nfields = 17`, no payload case); the
  block allocated before check 1 (no test can see this: verify by reading, and say so); the
  bound comparison to
  `>=`; the pop-propagation removed; the recomputation replaced by the quadratic scan of
  `mod.rs:201-210` (the work bound must go red on the comparison count).

### Task 4: `NightAcceptLayout`, the one sequence

Production: about 40 lines. Tests: about 140 lines C++.

**Files:** `runtime/NightLayoutTable.h`, `tests/runtime/layout_table_test.cpp`.

Reasons (binding, asserted): `layout input out of range`, `atom input out of range`; the
parser's; then `NightCheckWrites`, **one write at a time, the cells completely before the
string-literal destination**, and for each write in the order wrap, tables,
`extraProtected`, block: `cells range wraps`, `cells overlap an input table`,
`cells overlap the descriptor`, `cells overlap the layout block`; then
`string-literal range wraps`, `string-literal destination overlaps an input table`,
`string-literal destination overlaps the descriptor`,
`string-literal destination overlaps the layout block`. So cells that overlap a table
together with a string-literal range that wraps report the cells reason; that pair is a
test case.

- [ ] **4.1 Red commit.** Stubs: `NightCheckWrites` returns nullptr; `NightAcceptLayout`
  resets `*out`, calls `NightCountAtoms`, `NightParseLayoutTable` and the stub
  `NightCheckWrites`, and marks the block accepted (no input-range check). Tests build a
  `NightEnvDesc` over fully backed buffers in the test's own memory and pass `memBytes`
  explicitly. These tests check the **verdict and the reason**; they cannot detect a
  premature read of bytes that are physically there (the order cases below and Task 5.3
  are the evidence for order):
  - input ranges, for **both** inputs (layout, atoms): a valid table whose declared end is
    one past the injected `memBytes` is rejected with `layout input out of range` /
    `atom input out of range`; end exactly at `memBytes` accepted.
  - order: a layout input that is out of range **and** has trailing bytes reports
    `layout input out of range`; an atom input out of range **with a layout that has
    trailing bytes** reports `atom input out of range` (range checks precede the parse).
  - atoms: a layout row naming the atom after a `0x8000_0001`-length atom is rejected with
    `atom id out of range` (id valid by the header count, past the last atom that decodes).
  - `NightCheckWrites`, with injected ranges (pure, so no address needs backing):
    - wrap (spec delta 13): cells ending **exactly at** `2^32` (`base = 0xFFFF_FFF0`,
      `len = 16`) pass this rule; cells **crossing** it (`base = 0xFFFF_FFF8`, `len = 16`)
      are `cells range wraps`; the same pair for `extraWrite`
      (`string-literal range wraps`).
    - each `Table` region in turn (atoms, gbind, layout, fuses, regex), with
      `extraProtected` **empty** and `block` empty: cells sharing one byte with it are
      `cells overlap an input table`. **The gbind case is the isolated proof of that
      protection**: its descriptor holds a real two-binding table, the cells are an
      8-aligned range inside the binding data (past the count word), and removing only the
      gbind comparison from `NightCheckWrites` must make it accept (mutant recorded in 4.2).
    - `extraProtected`: cells inside it, tables elsewhere: `cells overlap the descriptor`.
    - the block: cells inside `block`, at its first byte, at its last byte:
      `cells overlap the layout block`; cells adjacent below and adjacent above: accepted.
      The same five for `extraWrite` (`string-literal destination overlaps the layout
      block`).
    - order between the writes: cells overlapping a table **and** a wrapping `extraWrite`
      report `cells overlap an input table`; wrapping cells and an overlapping `extraWrite`
      report `cells range wraps`.
    - a zero-length `Table` region whose pointer lies inside the cells does not reject;
      an empty `cells` or `extraWrite` range is never rejected, wherever it points; cells
      overlapping `extraWrite` do not reject (the spec does not compare the two writes).
  - the **live** block: parse a good table into a block that the test keeps alive, take its
    real `range()`, and call `NightCheckWrites` with cells (then `extraWrite`) aimed inside
    that range and adjacent to it. No allocator behaviour is assumed and nothing is
    injected into production code: `NightCheckWrites` takes the block's range as an
    argument because `NightAcceptLayout` has to pass it one.
  - `NightAcceptLayout` end to end: cells overlapping the gbind payload and the layout
    input are rejected with the table reason; `layoutCellsPtr = 0` with rows is accepted
    (install writes no cell then, `NightRuntime.cpp:1782`, so there is no write range).
  - the block contract: after acceptance `out->accepted()` is true. Reuse of one accepted
    block object, three cases: (i) a second call that fails **in the parser** (trailing
    bytes); (ii) a second call that fails its **first** check (`layout input out of range`);
    (iii) a second call that fails **last**, in `NightCheckWrites` (cells on the layout
    input). After each: not accepted, `range()` empty. Moves: move **construction** from an
    accepted block (source not accepted and empty, target accepted with the same range);
    move **assignment** onto a target that already owns a different block (a test cannot
    observe that the old block was freed: that is verified by reading the move-assignment
    operator, and said so in the PR; the observable part is that the target is accepted
    with the source's range and the source is not).
  - Red output, exactly: the two input-range cases `expected "layout input out of range",
    got accepted` (and the atom one); the two order cases `expected "... out of range",
    got "trailing bytes"` (the stub parses first); the atom-id case is **green** (the
    parser already rejects it); every `NightCheckWrites` rejection case
    `expected "<reason>", got accepted`; the two end-to-end overlap cases likewise; reuse
    cases (ii) and (iii) are **red** (`block still accepted after a failed call`: the stub
    skips those checks, parses the valid bytes and accepts again); reuse case (i) is green
    (the stub resets first and the parser rejects), as are the move cases: regression
    cover. Say in the commit which cases are red.
- [ ] **4.2 Green commit.** `NightAcceptLayout`, in this order: reset `*out`;
  `NightInputRangeOk` for `{layoutPtr, layoutLen}` then `{atomPtr, atomLen}`;
  `NightCountAtoms`; `NightParseLayoutTable` with cells `{layoutCellsPtr, layoutCellsLen}`;
  `NightCheckWrites(env, extraProtected, layoutCellsPtr ? cells : NightRange{}, extraWrite,
  out->range())`; on any reason, reset `*out` and return it; set `accepted` as the last
  statement. `NightCheckWrites`: for each non-empty write, `end() <= 2^32`, so that the
  addresses compared are the addresses written (install computes `layoutCellsPtr + 8 * i`
  in `uint32_t`, `NightRuntime.cpp:1783`, and the copy is a `memcpy` to a 32-bit address);
  then `NightRangesOverlap` against the five `Table` regions (`NightEnv.h:34-43`),
  `extraProtected`, `block`.
  - Green: the unit-test command, `layout-table tests: <N> passed, 0 failed`; update
    `EXPECTED`.
  - Mutants recorded in the PR, each red on a named case, then reverted: the gbind
    comparison removed (the isolated gbind case accepts); the block comparison removed;
    `end() <= 2^32` changed to `<`; the range checks moved after the parse (the order cases
    report `trailing bytes`).

### Task 5: Both entry paths delegate; install reads the block

Production: about 46 new or changed lines (+ about 35 moved from `BuildBatchImpl`).
Tests: about 110 lines C++.

**Files:** `runtime/NightLayoutTable.h`, `runtime/NightInproc.cpp`,
`runtime/NightRegistration.cpp`, `runtime/NightRuntime.cpp`, `runtime/NightEnv.h`,
`docs/DESIGN.md`, `tests/runtime/layout_table_test.cpp`.

- [ ] **5.1 Red commit.** `NightInprocPrepare` as a move of today's code
  (`NightInproc.cpp:311-351`) in **today's order**: header checks, string-literal extent
  check and `memcpy` (`:331-341`), region words (`:343-351`); no accept call (the block is
  left empty; install does not take it yet). `BuildBatchImpl` calls it (behaviour-identical).
  Tests hand-build descriptors (5 header words, region words, tables) in the test's memory:
  - a good descriptor: accepted, `env` words rebased as `NightEnvRegionValue` does
    (`NightEnv.h:97-100`), the string-literal bytes copied to the destination, the block
    accepted;
  - a malformed table (partial row) -> rejected with the parser's reason, and the
    string-literal destination is byte-for-byte unchanged (today the copy happens first);
  - string-literal destination overlapping (a) the table's row-count word ->
    `string-literal destination overlaps an input table`, (b) the descriptor's
    `layoutCellsPtr` word -> `string-literal destination overlaps the descriptor`, each with
    a **valid** table and a source that differs from the destination bytes. For (b) the
    whole destination span must end at or before the first table byte, or the table reason
    (checked first) is the right answer: with 30 region words after H the header and region
    words are 140 bytes and the `layoutCellsPtr` word is at byte 76, so the test uses
    `strlitLen = 8` and asserts `76 + strlitLen <= 140` from the constants, not from these
    numbers; the whole
    descriptor buffer unchanged (`memcmp` against a copy taken before the call);
  - cells (8-aligned) overlapping the descriptor's global-binding payload ->
    `cells overlap an input table`; cells on the region words ->
    `cells overlap the descriptor`;
  - raw offsets: layout offset past `descLen`; layout length past `descLen - off`; the same
    two for the atom input -> rejected with `layout table outside the descriptor` /
    `atom table outside the descriptor`. One case uses an offset that only fails **before**
    rebasing: `off = 0 - descBase + k` (so `descBase + off` wraps to a small in-memory
    address `k`), which a check on the rebased word would accept;
  - `strlitLen = 0` with a nonzero `strlitAddr` inside the descriptor, and `strlitAddr = 0`
    with a nonzero length: accepted, nothing copied (today's `if (strlitAddr && strlitLen)`,
    `:333`: no write happens, so there is no write to check);
  - too short, wrong version, wrong region count, truncated region words: still rejected
    with today's messages (regression cover for the move).
  - Red output: `FAIL inproc_<case>` for the malformed table, both string-literal overlaps,
    both cells overlaps and the four raw-offset cases (`expected "<reason>", got accepted`,
    or `descriptor bytes changed`), and `FAIL inproc_good_block_accepted`.
- [ ] **5.2 Green commit.**
  - `NightInprocPrepare` in the spec's order: complete header check; the **raw** layout and
    atom offset and length words against the descriptor
    (`off <= descLen && len <= descLen - off`, the form at `NightInproc.cpp:334`), before
    any rebasing; region words into `*env`;
    `NightAcceptLayout(*env, memBytes, {descBase, descLen}, strlitAddr && strlitLen ?
    NightRange{strlitAddr, strlitLen} : NightRange{}, table)`; the string-literal extent
    check; the copy, last.
  - `BuildBatchImpl`: `NightLayoutBlock table; if (const char* why =
    NightInprocPrepare(desc, descLen, NightLinearMemoryBytes(), &env, &table)) return
    failBeforeInstall(why);` then `InprocHostInstall` (`:353`), then
    `night_runtime_install_env(cx, env, std::move(table))` (`:365`). Nothing else in the
    function moves.
  - `JS::NightActivate` (`NightRegistration.cpp:419-425`): after the `memcpy` into `env`,
    `NightAcceptLayout(env, NightLinearMemoryBytes(), {}, {}, &table)`; on a reason,
    `fprintf(stderr, "night: layout table rejected: %s\n", why); abort();` before install is
    entered; otherwise `night_runtime_install_env(cx, env, std::move(table))`.
  - `night_runtime_install_env` (`NightRuntime.cpp:1666`, declaration `NightEnv.h:119-120`):
    third parameter `NightLayoutBlock&& tableIn`; first statement
    `MOZ_RELEASE_ASSERT(tableIn.accepted(), "layout table not accepted")`, second
    `NightLayoutBlock table = std::move(tableIn);` (install owns it from here). The layout loop
    (`:1762-1799`) keeps its shape and reads `flags()`, `rowCount()` and each row from one
    `Cursor` advanced once per iteration; the `br.p + 4 <= br.end` guards and the
    `bound >= 16 ? ... : fields.size()` fallback (`:1789-1790`) go, since a parsed table has
    neither case. It keeps the `if (RtEnv(cx).layoutCellsPtr)` guard (`:1782`): H does not
    claim the destination is non-null. `BuildAtoms(env.atomPtr, env.atomLen)` (`:1694`) is
    unchanged.
  - `docs/DESIGN.md` (`:23`, `:48`): one sentence each: the layout table is checked before
    install by `NightAcceptLayout`; a rejected table is a clean in-process failure before
    the mount, and fatal at snapshot activation.
  - Green: the unit-test command, `layout-table tests: <N> passed, 0 failed`; then
    `cmake --build "$B" -j4; echo "exit $?"`; then
    `NIGHT_INPROC_STRICT=1 scripts/run-night-tests.sh "$B"; echo "exit $?"` and
    `NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B"; echo "exit $?"` with the base
    counts.
- [ ] **5.3 Real-path evidence (temporary edits, never committed; recorded in the PR with
  the applied diffs, commands and outputs).** The unit tests show the functions reject;
  these runs show that the two real callers hand them the real inputs, before the mount and
  before install. Malformed inputs are made by a **temporary change to the producer**, and
  the mount, the cleanup, install and the destinations are observed by **temporary
  `fprintf` lines**.

  Build directory, separate from the verified one, with its own Cargo target directory
  (the default `CARGO_TARGET_DIR` is `<build>/cargo`, `CMakeLists.txt:287-290`; do not set
  `NIGHT_CARGO_TARGET_DIR`):

  ```sh
  B_MUT=/home/user/nm-engine/build-prh-mut
  cmake -S . -B "$B_MUT" -DSPIDERMONKEY_DIST="$R/spidermonkey" \
    -DNIGHT_TOOLCHAIN_ROOT="$R/toolchain/clang" \
    -DNIGHT_SYSROOT="$R/toolchain/sysroot-wasm32-wasi"; echo "exit $?"
  grep -c '^NIGHT_CARGO_TARGET_DIR:PATH=$' "$B_MUT/CMakeCache.txt"     # 1: unset, so $B_MUT/cargo
  ```

  Procedure for every run: apply the instrumentation diff and exactly one mutation;
  `cmake --build "$B_MUT" -j4; echo "exit $?"`; run; save stdout, stderr and the status;
  **revert the mutation** (`git checkout -- <the mutated file>`, then re-apply only the
  instrumentation) before the next run. After the last run: `git checkout -- .`,
  `git status --porcelain` prints nothing, and the verified build `$B` (never built from a
  mutated tree) is checked again with the unit-test command and one strict night-test run.

  Instrumentation, in every run (`runtime/NightInproc.cpp`, `runtime/NightRuntime.cpp`,
  `runtime/NightRegistration.cpp`):
  - `fputs("MUT mount\n", stderr)` immediately before `InprocHostInstall` (`:353`) and
    `fputs("MUT mounted\n", stderr)` after it returned true;
  - `fputs("MUT install\n", stderr)` as the first line of `night_runtime_install_env`;
  - in `BuildBatchImpl`, before `NightInprocPrepare`: copies of (a) the descriptor bytes,
    (b) the `strlitLen` bytes at `strlitAddr`, (c) the `layoutCellsLen` bytes at
    `layoutCellsPtr` (words read straight from the header; in I4 the mutated pointer is
    inside the descriptor, so the range is backed); and one line `MUT src!=dst` or
    `MUT src==dst` comparing the string-literal source with (b). **An empty range is
    skipped entirely**: when `strlitLen == 0` (unseeded I0, I2, I4) or `strlitAddr == 0`,
    or `layoutCellsLen == 0` or `layoutCellsPtr == 0`, the capture for that range is empty,
    no pointer is formed from the null address, no `memcpy`/`memcmp` is called on it, and
    the later comparison treats it as unchanged; the `MUT src!=dst`/`src==dst` line is
    printed only after comparing a **non-empty** payload (so its absence in unseeded I0
    is expected, and its presence is required in every seeded run);
  - in `failBeforeInstall` (`:306-310`): compare (a), (b), (c) **before** anything is
    freed, print `MUT unchanged` or `MUT CHANGED <which>`; then, **after** the three cleanup
    operations (`InprocHostRelease`, the walk, the build output), `MUT cleanup done`;
  - in `JS::NightActivate`, before the accept call: `MUT ranges layout=<base>+<len>
    atoms=<base>+<len> mem=<memBytes>`.
  - in `JS::NightActivate`, after a successful accept: `MUT rows=<rowCount>
    cellsLen=<layoutCellsLen>`; the `MUT ranges` line also prints `cellsLen` and, when the
    value passed as `memBytes` is not the real one, `limit=<passed>` next to `mem=<real>`.

  **The string-literal copy is dead in today's producers** (spec delta 14):
  `AtomTable::strlit_blob` starts empty and nothing fills it
  (`compiler/src/wasm/translate.rs:835,865,981-983`), so in-process `strlitLen` and
  `strlitAddr` are always 0 (`inprocess.rs:431,462-464,489,519`) and no JavaScript fixture
  can change that. The runs that need a copy (I0s, I1, I3, I5, I6) therefore share one more
  **temporary guest-producer edit, "seed"**, never shipped: in `inprocess.rs`, the blob
  becomes `vec![0xA5u8; 8]` (`:489`) and the post-region callback (`:452-466`) allocates
  explicitly `alloc(cells_total.next_multiple_of(8) + 8)` and sets
  `strlit_addr = base + cells_total.next_multiple_of(8)`, regardless of the length it was
  given. The destination is then a backed, zero-filled 8 bytes
  (`InprocAlloc` uses `calloc`, `NightInproc.cpp:62-69`) and differs from the payload.
  The automated cover of the copy's ordering is Task 5.1's unit cases, which build their
  own descriptors.

  The `as_ptr() as u32` casts in the temporary producer edits are meaningful only in the
  guest build (wasm32, where the compiler shares the shell's linear memory); the host
  build of the same crate never runs them.

  Fixture `F.js`: a class with a two-store constructor, constructed once; two global `let`
  bindings and two global functions; and a line `print(new C(1).a + ":" + nightTierEnabled())`. Run directly:
  `NIGHT_INPROC_STRICT=1 "$B_MUT/bin/inproc-shell.sh" F.js; echo "exit $?"`. In-process
  rejections are reported by `InprocFail` as `night: inprocess: <reason>`
  (`NightInproc.cpp:84-94`); the prefix `night: layout table rejected:` belongs to snapshot
  activation only.

  Every negative run I1-I4 must show, all of: the exact stderr line with the named reason;
  the expected exit status (strict: non-zero); `MUT unchanged`; `MUT cleanup done`; and
  **neither** `MUT mount` **nor** `MUT install`.

  | Run | Temporary change | Must be observed (besides the common list) |
  |---|---|---|
  | I0 control | none (no seed) | exit 0; `MUT mount`, `MUT mounted`, `MUT install`, no `MUT cleanup done`; stdout `1:true`. Read off this run (print once): `strlitLen == 0` (the dead path, recorded as a fact); layout rows `R >= 1`; binding count `>= 2` (not merely `gbindLen > 0`: the count word is always written, `mod.rs:275`) and `gbindLen >= 12 + 8 * R`. If a precondition fails, change the fixture. |
  | I0s seeded control | seed | exit 0; the same markers; `MUT src!=dst` before the call; stdout `1:true`; after install the 8 destination bytes are `0xA5` (print them): the seeded copy really happens on the accepted path |
  | I1 malformed table | seed; `inprocess.rs`: `layoutLen: layout_len - 4` | `night: inprocess: partial row`; `MUT src!=dst`, so an early copy would have changed (b), and `MUT unchanged` says it did not. Not strict (same build, variable unset): exit 0, stdout `1:false`, stderr `... partial row; staying interpreted`, the same `MUT` lines. |
  | I2 atom input outside the descriptor | `atomPtr: u32::try_from(ENV_DESC_WORDS * 4 + body.len()).unwrap() + 4` | `night: inprocess: atom table outside the descriptor` |
  | I3 string-literal destination on the descriptor | seed; after `env_desc` is filled, header word 4 := address of the descriptor's `layoutCellsPtr` word (`env_desc.as_ptr() as u32 + 4 * (ENV_DESC_HEADER_WORDS + index)`). The edit itself asserts, in this run, `4 * (ENV_DESC_HEADER_WORDS + index) + strlit_len <= 4 * ENV_DESC_WORDS` (76 + 8 <= 140): the whole span ends before the first table byte | `night: inprocess: string-literal destination overlaps the descriptor` (were the span to reach the atom table, the table reason, checked first, would be the correct one); `MUT src!=dst`; `MUT unchanged` |
  | I4 cells inside the descriptor's binding data | after `env_desc` is filled, in **this** run: `A` = first multiple of 8 at or after `env_desc.as_ptr() as u32 + gbind_off + 4`; the edit asserts `A + 8 * R <= gbind address + gbind_len` (aligned, inside the binding data, backed) and prints `A`; `layoutCellsPtr` word := `A` | `night: inprocess: cells overlap an input table`. This run shows **pre-mount rejection on the real path** only; it cannot tell the gbind protection from the descriptor protection (the table lies inside the descriptor). The isolated proof is Task 4's gbind case and its mutant. |
  | I5 ordering control | seed; producer as I1; `NightInprocPrepare` moved after the successful `InprocHostInstall`, its failure returned through `InprocFail` directly (not `failBeforeInstall`, which is for an unmounted batch) | `MUT mount`, `MUT mounted`, then `night: inprocess: partial row`: the mount markers can appear in a rejection run |
  | I6 copy control | seed; producer as I1; inside `NightInprocPrepare`, the string-literal copy moved before the accept call | `MUT CHANGED strlit`: the unchanged-check can fail |

  Snapshot flow, on the round-trip fixture of Task 6 (run this part after Task 6). The tool
  step and the restore are separate commands with separate statuses:

  ```sh
  "$B_MUT/bin/nightmonkey" --shell "$B_MUT/bin/js" "$PWD/tests/fixtures/snapshot-roundtrip/main.js" -o "$B_MUT/m.wasm"; echo "tool exit $?"   # 0 in every run
  "$W" run "$B_MUT/m.wasm" > "$B_MUT/out.txt" 2> "$B_MUT/err.txt"; echo "restore exit $?"
  ```

  Every negative run must show: tool exit 0; restore exit non-zero; the exact line
  `night: layout table rejected: <reason>`; no `MUT install`; empty stdout.

  | Run | Temporary change | Must be observed |
  |---|---|---|
  | S0 control | none | restore exit 0; `MUT install`; stdout is the expected output with `night-tier: true`; `MUT rows=<n>` with **`n >= 1`** and `cellsLen = 8 * n`. Keep this run's stdout, stderr and `MUT ranges` line: the mutations of S1/S2 are computed from it. |
  | S1 layout input past memory | `main.rs`: `layoutLen` := a constant `len` chosen from S0's numbers so that `mem < layoutBase + len < 2^32` and `len <= 0x7FFF_FFFF` | `layout input out of range`; the `MUT ranges` line of this run confirms `mem < end < 2^32`. The table is now also malformed, and the range reason is the one reported. |
  | S2 atom input past memory | the same for `atomLen` | `atom input out of range`, with the same confirmation |
  | S3 cells length | `layoutCellsLen: 0` | `cells length does not match the row count`, and this run's `MUT ranges` line shows `cellsLen=0`. S0 shows a positive row count accepted with the producer's value; S3 shows the declared zero rejected: together, the consumer checks the field and the snapshot producer's value is the right one. |
  | S4 malformed table | `layoutLen: len - 4` | `partial row` |
  | S5 caller's memory size | **shell rebuilt** with `NightActivate` passing `uint64_t(env.layoutPtr) + env.layoutLen - 1` instead of `NightLinearMemoryBytes()`; then a **fresh image** made by the unmodified producer from the unmodified fixture (S0's image contains S0's shell and cannot be reused) | `layout input out of range`, no `MUT install`; `MUT ranges` shows the real `mem=` and the injected `limit=` one below the layout end: the verdict follows the value the caller passes, and every byte the parser could touch is backed. |

  No run hands the parser an extent that is not backed by memory with the range check
  disabled (revision 2's S5 did; removed).

  What these runs still do not show, stated in the PR: a read of in-memory bytes that
  happened before a check and left no trace. The order of reasons (unit tests in Tasks 3
  and 4; S1 on the real path) is the evidence for the order of checks.

### Task 6: Snapshot round-trip case

Production: 0 lines of runtime or compiler code. Tooling and fixture: about 24 lines bash,
12 lines JavaScript; tests: about 70 lines Python.

**Files:** `scripts/snapshot-roundtrip.sh`, `scripts/tests/test_snapshot_roundtrip.py`,
`tests/fixtures/snapshot-roundtrip/main.js`, `tests/fixtures/snapshot-roundtrip/expected.txt`.

Today the script compares the whole stdout of each restore with one expected file and
checks the exit status (`snapshot-roundtrip.sh:79-90`), which an inactive tier also
satisfies. It has two modes (`:31-37`): the built-in fixture (0 or 1 arguments) and a
caller's program with its own expected file (3 arguments; `test_explicit_build_dir_program_and_expected`,
`test_snapshot_roundtrip.py:148-158`, prints only `hi`). **The tier check applies to the
built-in fixture only**; the 3-argument mode keeps its exact-output contract.

- [ ] **6.1 Red commit (Python, fake binaries as today).** Two new tests, each red for its
  stated reason on today's script, nothing else changed:
  - `test_builtin_fixture_requires_a_tier_line`: both restores print exactly the expected
    file (no tier line). Expected: exit 1, stderr `restored snapshot: expected exactly one
    night-tier line`. Today: exit 0 (red: `AssertionError: 0 != 1`).
  - `test_passes_with_tier_lines`: the snapshot restore prints `night-tier: false` plus the
    expected output, the AOT restore `night-tier: true` plus it; expected: exit 0, and the
    call log shows **both** restores ran. Today: exit 1 with `restored snapshot output
    differs` (red for that message; the AOT restore is never reached).
  The fake runner prints one text for every module today (`RUNNER_PRINTS`, or the module's
  contents); the two outputs already differ per module through `SNAPSHOT_OUTPUT` and
  `AOT_OUTPUT`, which is enough.
  - Command: `python3 -m unittest discover -s scripts/tests -p test_snapshot_roundtrip.py -v; echo "exit $?"`
  - Red output: exactly those two tests fail, with the two messages above; every existing
    test passes.
- [ ] **6.2 Green commit.** `restore <label> <module> [<expected-tier>]`: with a third
  argument, split the output into lines matching `^night-tier: ` and the rest; require
  exactly one tier line (`expected exactly one night-tier line`) equal to
  `night-tier: <expected-tier>` (`expected night-tier: <v>`); then, as today, `cmp` the rest
  with the expected file. Built-in mode calls `restore snapshot "$snapshot" false` and
  `restore "AOT module" "$module" true`; 3-argument mode calls `restore` without a tier.
  In the same commit: the existing default-mode tests' fake outputs gain the tier lines
  (`SNAPSHOT_OUTPUT`, `AOT_OUTPUT` in `setUp`, `:111-112`). The two output-difference tests
  replace the whole fake output (`:160-166`), so **each override gets its correct tier
  line too** (`night-tier: false` + `expected + "extra\n"` for the snapshot,
  `night-tier: true` + the `6766` text for the AOT module); they must still fail with
  `output differs`, reaching `cmp`, not with a tier message. Three tests are added: wrong
  value on the AOT restore (`expected night-tier: true`), wrong value on the snapshot
  restore, and **the correct tier line printed twice** (`expected exactly one night-tier
  line`; a duplicate of a wrong value would also be caught by the value check and prove
  nothing about the count). For each of the three, show once that it goes red when its one
  check is removed from the script (the value comparison; the count), and record it.
  Fixture: a class with private fields (`class Box { #v = 1; #w = 2; constructor(k) {
  this.k = k; } sum() { return this.#v + this.#w + this.k; } }`), one instance created at
  the top level (in the snapshot) and one in `main()`, both printed; `main()` prints
  `"night-tier: " + nightTierEnabled()` (`shell/nightshell.cpp:109-118`, present in every
  shell). `Counter` and `Box` each have a constructor store, so the AOT table has rows
  (confirmed by runs S0 and S3 of Task 5.3, not assumed). `expected.txt` gains the two `box` lines
  and no tier line. Expected values come from the interpreter: run the fixture with
  `NIGHT_INPROCESS_OFF=1 "$B/bin/inproc-shell.sh"` plus a trailing `main()` call and compare.
  - Green: the unittest command passes with every test counted;
    `WASMTIME="$W" scripts/snapshot-roundtrip.sh "$B"; echo "exit $?"` prints
    `snapshot round-trip passed`; `bash -n scripts/snapshot-roundtrip.sh`.
- [ ] **6.3** What this lane covers, stated in the PR: H and pref-off behaviour only (the
  snapshot flow cannot set the pref; spec section 8, "Snapshot lane, end to end").

---

## Verification (maps to AGENTS.md "Verification")

Machine: 4 cores, 15 GB RAM. Run one heavy job at a time (a cargo build and a CMake build in
parallel exhaust the memory); `-j4`. Every command prints its own exit status; where output
goes through a pipe, `set -o pipefail` first.

**Engine release.** `engine/ENGINE_RELEASE` pins `tag=engine-v161.0-5` (JSOP semantics 3,
`compiler/src/opcodes/ff161.rs:12`). It is fetched and digest-verified at
`/home/user/nm-engine/rel161-5` (`spidermonkey/`, `toolchain/`, `testsrc/`). The older
directories do **not** match and must not be used: `e161r/` and `t161/` are `161.0-3`
(`JSOP_SEMANTICS_VERSION 2`; CMake's opcode-table check refuses them), `rel/` is `159.0-3`,
and `build-ff161`, `build-wt`, `build-dbgenv` were built against those. (Local note:
`scripts/fetch-engine-release.sh` uses `gh release download`, which needs GraphQL and is
blocked in this session; the fetch was done through a `gh` shim on `PATH`. Nothing in the
repository changes for that.)

```sh
cd /home/user/nightmonkey/.worktrees/pr-h
R=/home/user/nm-engine/rel161-5
B=/home/user/nm-engine/build-prh           # this branch
W=/home/user/nm-tools/wasmtime-v45.0.0-x86_64-linux/wasmtime
L=/home/user/nm-logs/pr-h; mkdir -p "$L"
grep -c . "$R/spidermonkey/MANIFEST.json" && test -d "$R/testsrc/js/src/jit-test"; echo "exit $?"
```

The reference for every "same count as the base" below is the build of the unmodified
base (`330ea26`) at `/home/user/nm-engine/build-prh-base`: **147 of 147 night tests pass in
both lanes** (`/home/user/nm-logs/prh-base-night-*.log`). Its jit-test totals in both lanes
are still to be recorded before Task 1 (same commands as below, with that directory).

**Build:**

```sh
cmake -S . -B "$B" -DSPIDERMONKEY_DIST="$R/spidermonkey" \
  -DNIGHT_TOOLCHAIN_ROOT="$R/toolchain/clang" \
  -DNIGHT_SYSROOT="$R/toolchain/sysroot-wasm32-wasi" > "$L/configure.log" 2>&1; echo "exit $?"
cmake --build "$B" -j4 > "$L/build.log" 2>&1; echo "exit $?"
test -x "$B/bin/inproc-shell.sh" && test -f "$B/bin/js" && test -x "$B/bin/nightmonkey" \
  && test -f "$B/bin/night-layout-test"; echo "exit $?"
```

**Rust** (all four; recheck the base before blaming a failure on H, AGENTS.md):

```sh
cargo fmt --all -- --check                                         > "$L/fmt.log" 2>&1; echo "exit $?"
cargo check --workspace --locked                                   > "$L/check.log" 2>&1; echo "exit $?"
cargo test --workspace --locked                                    > "$L/test.log" 2>&1; echo "exit $?"
cargo clippy --workspace --all-targets --locked -- -D warnings     > "$L/clippy.log" 2>&1; echo "exit $?"
grep -E '^test result' "$L/test.log"    # every line "ok"; night-compiler's count is not 0
```

**H's own unit tests** (wasm32): `python3 scripts/test-layout-table.py "$B"; echo "exit $?"`;
read `layout-table tests: <N> passed, 0 failed` with `N == EXPECTED`.
**Script tests:** `python3 -m unittest discover -s scripts/tests -v; echo "exit $?"`;
`bash -n scripts/snapshot-roundtrip.sh`; `scripts/check-engine-release.sh`; `actionlint`
(`/usr/local/bin/actionlint`).

**Local regressions, both lanes** (147 `.js` files under `tests/jit-test` at `330ea26`;
require `night tests: 147 passed, 0 failed`, the base's result, in each):

```sh
scripts/run-night-tests.sh "$B"                       > "$L/night-aot.log" 2>&1;    echo "exit $?"; tail -1 "$L/night-aot.log"
NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B" > "$L/night-interp.log" 2>&1; echo "exit $?"; tail -1 "$L/night-interp.log"
NIGHT_INPROC_STRICT=1 scripts/run-night-tests.sh "$B" > "$L/night-strict.log" 2>&1; echo "exit $?"; tail -1 "$L/night-strict.log"
```

The strict run is the one that matters for H: without it a table H wrongly rejects would
fall back to the interpreter and every test would still pass.

**jit-tests, both lanes** (full run; the earlier full runs on this machine took about 28
minutes compiled and 5 interpreted, `/home/user/nm-logs/jit-driver.log`). Strict in the
compiled lane, as `scripts/ci-suite.sh:57-71` runs it. The first argument is the test-source
tree (`scripts/run-jit-tests.sh:4`), here the release's `testsrc/`:

```sh
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage \
  scripts/run-jit-tests.sh "$R/testsrc" "$B" -- --format=automation > "$L/jit-aot.log" 2>&1; echo "exit $?"
NIGHT_INPROCESS_OFF=1 \
  scripts/run-jit-tests.sh "$R/testsrc" "$B" -- --format=automation > "$L/jit-interp.log" 2>&1; echo "exit $?"
grep -E '^(Passed|Failed):|passing execution results verified' "$L/jit-aot.log" "$L/jit-interp.log"
```

Read `Passed`, `Failed: 0` and the "passing execution results verified" count; compare with
the base build. Scoped jstests are not required: H touches no language semantics. Say so in
the report.

**Shipping snapshot flow** (required: H changes snapshot activation):

```sh
WASMTIME="$W" scripts/snapshot-roundtrip.sh "$B"; echo "exit $?"     # the gate, with the tier line
"$B/bin/nightmonkey" --shell "$B/bin/js" "$PWD/tests/fixtures/snapshot-roundtrip/main.js" -o "$B/program-aot.wasm"; echo "exit $?"
"$W" run "$B/program-aot.wasm"; echo "exit $?"                        # compare with the interpreter's output
```

`wasmtime` here is 45.0.0; the workspace locks the library at 45.0.3 for `wasm-jit-runner`.
The round trip runs a plain WASI module, so the patch difference is not expected to matter;
state the version used in the report. Without `$W` the script exits 2, which is a missing
prerequisite, not a pass.

**Real-path evidence:** the runs of Task 5.3, with their outputs, and the proof that the
tree and build were restored afterwards.

**What each check would show if H were wrong:** a wrongly rejected table: the strict
night/jit runs fail with `night: inprocess: <reason>` in stderr, and the round trip aborts
at the AOT restore with `night: layout table rejected: <reason>`; a wrongly accepted table:
the named unit case fails; an entry path that does not delegate, or delegates after the
mount or with the wrong inputs: the named run of Task 5.3 shows `MUT mount`/`MUT install`
or the wrong reason.

**Hosted:** the PR tier runs fmt/check/test/clippy, the script tests, the engine build, the
new contract step, local regressions and the `JIT_SUBSET` jit-tests in both lanes. The
snapshot flow is not a hosted gate (AGENTS.md), so its local result is the only evidence.
Check live branch protection before calling any job required.

## Estimates

| Task | Production lines (new or changed logic) | Test and tooling lines |
|---|---|---|
| 1 Harness and primitives | 38 (+25 moved) | 140 C++, 35 Python, 16 CMake, 4 workflow |
| 2 `layoutCellsLen`, ABI 13 | 12 | 10 Rust |
| 3 Parser and block | 78 | 230 C++ |
| 4 `NightAcceptLayout`, `NightCheckWrites` | 40 | 140 C++ |
| 5 Entry paths, install | 46 (+35 moved) | 110 C++ |
| 6 Round-trip case | 0 | 24 bash, 12 JS, 70 Python |
| **Total** | **about 215** (range 185-240), plus about 60 moved | about 790 |

Against the spec's **135-185**: about 1.35x the spec's midpoint, the top of the range 1.3x
the spec's top; inside the 2x signal. Revision 1 estimated about 190; review round 1 added
about 20 lines (the write-range wrap rule, the accepted bit and its assertion, raw-offset
checks for both inputs, the explicit check order, the page conversion, the comparison
counter); round 2 added about 5 (`NightCheckWrites` as its own function, the reset and
move rules of the block, the allocation-failure reason) and removed the macro. The remaining excess over the spec is the `NightLayoutBlock` class and
`NightInprocPrepare`, which the spec counted as part of the parse and of the in-process
function. Test lines are about 3.7x production: the surface is a parser with about fifteen
independent rejection rules, two range predicates and an ordering rule, and each case is one
defect on a good table. Six tasks against the spec's five: the spec's "parse" task is split
into primitives (1) and parser (3) so each is independently verifiable; within org.md's
limit of 7.

## Spec deltas (found by reading `330ea26`; none is silently adopted)

1. **`NightLayoutTable` is already a type.** `runtime/NightRuntime.cpp:289-299` defines
   `struct NightLayoutTable` (the runtime's `rows`/`extLen`/`claims`/`anyTypes` state, reached
   through `RtLayouts(cx)`). The spec uses that name for the parser's owned copy. This plan
   names the owned copy `NightLayoutBlock` and leaves the existing type alone.
2. **`Maybe<...>` cannot carry the reason.** The spec's signature returns
   `Maybe<NightLayoutTable>`, and the same section requires
   `night: layout table rejected: <reason>`. The plan returns `const char*` (null = accepted)
   with the block as an out-parameter, published only on full success.
3. **The parse needs a named caller that owns the whole sequence.** The spec describes the
   order (ranges, atom count, parse, overlap) twice, once per flow. To satisfy "all entry
   paths delegate to that owner" the plan adds `NightAcceptLayout` as the owner of the
   sequence; `NightParseLayoutTable` stays pure. The in-process pre-mount steps move from
   `BuildBatchImpl` into `NightInprocPrepare` so that the order "every check, then the copy"
   is testable without mounting anything. (The spec calls the in-process function
   `CompileInProcess`; the descriptor code is in `BuildBatchImpl`, `NightInproc.cpp:171`,
   which `CompileInProcess` and the deferred trigger both reach.)
4. **Test vehicles.** The repository has a native C++ host contract test
   (`tests/inproc-host/yurt.cpp`, substituted FFI, mount observations) but no wasm32 harness
   for runtime code, and no way to hand a malformed table to the real in-process lane or to
   `JS::NightActivate` in a shipped binary; H may not add a hook (PR T, and section 8
   confines hooks to `js-inproc`). So: (a) case-by-case rejection is tested on
   `NightParseLayoutTable`, `NightAcceptLayout` and `NightInprocPrepare` in one wasm32-wasi
   executable (the spec's "run in the in-process lane" is read as "run as wasm32"); (b) the
   real callers are shown with **real malformed producer output** and direct observation of
   the mount, the cleanup, install and the destination bytes, by temporary uncommitted
   edits (Task 5.3). Revision 1 used a forced parser rejection and `nightTierEnabled()` for
   (b); all three reviewers rejected that, correctly: the flag is set at
   `NightInproc.cpp:433`, long after the mount at `:353`. Consequence to accept: (b) is
   evidence recorded in the PR, not a test that runs in CI.
5. **`layoutCellsLen` is appended at the end of `NIGHT_ENV_REGIONS`** (after
   `methodCellsLen`, `NightEnv.h:62`), not "beside `layoutCellsPtr`" (`:48`): entries may
   only be appended (`:22-23`). The spec's `NightEnv.h:33-48` is the macro's first half; the
   list runs to `:62`.
6. **`LayoutRowIsPrefix` and the two `std::equal` sites.** 6.1 says the function replaces
   them; the PR H row lists the function, and PR 1a's row lists only the Rust
   `row_is_prefix`. The plan does the replacement in H (two one-line edits) so the relation
   has one owner from the PR that introduces it. Both sites are **strict** today
   (`cand.size() <= atoms.size()` skips), so they keep that test in front of the non-strict
   function.
7. **A table shorter than 8 bytes** is silently treated as "no rows" today
   (`NightRuntime.cpp:1766`). Under "exactly the bytes its counts imply" the plan rejects it.
   Both producers call the one serializer, which always writes the 8-byte header
   (`mod.rs:189-192`; `inprocess.rs:493`, `main.rs:636`), so no valid table is affected: the
   valid empty table is 8 bytes with count 0.
8. **`nfields <= 16` holds for every table the compiler writes** (`LAY_CAP = 16`,
   `compiler/src/constants.rs:73`). Trace of every row builder in
   `compiler/src/likelier/emit.rs`: constructor expansion collects through
   `LayoutRow::push`, which refuses the 17th name (`:104-110`; `collect`, `:279-315`,
   delegated names included); a two-phase `full` row is used only if `full.len() <= LAY_CAP`
   (`:811`) and a local-fill row only if `prefix.len() + fill <= LAY_CAP` (`:1046`);
   literal rows over the cap are dropped before any key is assigned (`:852-855`);
   post-construction extensions stop at the cap (`:742`); per-prototype rows over the cap
   are dropped (`:1448-1451`). The key assigners (`:1223`, `:1233`, `:1332`, `:1456`, `:757`)
   only forward those rows. The `<= 16` filter and `.min(16)` at `wasm/mod.rs:1336,1348`
   are redundant, as the comment at `mod.rs:1468` says. A passing strict suite is
   supplementary evidence.
9. **Line references that moved** (content matches, numbers do not): `ByteReader` is
   `NightRuntime.cpp:153-165` (end pointer `:157`, `remaining()` `:158`; spec `:150-156`);
   `BuildAtoms` is `:1578-1619` and its length test is `:1594` (spec `:1576-1598`, `:1591`);
   the add hook's `std::equal` is `:7820-7824` (spec `:7821-7825`); the in-process header
   check is `NightInproc.cpp:311-326` (spec `:313-326`); `BuildGlobalBindingKeys` is called
   at `NightRuntime.cpp:1815` (spec `:1810-1818`); regex pattern pointers are taken at
   `:1718` (spec `:1693-1695`).
10. **The same wrapping multiply exists in the global-binding reader**
    (`NightRuntime.cpp:1543`, `size_t(clen) * 2 + sizeof(uint32_t)`). The spec fixes only the
    atom walk and forbids further checks in H; the plan leaves it and lists it for the
    follow-up the spec already names ("The in-process reader trusts descriptor-named
    destinations", follow-up 2). File it with the PR.
11. **Local verification inputs.** No pre-existing directory under `/home/user/nm-engine`
    matched `engine/ENGINE_RELEASE`; the pinned release is now at `rel161-5` and `wasmtime`
    45.0.0 at `/home/user/nm-tools` (see Verification).
12. **Size.** About 215 production lines estimated against 135-185, and 6 tasks against 5
    (see Estimates).
13. **A write range may not pass `2^32`** (new in revision 2; Astra, round 1). The spec
    compares the ranges "in 64 bits" and separately says H does not check that a destination
    lies inside linear memory. But install stores to `layoutCellsPtr + 8 * i` computed in
    `uint32_t` (`NightRuntime.cpp:1783`), so a cell range that crosses `2^32` is compared as
    one interval and written as another (the tail lands at address 0). The overlap rule
    means nothing for such a range. The plan rejects a write range whose 64-bit end exceeds
    `2^32` (an end exactly at `2^32` is allowed), for the cells and for the string-literal
    destination. This is one comparison per write and is the precondition of the overlap
    rule, not a memory-bounds check; it is nevertheless a check the spec does not list, in a
    section that says none is to be added. **User decision (2026-12-08, after round 2):
    "Add it to H."** It is part of H. A valid producer cannot be affected: both producers
    carve the destinations out of real allocations below `2^32`.
14. **The string-literal copy is unreachable with today's producers** (new in revision 4;
    Codex, round 3; verified). `AtomTable::strlit_blob` is initialized empty
    (`translate.rs:865`) and has no writer (`grep -rn 'strlit_blob' compiler nightmonkey
    guest` finds **no writer**: the field, its empty initializer and its getter in
    `translate.rs`, and the read-only producer call sites `mod.rs:2400`, `inprocess.rs:489`
    and `main.rs:645`), so the in-process
    descriptor always carries `strlitLen = 0`, `strlitAddr = 0`, and the snapshot tool
    places and writes an empty blob (`nightmonkey/src/main.rs:645,662,669`). The spec treats
    the copy as a live write (`NightInproc.cpp:331-340`, "unchecked today"). H still guards
    it as specified: the reader code exists and a producer may fill the blob again. But on
    the real path the guard can only be shown with a seeded producer (Task 5.3), and its
    standing cover is the unit tests of Task 5.1. A fact for the PR description; no scope
    change.

15. **The parser checks an owned copy of its input** (code review round 1, Astra; as built).
    The plan allocated the block last, so that no allocation was sized from an extent not
    yet known to be backed. But on the snapshot path the layout range is only known to be
    inside linear memory, not owned: it can name free heap memory that the parser's own
    allocations reuse. A scratch store could then change bytes already checked (a row's
    `nfields` sized a copy into a 16-word stack array), and the final copy could hand install
    bytes that differ from the checked ones. `NightAcceptLayout` checks the input range
    before parsing, so a copy sized by `layout.len` is bounded by real memory and the
    allocate-last reason no longer applies. After check 1 the parser now copies the input
    once (`memmove`, since the range may overlap the new buffer) into the buffer that
    becomes the block, and checks 2-7 read only that copy; `fieldsOf` aborts on a count over
    16. Red: `parse_input_in_reused_heap`. The block carries the accepted atom count;
    install reserves with it and asserts that the walk built that many atoms.
16. **The block owns a copy of the atom table** (code review round 2, Codex and Astra; as
    built). Install walked the atom input range itself, and its own allocations (the
    reserve, each string) can reuse memory a snapshot's atom range names: payload bytes
    could change mid-walk, and a copy could overlap its destination. The count assert
    catches neither. `NightAcceptLayout` now copies the atom input first (`memmove`, sized
    by the range-checked length; a failed allocation is `out of memory`), counts the copy,
    and hands it to the block, which frees it with the layout words. `BuildAtoms` reads only
    `atoms()`; the count assert stays. The write check protects the copy like the layout
    words (reason `... the layout block`). Both entry paths take the copy; in-process the
    input is the live descriptor, where it is harmless. Red: `accept_owns_atom_copy`.

## Review log

### Round 1 — plan at `954e977` — Claude, Codex, Astra: CHANGES REQUIRED

Each finding was checked against `330ea26` before it was acted on. None was rebutted.

| # | Finding (who) | Verified | Disposition |
|---|---|---|---|
| 1 | `NightLinearMemoryBytes` multiplies at 32 bits (all three) | yes: `__builtin_wasm_memory_size` returns a 32-bit `size_t` on wasm32; 65,536 pages gives 0 | `NightPagesToBytes(uint32_t)` widens first; unit case at 65,536 pages (Task 1) |
| 2 | Parser must check `nfields` and `rowCount` before arithmetic on them (Claude M2) | yes: `4 * (2 * nf + 1)` wraps for `nf >= 0x2000_0000` | binding check order with reasons; `nfields = 0x2000_0000` case; order-of-reason cases; swap mutant (Task 3) |
| 3 | A default-constructed block can reach install (Claude L3, Codex, Astra) | yes: `&&` binds to any block | accepted bit set only by `NightAcceptLayout`; `MOZ_RELEASE_ASSERT` in install; publication test (Tasks 4, 5) |
| 4 | Delta 4 rejected: forced rejection proves neither real-path rejection, ordering nor "nothing mounted" (Codex High, Astra High 2) | yes: `nightTierEnabled` reads `gNightActivated` (`nightshell.cpp:109-113`), set at `NightInproc.cpp:433`; the mount is `:353`; `run-night-tests.sh` takes only a build dir and hides passing stdout (`:10-14`, `:64-99`) | Task 5.3 rewritten: temporary producer mutations (I1-I5, S1-S5), temporary `MUT` observation lines for mount, cleanup, install and destination bytes, direct `inproc-shell.sh` runs with a control; delta 4 rewritten |
| 5 | Cell range crossing `2^32` is checked one way and written another (Astra High 1) | yes: `NightRuntime.cpp:1783` adds in `uint32_t` | write-range rule in `NightAcceptLayout`, exact-end and crossing cases; spec delta 13 |
| 6 | Descriptor-extent checks must use raw offsets; `extraWrite` empty unless both strlit words are nonzero (Claude L5, Astra 3, Codex Low) | yes: `NightEnvRegionValue` adds `descBase` in 32 bits (`NightEnv.h:97-100`); `NightInproc.cpp:333` | raw-word checks before rebasing for layout **and** atoms, wrap-on-rebase case, two strlit no-write cases (Task 5) |
| 7 | Test executable needs `${SM_CXX_CMD}` at link time; `clock()` needs the emulated clock library; prefer a deterministic bound (Claude L6, Codex, Astra 4) | yes: `night_engine_target` sets compile options only (`CMakeLists.txt:193-198`); the shell links with `${SM_CXX_CMD}` (`:355`) | link options from the first commit; comparison-count bound through a test-defined macro, no clock (File structure, Task 3) |
| 8 | Task 6 red predictions wrong; 3-argument mode overlooked (Codex, Astra 5) | yes: the script `cmp`s whole stdout of the snapshot restore first (`:79-90`); `test_explicit_build_dir_program_and_expected` prints only `hi` | red commit reduced to two tests that are red for their stated reasons; wrong-value and duplicate tests move to the green commit with per-check mutants; tier check only in built-in mode |
| 9 | `EnvLayout::layout_cells_len()` cannot be called at `mod.rs:1223`; `% 8` assertion redundant; snapshot producer value unverified; strict mode for the smoke (Codex, Astra 6, Claude nit) | yes: `EnvLayout` is built at `mod.rs:1699` | free function `layout_cells_len(rows)`; row count read from the serialized word; `% 8` dropped; strict run in 2.3; run S3 checks the snapshot value and that the fixture has rows |
| 10 | Task 4 extent test proves a verdict, not read order (Codex, Astra Low) | yes | tests described as verdict-and-reason; order-of-reason cases added; S1 on the real path |
| 11 | Prefix tests green in the red commit (Astra Low) | yes | stub omits the element comparison; `std::equal` sites change only in the green commit; strict-vs-non-strict mutant recorded |
| 12 | Install must use a sequential cursor (Codex, Astra) | yes: a by-index accessor without the freed index would rescan | `Cursor` only; no by-index accessor |
| 13 | `run-night-tests.sh` takes no file (Claude L4, Astra) | yes | probe runs go through `inproc-shell.sh` with a control run |
| 14 | `tee \| tail` masks the exit status (Codex, Astra) | yes | redirect to a log, print the status, then `tail` |
| 15 | ABI inventory incomplete (Codex, Astra) | yes: `guest/src/lib.rs:5-6`, `snapshot/src/ffi.rs:83`, `compiler/src/lib.rs:291-298`, `main.rs:767-769`; the in-process caller is `BuildBatchImpl` | rows added; owner table and delta 3 corrected |
| 16 | Delta 8: close the `LAY_CAP` audit (Codex, Astra) | yes, each cited site read | delta 8 rewritten as the trace |
| 17 | Nits (Claude): `EARLY_KEY_MAX` is `mir/abi.rs:94`; `NightCountAtoms` is 0 for `atomLen < 4` and `reserve` needs a count; `LinMem`/`ByteReader` are global-namespace; `NightEnv.h` needs a forward declaration; red-output lists inexact; overlap predicates should take 32-bit operands (Codex) | yes | each corrected in place (Task 3, Task 1, File structure, Tasks 4 and 5 red lists, `NightRange` now holds two `uint32_t`) |
| 18 | Owned-block overlap: keep a test, add no production injection interface (Codex nit) | n/a | the test finds the block's address by a prior run and fails, not skips, if the allocator does not repeat it (Task 4) |
| 19 | Environment (coordinator) | checked: `rel161-5` has `spidermonkey/`, `toolchain/`, `testsrc/`; `wasmtime 45.0.0` runs | Verification rewritten; base build directory named |

### Round 2 — plan at `3f21384` — Claude, Codex, Astra: CHANGES REQUIRED (production design accepted; findings on evidence and tests)

Each finding was checked against `330ea26` and the round-2 plan text. One is rebutted in
part (row 12).

| # | Finding (who) | Verified | Disposition |
|---|---|---|---|
| 1 | I4 is rejected on alignment before the overlap check; `gbindLen > 0` holds with no bindings; I4 cannot tell the gbind check from the descriptor check (all three) | yes: tables are packed bytewise (`inprocess.rs:503-519`); the count word is always written (`mod.rs:275`); the table lies inside the protected descriptor | I4 uses the first 8-aligned address inside the binding data, with preconditions read from I0, exact reason named, and is claimed only as pre-mount rejection; the isolated gbind case with empty `extraProtected` and its mutant are in Task 4 |
| 2 | S5 hands the parser a 2 GiB extent with the range check defeated (all three) | yes | S5 is now the unmodified image with `memBytes = layoutEnd - 1`; S1/S2 lengths are chosen from S0's printed ranges with `mem < end < 2^32` confirmed per run; allocation and copy only after checks 1-7, `out of memory` reason (Task 3, check 8) |
| 3 | Owned-block test depends on allocator reuse (all three) | yes | removed; `NightCheckWrites` is a pure function taking the block's range, tested with injected ranges and with a live block's real `range()`; no production injection interface |
| 4 | `MUT` markers prove less than claimed: cleanup marker at entry, cell destination not observed, idempotent copy undetected, I5 routed through pre-mount cleanup; no control for `MUT CHANGED` (Claude L4, Codex, Astra) | yes | marker after the three cleanup operations; cell destination captured; `MUT src!=dst` precondition; I5 returns through `InprocFail` after `MUT mounted`; I6 added; common must-observe list for I1-I4 |
| 5 | Parser swap mutant survives the `0x2000_0000` case (Codex, Astra) | yes: the wrapped extent is 4, 3c passes, 3b still rejects | case kept as overflow cover (its mutant is "3b removed"); `nfields = 17` with no payload added as the swap killer |
| 6 | Task 4 atom-order case needs a malformed layout; the out-of-range-plus-trailing case is not `got accepted` under the stub (Codex, Astra) | yes | both corrected; red list rewritten case by case |
| 7 | Task 6: the two output-difference tests override the whole fake output; the duplicate negative must duplicate the correct value (Codex) | yes: `test_snapshot_roundtrip.py:160-166` | both overrides get their tier line; duplicate test uses the correct value twice |
| 8 | `$B-mut` never defined or configured; shared Cargo target dir; restore between runs; `git status --porcelain` (Codex) | yes; the default target dir is per build dir (`CMakeLists.txt:287-290`) | `B_MUT` defined and configured explicitly, cache checked, per-run revert, porcelain check |
| 9 | Accepted-block contract across moves and reuse; "by value" vs `&&` (Codex, Astra, Claude nit) | yes: the text said both | one contract stated in "Owners": `&&`, install moves it into a local, moves clear `accepted`, private setter with one friend, `NightAcceptLayout` resets first; reuse and move tests |
| 10 | `layoutCellsPtr == 0`: no write, so no write range (Claude nit) | yes: `NightRuntime.cpp:1782` | empty cells range passed to `NightCheckWrites`; end-to-end case |
| 11 | Comparison-count macro in the production header (Claude nit) | n/a | replaced by a defaulted template parameter `OnCompare` |
| 12 | Task 1 lists nine failures and predicts eight (Astra, Claude) | **no**: the list has eight names (three range, two overlap, two prefix, one atom); the page cases are green because `NightPagesToBytes` is not a stub | count kept at eight, the breakdown now written out so it cannot be misread |
| 13 | The wrapper must forward output on failure and distinguish runner failure from a count mismatch (Codex) | yes | specified in File structure and in Task 1's red output |
| 14 | In-process prefix is `night: inprocess:` (`InprocFail`), not `night: layout table rejected:`; check the actual overlap strings (Astra, Codex) | yes: `NightInproc.cpp:84-94` | Verification and Task 5.3 corrected; overlap reasons are binding strings (Task 4) asserted in Tasks 4 and 5 and in I3/I4 |
| 15 | `as_ptr() as u32` in temporary edits is guest-only (Claude nit) | yes | stated in Task 5.3 |
| 16 | Delta 13 needs the user's sign-off (Codex, Astra) | n/a | user decision recorded: "Add it to H" |
| 17 | Base reference (coordinator) | logs named | Verification cites `build-prh-base`, 147/147 in both lanes |

### Round 3 — plan at `a1fd3de` — Claude: APPROVED with nits; Codex, Astra: CHANGES REQUIRED (evidence plan only)

Each finding was checked against `330ea26`. None is rebutted. The reviewers upheld the
round-2 partial rebuttal (Task 1 names eight failures).

| # | Finding (who) | Verified | Disposition |
|---|---|---|---|
| 1 | The string-literal blob is never filled, so I0 cannot show `strlitLen > 0`, I3 has no write and I6 no copy (Codex High) | yes: `translate.rs:835,865,981-983` are the only uses of the field; `inprocess.rs:462-464,489,519`; the snapshot producer writes the same empty blob (`main.rs:645,662,669`) | shared temporary "seed" edit for I0s, I1, I3, I5, I6; I0 records `strlitLen == 0`; spec delta 14; fixture no longer claims a literal |
| 2 | S5 cannot restore S0's image: it contains S0's shell (Codex, Astra) | yes: the tool transforms the shell it is given (`main.rs:194`, `:774`) | S5 rebuilds the shell with the caller mutation and makes a fresh image from the unmodified producer and fixture; S0's output kept; real `mem` and injected `limit` logged |
| 3 | "3b removed" is not deterministic on the `0x2000_0000` fixture: 3d walks atom ids past the payload (Codex, Astra) | yes | that fixture is a plain exact-reason regression; the guard-removal mutant uses a fully backed 17-field row, run in isolation; the truncated `nfields = 17` case stays the swap killer |
| 4 | I3's reason depends on `strlitLen`: the span must end before the first table byte (Claude, Astra) | yes: after H the `layoutCellsPtr` word is at byte 76 and the tables start at 140 | the seed is 8 bytes; I3's edit asserts the inequality from the constants in that run; the same bound stated and asserted in Task 5.1 case (b) |
| 5 | I4 must compute its address from the mutated run's own descriptor (Codex) | yes: the base is that run's `Vec` allocation | `A` computed, asserted aligned and backed, and printed in the I4 run |
| 6 | Install must move explicitly; move construction and assignment tested separately, with an owning target; empty range after a late rejection (Codex) | yes | stated in Owners and 5.2; three reuse cases and two move cases in Task 4 |
| 7 | S3 alone does not show the table has rows (Codex) | yes | S0 records `rows >= 1` and `cellsLen`; S3 records the declared zero |
| 8 | Task 4 stub: the reuse test is red, not green (Astra) | yes: the stub skips the range check, parses the valid bytes and accepts again | predicted red for the first-check and last-check cases; a parser-failing second call added as the case that is green under the stub |
| 9 | Reason order between the two writes was ambiguous (Claude nit) | yes: the "Reasons" paragraph and 4.2 disagreed | one order: cells completely first, each write wrap then overlaps; two test cases |
| 10 | The row index must not be a `std::vector` (Claude nit) | yes: exceptions are off, a failed allocation would abort | `malloc`'d array sorted with `std::sort` |

### Round 4 — plan at `64532d5` — Claude, Codex, Astra: APPROVED with nits

Wording and test-procedure text only; no design change. All nits folded in.

| # | Nit (who) | Disposition |
|---|---|---|
| 1 | Task 3.3 needs a way to run one case in isolation (Claude) | the test executable takes an optional case-name argument; the command is given; wrapper and `EXPECTED` unchanged |
| 2 | The move-assignment test cannot observe the free of the target's old block (Claude) | stated: verified by reading the operator, and said so in the PR |
| 3 | Instrumentation must skip empty ranges; `MUT src!=dst` only after comparing a non-empty payload; no pointer arithmetic or libc byte operation on a null address in unseeded I0 (Codex, Astra) | stated in the instrumentation list |
| 4 | I5 missing from the seed-run list (Codex) | added |
| 5 | The search finds no *writer*; it also finds the producer call sites (Codex) | delta 14 reworded, call sites named |
| 6 | The seed allocation must be explicit (Astra) | `alloc(cells_total.next_multiple_of(8) + 8)` |


### Code review round 3 — code at `a955345` — Claude, Astra: APPROVED with nits; Codex: one Medium, rebutted

| # | Finding (who) | Disposition |
|---|---|---|
| 1 | Medium (Codex): the atom copy's allocation can reuse freed heap that the layout input names, so the layout bytes can change before the parser copies them | Rebutted, no code change (coordinator). Any allocation made before both copies can do this. Whatever bytes the parser copies are the bytes it validates and the bytes install reads, so memory safety and the checked-equals-installed property hold. |
| 2 | Nit (Astra): the move tests do not check the atom copy | Both tests now check that the destination gets the source's `atoms()` range and that the source's range becomes empty. Mutants that drop `atoms_` in either move turn the matching case red; reverted. |
| 3 | Nit (Claude): a comment line in `NightLayoutTable.h` is longer than 80 columns | Reflowed, together with the two other lines over 80 in that file |
| 4 | Nit, optional (Claude): name the atom-copy overlap "the accepted block" | Left as is. The reason string is shared with the layout words, so changing it is more than a one-line change. |
