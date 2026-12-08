# PR H: check the layout table once, before any write — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-h` (branch `pr-h`).

Revision 2 (after plan review round 1; see the review log at the end).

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
  (The one addition this plan makes, the write-range wrap rule, is spec delta 13.)
- No fault-injection hook, environment variable or test-only code path in the shipped
  binaries. Task 5.3 uses temporary, uncommitted edits in the worktree.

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
| "The layout table is valid, and the writes H controls do not land on what install reads": the ordered sequence input ranges -> atom count -> parse -> write ranges -> overlap | `NightAcceptLayout` in `runtime/NightLayoutTable.h`. It alone marks a block accepted. | in-process: `BuildBatchImpl` (`runtime/NightInproc.cpp:171`, the one function both the eager and the deferred trigger reach through `BuildBatch`, `:438-470`, `:549-553`) through `NightInprocPrepare`; snapshot: `JS::NightActivate` (`runtime/NightRegistration.cpp:402`) |
| Table validity (internal consistency) | `NightParseLayoutTable`, called only by `NightAcceptLayout` (and unit tests) | as above |
| "An atom decodes completely" | `NightWalkAtoms` (`NightCountAtoms` is the walk with no visitor) | `NightAcceptLayout` (count), `BuildAtoms` (`NightRuntime.cpp:1578`) |
| A readable, representable input range | `NightInputRangeOk` | `NightAcceptLayout`, for the layout and atom inputs |
| Range overlap, 64-bit, over 32-bit wire values | `NightRangesOverlap` | `NightAcceptLayout` |
| Prefix relation over wire values | `LayoutRowIsPrefix` | the bound recomputation; the add hook (`NightRuntime.cpp:7820-7824`); the slot-table builder (`:7623-7627`) |
| The in-process pre-mount order (header, raw offsets against the descriptor, region words, accept, string-literal extent, copy) | `NightInprocPrepare` in `runtime/NightLayoutTable.h` | `BuildBatchImpl` |
| ABI version | `NightAotAbiVersion` (`runtime/NightRegistration.h:33`), existing | scraped by `compiler/build.rs:50,88` and `snapshot/build.rs:35-49` |
| Byte size of the cell table for `n` rows | `layout_cells_len(n)` in `compiler/src/wasm/mod.rs` | `layout_env` (`mod.rs:1223`, where no `EnvLayout` exists yet), `compiler/src/wasm/inprocess.rs:535`, `nightmonkey/src/main.rs:751` |

Install (`night_runtime_install_env`) is not an entry path of the check: it takes the block
by value and release-asserts that `NightAcceptLayout` accepted it. A default-constructed or
parsed-only block (an accepted table may have zero rows, so "empty" is not the test) fails
that assertion.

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

// The accepted words, one malloc'd contiguous block; move-only.
//   flags(), rowCount(), range() (the block itself, as a NightRange), accepted()
//   Cursor: sequential reader for install: next() -> {nfields, fields, bound, claims}.
// There is no by-index row accessor: the parser's sort uses a temporary index of row
// offsets that is freed before it returns, so nothing can rescan from the start per row.
class NightLayoutBlock;

// Pure. nullptr = the table is consistent (and *out filled, not yet "accepted");
// otherwise the reason, a static string.
const char* NightParseLayoutTable(NightRange layout, NightRange cells,
                                  uint32_t atomCount, NightLayoutBlock* out);

// The one sequence. extraProtected: a further range no write may touch (in-process: the
// descriptor buffer). extraWrite: a second write to check (in-process: the string-literal
// destination when there is one). Both {} in the snapshot flow. Pure: writes nothing but
// *out, and publishes *out (accepted) only when every check, overlap included, passed.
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
    stub counts it), then `layout-table tests: <P> passed, 8 failed` and exit 1 from the
    wrapper. If `atoms_oversized_length` is green here, the executable is not wasm32: stop.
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
   `row count out of range`. Nothing is allocated or multiplied by `rowCount` before this.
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
    bytes; `nfields = 17`; **`nfields = 0x2000_0000` followed by one word** (must be
    `row has more than 16 fields`; with checks 3b and 3c swapped the wrapped extent is 4 and
    the row is accepted); atom id `== atomCount`; `rowCount = 0x7FFF` with an 8-byte table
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
    hundred million). The count comes from a macro `NIGHT_LAYOUT_ROW_COMPARE()` that the
    header invokes in its row-order and prefix comparisons and defines as nothing unless the
    including file defined it first; only the test file defines it. No clock.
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
  revert): `nfields <= 16` to `<= 17`; checks 3b and 3c swapped; the bound comparison to
  `>=`; the pop-propagation removed; the recomputation replaced by the quadratic scan of
  `mod.rs:201-210` (the work bound must go red on the comparison count).

### Task 4: `NightAcceptLayout`, the one sequence

Production: about 36 lines. Tests: about 130 lines C++.

**Files:** `runtime/NightLayoutTable.h`, `tests/runtime/layout_table_test.cpp`.

- [ ] **4.1 Red commit.** Stub: `NightAcceptLayout` calls `NightCountAtoms` and
  `NightParseLayoutTable` and marks the block accepted (no range check, no write-range
  check, no overlap check). Tests build a `NightEnvDesc` over fully backed buffers in the
  test's own memory and pass `memBytes` explicitly. These tests check the **verdict and the
  reason**; they cannot detect a premature read of bytes that are physically there (that is
  what the order test below and Task 5.3 are for):
  - input ranges, for **both** inputs (layout, atoms): a valid table whose declared end is
    one past the injected `memBytes` is rejected with `layout input out of range` /
    `atom input out of range`; end exactly at `memBytes` accepted.
  - order: a layout input that is out of range **and** malformed (trailing bytes) reports
    `layout input out of range`; an atom input out of range with a valid layout reports the
    atom reason before any parse reason.
  - atoms: a layout row naming the atom after a `0x8000_0001`-length atom is rejected with
    `atom id out of range` (id valid by the header count, past the last atom that decodes).
  - write ranges (spec delta 13): cells ending **exactly at** `2^32` are accepted by this
    rule (`base = 0xFFFF_FFF0`, two rows); cells **crossing** it (`base = 0xFFFF_FFF8`, two
    rows) are rejected with `cells range wraps`; the same pair for `extraWrite`
    (`string-literal range wraps`). Nothing is written by the function, so these addresses
    need no backing.
  - overlap, tables valid by every other check: cells overlapping the global-binding
    payload; the layout input; each of the other three `Table` regions (atoms, fuses,
    regex); `extraProtected`. `extraWrite` overlapping the layout input's row-count word and
    `extraProtected`. A zero-length `Table` region whose pointer lies inside the cells does
    **not** reject. Cells overlapping `extraWrite` do not reject (the spec does not compare
    the two writes with each other).
  - the owned copy: its address exists only after the parse, so a descriptor cannot name
    it in advance. The test runs `NightAcceptLayout` once on a good input to learn where the
    allocator puts a block of that size, frees it, and runs again with the cells (then with
    `extraWrite`) aimed at that address; it asserts the rejection only if the second block
    landed at the same address (it checks `range()` of a third, accepted run) and otherwise
    counts as **failed**, not skipped. No injection interface is added to production code.
    The range arithmetic itself is covered by Task 1's overlap cases.
  - publication: after any rejection `out->accepted()` is false; after acceptance it is
    true.
  - Red output: `FAIL accept_<case>: expected "<reason>", got accepted` for each range,
    order, wrap and overlap case, and `FAIL accept_rejection_leaves_block_unaccepted` is
    **not** red under this stub (it rejects only via the parser); say so in the commit.
- [ ] **4.2 Green commit.** Body, in this order: `NightInputRangeOk` for
  `{layoutPtr, layoutLen}` then `{atomPtr, atomLen}`; `NightCountAtoms`;
  `NightParseLayoutTable`; each write range (`{layoutCellsPtr, layoutCellsLen}`, then
  `extraWrite`) must have `end() <= 2^32`, so that the addresses compared are the addresses
  written (install computes `layoutCellsPtr + 8 * i` in `uint32_t`, `NightRuntime.cpp:1783`,
  and the copy is a `memcpy` to a 32-bit address); then for each write `NightRangesOverlap`
  against the five `Table` regions (atoms, gbind, layout, fuse, regex, `NightEnv.h:34-43`),
  `extraProtected`, and `out->range()`. On any failure the block is released and the reason
  returned; `accepted` is set as the last statement.
  - Green: `layout-table tests: <N> passed, 0 failed`; update `EXPECTED`.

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
  - string-literal destination overlapping (a) the table's row-count word, (b) the
    descriptor's `layoutCellsPtr` word, each with a **valid** table -> rejected, the whole
    descriptor buffer unchanged (`memcmp` against a copy taken before the call);
  - cells overlapping the descriptor's global-binding payload -> rejected;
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
    the cells overlap and the four raw-offset cases (`expected rejection, got accepted`, or
    `descriptor bytes changed`), and `FAIL inproc_good_block_accepted`.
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
    third parameter `NightLayoutBlock&&`; first statement
    `MOZ_RELEASE_ASSERT(table.accepted(), "layout table not accepted")`. The layout loop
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
  the applied diffs, commands and outputs).** The unit tests show the two functions reject;
  these runs show that the two real callers hand them the real inputs, in the right place.
  Malformed inputs are made by a **temporary change to the producer**, and the mount and
  install are observed by **temporary `fprintf` lines**; `git status` must be clean and the
  build redone from the committed tree afterwards (`git diff --exit-code`, then
  `cmake --build "$B" -j4`, then the unit-test command and one strict night-test run).
  Use a second build directory (`$B-mut`) so the verified build is never one that held a
  mutation.

  Instrumentation, in every run of this step (`runtime/NightInproc.cpp`,
  `runtime/NightRuntime.cpp`): `fputs("MUT mount\n", stderr)` immediately before
  `InprocHostInstall` (`:353`); `fputs("MUT cleanup\n", stderr)` as the first line of
  `failBeforeInstall` (`:306`, whose three operations are the local cleanup:
  `InprocHostRelease`, the walk, the build output); `fputs("MUT install\n", stderr)` as the
  first line of `night_runtime_install_env`; and in `BuildBatchImpl`, a copy of the
  descriptor bytes and of the `strlitLen` bytes at `strlitAddr` taken before
  `NightInprocPrepare`, compared in `failBeforeInstall`, printing `MUT unchanged` or
  `MUT CHANGED`.

  Fixture `F.js`: a class with a two-store constructor, constructed once, one string
  literal longer than the inline form, a global `let`, and a line
  `print(new C(1).a + ":" + nightTierEnabled())`. Run directly, not through the suite
  runner (which takes no file and hides stdout): `NIGHT_INPROC_STRICT=1
  "$B-mut/bin/inproc-shell.sh" F.js; echo "exit $?"`.

  | Run | Temporary producer change | Must be observed |
  |---|---|---|
  | I0 control | none | exit 0; stderr has `MUT mount` then `MUT install`, no `MUT cleanup`; stdout `1:true`. Also read off this run that `strlitLen`, the layout row count and `gbindLen` are nonzero (print them once): otherwise I3/I4 prove nothing and the fixture is changed. |
  | I1 malformed table | `inprocess.rs`: `layoutLen: layout_len - 4` | strict: non-zero exit, stderr names `partial row`, `MUT cleanup`, `MUT unchanged`; **no** `MUT mount`, **no** `MUT install`. Not strict (same build, `NIGHT_INPROC_STRICT` unset): exit 0, stdout `1:false`, same `MUT` lines. |
  | I2 atom input outside the descriptor | `atomPtr: u32::try_from(ENV_DESC_WORDS * 4 + body.len()).unwrap() + 4` | `atom table outside the descriptor`; `MUT cleanup`, `MUT unchanged`; no `MUT mount` |
  | I3 string-literal destination on the descriptor | after `env_desc` is filled, overwrite header word 4 with the address of the descriptor's `layoutCellsPtr` word (`env_desc.as_ptr() as u32 + 4 * (ENV_DESC_HEADER_WORDS + index)`; the guest compiler runs in the same linear memory) | the overlap reason; `MUT cleanup`, `MUT unchanged` (the descriptor copy compares equal); no `MUT mount` |
  | I4 cells on the global-binding payload | `layoutCellsPtr` := address of the gbind table inside `env_desc`, patched the same way | the overlap reason; `MUT cleanup`, `MUT unchanged`; no `MUT mount` |
  | I5 ordering mutant | producer as I1, and `NightInprocPrepare` moved after `InprocHostInstall` | `MUT mount` **is** printed: shows the observation can fail |

  Snapshot flow, on the round-trip fixture of Task 6 (so it needs Task 6's fixture; run this
  part after Task 6): `"$B-mut/bin/nightmonkey" --shell "$B-mut/bin/js" "$PWD/tests/fixtures/snapshot-roundtrip/main.js" -o "$B-mut/m.wasm" && "$W" run "$B-mut/m.wasm"; echo "exit $?"`.

  | Run | Temporary producer change (`nightmonkey/src/main.rs:736-766`) | Must be observed |
  |---|---|---|
  | S0 control | none | exit 0, stderr has `MUT install`, stdout is the expected output with `night-tier: true` |
  | S1 layout input past memory | `layoutLen: 0x7FFF_FFFF` | non-zero exit; stderr `night: layout table rejected: layout input out of range` (the range reason, although the table is now also malformed: the range check ran first); **no** `MUT install`; stdout empty |
  | S2 atom input past memory | `atomLen: 0x7FFF_FFFF` | `... rejected: atom input out of range`; no `MUT install` |
  | S3 cells length | `layoutCellsLen: 0` | `... rejected: cells length does not match the row count`; no `MUT install`. This is also the check that the fixture's table **has rows** and that the snapshot producer's value matters: if S3 is accepted, the table is empty and the fixture is not evidence. |
  | S4 malformed table | `layoutLen: len - 4` | `... rejected: partial row`; no `MUT install` |
  | S5 wrong memory size mutant | producer as S1, and `NightActivate` passing `UINT64_MAX` for `memBytes` | the reason is **not** the range reason (it becomes a parse reason): shows S1 depends on the real memory size |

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
  (`SNAPSHOT_OUTPUT`, `AOT_OUTPUT` in `setUp`, `:111-112`), and three tests are added:
  wrong value on the AOT restore (`expected night-tier: true`), wrong value on the snapshot
  restore, two tier lines. For each of the three, show once that it goes red when its one
  check is removed from the script (the value comparison; the count), and record it.
  `test_restored_snapshot_output_differs` / `..._aot_output_differs` keep passing: the
  output comparison is separate from the tier check.
  Fixture: a class with private fields (`class Box { #v = 1; #w = 2; constructor(k) {
  this.k = k; } sum() { return this.#v + this.#w + this.k; } }`), one instance created at
  the top level (in the snapshot) and one in `main()`, both printed; `main()` prints
  `"night-tier: " + nightTierEnabled()` (`shell/nightshell.cpp:109-118`, present in every
  shell). `Counter` and `Box` each have a constructor store, so the AOT table has rows
  (confirmed by run S3 of Task 5.3, not assumed). `expected.txt` gains the two `box` lines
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

A build of the unmodified base (`330ea26`) is the reference for every "same count as the
base" below. One was started into `/home/user/nm-engine/build-prh`; before the first task,
move or rebuild it as `/home/user/nm-engine/build-prh-base` (configured from a checkout of
`330ea26`, never from this worktree after Task 1) and record its night-test and jit-test
totals in both lanes.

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
require the base build's pass count):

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
night/jit runs fail with `layout table rejected` in stderr, and the round trip aborts at the
AOT restore; a wrongly accepted table: the named unit case fails; an entry path that does
not delegate, or delegates after the mount or with the wrong inputs: the named run of
Task 5.3 shows `MUT mount`/`MUT install` or the wrong reason.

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
| 4 `NightAcceptLayout` | 36 | 130 C++ |
| 5 Entry paths, install | 46 (+35 moved) | 110 C++ |
| 6 Round-trip case | 0 | 24 bash, 12 JS, 70 Python |
| **Total** | **about 210** (range 180-235), plus about 60 moved | about 780 |

Against the spec's **135-185**: about 1.3x the spec's midpoint, the top of the range 1.27x
the spec's top; inside the 2x signal. Revision 1 estimated about 190; review round 1 added
about 20 lines (the write-range wrap rule, the accepted bit and its assertion, raw-offset
checks for both inputs, the explicit check order, the page conversion, the comparison-count
macro). The remaining excess over the spec is the `NightLayoutBlock` class and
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
12. **Size.** About 210 production lines estimated against 135-185, and 6 tasks against 5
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
    section that says none is to be added. For the user to confirm.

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
