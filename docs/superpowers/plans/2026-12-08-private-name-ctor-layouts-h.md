# PR H: check the layout table once, before any write — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-h` (branch `pr-h`).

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
- No fault-injection hook, environment variable or test-only code path in production sources.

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
| "The layout table is valid, and the writes H controls do not land on what install reads": the ordered sequence input ranges -> atom count -> parse -> overlap | `NightAcceptLayout` in `runtime/NightLayoutTable.h` | in-process: `CompileInProcess` (`runtime/NightInproc.cpp`) through `NightInprocPrepare`; snapshot: `JS::NightActivate` (`runtime/NightRegistration.cpp`) |
| Table validity (internal consistency) | `NightParseLayoutTable`, called only by `NightAcceptLayout` (and unit tests) | as above |
| "An atom decodes completely" | `NightWalkAtoms` (`NightCountAtoms` is the walk with no visitor) | `NightAcceptLayout` (count), `BuildAtoms` (`NightRuntime.cpp:1578`) |
| A readable, representable input range | `NightInputRangeOk` | `NightAcceptLayout`, for the layout and atom inputs |
| Range overlap, 64-bit | `NightRangesOverlap` | `NightAcceptLayout` |
| Prefix relation over wire values | `LayoutRowIsPrefix` | the bound recomputation; the add hook (`NightRuntime.cpp:7820-7824`); the slot-table builder (`:7623-7627`) |
| The in-process pre-mount order (header, region words, accept, string-literal check, copy) | `NightInprocPrepare` in `runtime/NightLayoutTable.h` | `CompileInProcess` |
| ABI version | `NightAotAbiVersion` (`runtime/NightRegistration.h:33`), existing | scraped by `compiler/build.rs:50,88` and `snapshot/build.rs:35-49` |
| `layoutCellsLen` value | `EnvLayout::layout_cells_len()` (`compiler/src/wasm/mod.rs`, next to `layout_ctors` at `:975`) | `compiler/src/wasm/inprocess.rs:535`, `nightmonkey/src/main.rs:751` |

Install (`night_runtime_install_env`) is not an entry path of the check: it receives the
accepted block by value and cannot be called without one (the signature enforces it).

## Producers and consumers of the changed wire (grep'd at `330ea26`)

Command used: `grep -rn 'NightAotAbiVersion\|ABI_VERSION\|REGION_COUNT\|RegionWords\|regionTable\|REGION_TABLE_WORDS\|layoutCellsPtr\|night_runtime_install_env' runtime shell snapshot nightmonkey compiler guest wasm-jit-runner scripts tests tools docs/*.md README.md .github CMakeLists.txt`.
Re-run it before Task 2 and before the PR is opened; a hit not in this table is a missed site.

| Site | Role | Change in H |
|---|---|---|
| `runtime/NightEnv.h:33-62` `NIGHT_ENV_REGIONS` | source of truth of the region wire; generates `NightEnvDesc`, `NightEnvRegion`, and (through `compiler/build.rs`) `RegionWords`, `REGION_COUNT`, `REGION_NAMES`, `REGION_KINDS` | append `_(layoutCellsLen, Len)` after `methodCellsLen` (`:62`; entries may only be appended, `:22-23`) |
| `runtime/NightRegistration.h:33` | ABI version owner | 12 -> 13 |
| `runtime/NightRegistration.h:195` `regionTable[NightEnvRegionCount]` | snapshot-flow wire, sized from the macro | none (grows by one word; the fields after it shift) |
| `runtime/NightRegistration.cpp:51`, `:313` | write `abiVersion` | none (use the constant) |
| `runtime/NightRegistration.cpp:419-425` `JS::NightActivate` | consumer: copies `regionTable` into `NightEnvDesc`, calls install | Task 5 |
| `runtime/NightInproc.cpp:311-351` | consumer: header check (version, region count), region words | Task 5 |
| `runtime/NightRuntime.cpp:1666` `night_runtime_install_env`, declared `runtime/NightEnv.h:119-120` | consumer of `NightEnvDesc`; layout loop `:1762-1799` | Task 5 |
| `compiler/build.rs:50,88,94-128` | scrapes version and macro, generates `env_regions` | none (generated) |
| `compiler/src/wasm/inprocess.rs:520-550` | **producer** (in-process `env_desc`) | Task 2 |
| `compiler/src/wasm/inprocess.rs:830-831` | test asserting `word(0) == ABI_VERSION`, `word(1) == REGION_COUNT` | Task 2 adds the `layoutCellsLen` assertion beside it |
| `nightmonkey/src/main.rs:736-766` | **producer** (snapshot `regionTable`) | Task 2 |
| `snapshot/build.rs:35-49` | scrapes the version into `layout::ABI_VERSION` | none (generated) |
| `snapshot/src/layout.rs:17-18,52` | reader check of the layout descriptor's version | none |
| `snapshot/src/registration.rs:73-79,84` | `REGION_TABLE_WORDS`, `OFF_HEAP_OBJECTS = OFF_REGION_TABLE + 4 * REGION_TABLE_WORDS`, version check | none (derived; Task 2 verifies the shifted offsets by running the snapshot flow) |
| `guest/src/lib.rs`, `wasm-jit-runner/`, `shell/`, `tests/inproc-host/yurt.cpp`, `runtime/NightInprocHost*.cpp` | no reference to the region wire or the version (grep: none) | none |
| `compiler/src/wasm/mir/lower/props.rs:597-604` | compiled code reads cells by baked layout id from `this_cells_base` | none (the reason for the `8 * rowCount == layoutCellsLen` rule) |
| `compiler/src/wasm/mod.rs:188-226` `serialize_layout_table` | producer of the table bytes | none (H changes no table byte) |
| `docs/DESIGN.md:23,48` | prose on install/activate | Task 5: one sentence on the pre-install check and the fatal rejection |

## File structure

- Create `runtime/NightLayoutTable.h`: header-only, no engine symbol needed at link time
  (includes `runtime/NightEnv.h` and `runtime/NightRegistration.h` for `NightEnvDesc`,
  `NightEnvDescHeaderWords`, `NightAotAbiVersion`). Holds every owner in the table above
  except `EnvLayout::layout_cells_len`. `ByteReader` (`NightRuntime.cpp:153-165`) and `LinMem`
  (`:126-129`) move here unchanged (mechanical move; `NightRuntime.cpp` includes the header).
- Create `tests/runtime/layout_table_test.cpp`: the hand-built-table unit tests. One
  executable, built by the engine release's clang for **wasm32-wasi** (the same flags as the
  runtime: `night_engine_target`), linked without the engine, run under
  `build/bin/wasm-jit-runner` (a WASI preview1 runner with a `_start` entry,
  `wasm-jit-runner/src/main.rs:147-183`). It runs as wasm32 because the spec requires it: the
  "multiply instead of divide" mutant of the atom rule is invisible where `size_t` is 64 bits.
- Create `scripts/test-layout-table.py`: `python3 scripts/test-layout-table.py <build>`, in
  the style of `scripts/test-inproc-warmup.py`. Runs the executable, requires exit 0, the
  line `layout-table tests: <N> passed, 0 failed`, and `N` equal to the `EXPECTED` count kept
  in the script (so a build that silently drops cases fails).
- Modify `CMakeLists.txt` (after `night_shell(js-inproc ...)`, `:364-378`): target
  `night-layout-test`, only `if(NIGHT_INPROCESS AND NIGHT_INPROC_HOST STREQUAL "runner")`.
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
namespace js::night {
struct NightRange { uint64_t base = 0; uint64_t len = 0; };

// len <= PTRDIFF_MAX (0x7FFF'FFFF), base + len <= memBytes, base + len < 2^32. 64-bit.
bool NightInputRangeOk(uint64_t base, uint64_t len, uint64_t memBytes);
// Half-open ranges; an empty range overlaps nothing; no wrap (64-bit sums of 32-bit inputs).
bool NightRangesOverlap(NightRange a, NightRange b);
// Non-strict: an <= bn and b[0..an) == a. A row is its own prefix; the empty row is a
// prefix of every row.
bool LayoutRowIsPrefix(const uint32_t* a, size_t an, const uint32_t* b, size_t bn);

// Visits each atom that decodes completely (clen <= remaining / 2), in order; returns how
// many. Precondition: NightInputRangeOk(base, len, memory size).
template <typename F> uint32_t NightWalkAtoms(uint32_t base, uint32_t len, F&& each);
inline uint32_t NightCountAtoms(uint32_t base, uint32_t len);

// The accepted words, one malloc'd contiguous block; move-only. Row accessors are
// sequential (install's loop) and by index (the parser's sort).
class NightLayoutBlock;   // flags(), rowCount(), row(i) -> {nfields, fields, bound, claims},
                          // range() -> NightRange of the block itself

// Pure. nullptr = accepted (and *out filled); otherwise the reason, a static string.
const char* NightParseLayoutTable(uint32_t layoutBase, uint32_t layoutLen,
                                  uint32_t cellsPtr, uint32_t cellsLen,
                                  uint32_t atomCount, NightLayoutBlock* out);

// The one sequence. extraProtected: a further range no write may touch (in-process: the
// descriptor buffer). extraWrite: a second write to check (in-process: the string-literal
// destination). Both {0,0} in the snapshot flow. Pure: writes nothing but *out.
const char* NightAcceptLayout(const NightEnvDesc& env, uint64_t memBytes,
                              NightRange extraProtected, NightRange extraWrite,
                              NightLayoutBlock* out);

// In-process pre-mount work, in the spec's order; performs the string-literal copy as its
// last step, after every check. nullptr = ok.
const char* NightInprocPrepare(const uint8_t* desc, uint32_t descLen, uint64_t memBytes,
                               NightEnvDesc* env, NightLayoutBlock* table);

uint64_t NightLinearMemoryBytes();   // __builtin_wasm_memory_size(0) * 65536
}
extern "C" bool night_runtime_install_env(JSContext*, const js::night::NightEnvDesc&,
                                          js::night::NightLayoutBlock&&);
```

Red-first technique for new functions: the red commit adds the declaration with a stub that
has **today's behaviour** (today nothing is checked, so the stub accepts; for the atom rule it
is today's multiply test moved verbatim), plus the tests. The tests then fail on assertions,
for the reason the fix addresses, not on a missing symbol.

---

### Task 1: Test harness and the four primitives

Production: about 35 new lines (+ about 25 moved). Tests: about 130 lines C++, 35 Python,
14 CMake, 4 workflow.

**Files:** create `runtime/NightLayoutTable.h`, `tests/runtime/layout_table_test.cpp`,
`scripts/test-layout-table.py`; modify `CMakeLists.txt`, `.github/workflows/engine-release.yml`,
`runtime/NightRuntime.cpp`.

- [ ] **1.1 Red commit: harness + failing tests.** Header with `ByteReader`/`LinMem` (moved),
  `NightRange`, and stubs: `NightInputRangeOk` returns true; `NightRangesOverlap` returns
  false; `LayoutRowIsPrefix` implemented (it is a 3-line definition; its tests are green from
  the start and are regression cover for the two call sites); `NightWalkAtoms` with today's
  test `remaining() < size_t(clen) * 2` (`NightRuntime.cpp:1594`) moved in. `BuildAtoms`
  (`:1578-1619`) is rewritten in the same commit to call `NightWalkAtoms` with its loop body
  as the visitor (behaviour-identical; this is the move, not the fix). Test cases
  (each a named function, counted by the runner):
  - range: `(0xFFFF_FFFC, 4, 2^32)` rejected; `(0xFFFF_FFF8, 4, 2^32)` accepted;
    `(0x10000, 0x8000_0000, 2^32)` rejected; `(0x10000, 0x7FFF_FFFF, 2^32)` accepted; end
    exactly at `memBytes` accepted; end one past `memBytes` rejected; `len = 0` accepted.
  - overlap: adjacent ranges do not overlap; one byte shared does; an empty range inside
    another does not; a range ending at `2^32` against one starting at 0 does not (no wrap).
  - prefix: equal rows; empty row; strictly shorter prefix; same length differing in the
    last entry; longer `a` than `b`.
  - atoms: three good atoms -> 3 and the visitor sees each; a table whose header count is 3
    but whose third atom is cut -> 2; **an atom whose length word is `0x8000_0001`** with 8
    bytes after it -> not counted (count stops before it).
  - Command: `cmake --build "$B" --target night-layout-test wasm_jit_runner && python3 scripts/test-layout-table.py "$B"`
  - Red output: `FAIL range_end_at_4GiB_rejected`, `FAIL range_len_over_ptrdiff_rejected`,
    `FAIL range_past_memory_rejected`, `FAIL overlap_one_byte`, `FAIL atoms_oversized_length`
    (on wasm32 `size_t(0x8000_0001) * 2` wraps to 2, so the stub counts it), then
    `layout-table tests: <P> passed, 5 failed` and exit 1 from the wrapper. If
    `atoms_oversized_length` is green here, the executable is not wasm32: stop.
  - If `wasm-jit-runner` refuses a plain WASI command module, give the target the shell's
    link options (`CMakeLists.txt:355-358`: `--export-memory --export-table
    --growable-table`). Do not switch the gate to host-native: the atom case needs wasm32.
- [ ] **1.2 Green commit.** `NightInputRangeOk`: the three comparisons, in 64 bits.
  `NightRangesOverlap`: `a.len && b.len && a.base < b.base + b.len && b.base < a.base + a.len`.
  `NightWalkAtoms`: `clen <= br.remaining() / 2`. Replace the two `std::equal` uses
  (`NightRuntime.cpp:7625`, `:7822`) with `LayoutRowIsPrefix(atoms.data(), atoms.size(),
  cand.data(), cand.size())`; both sites keep their own `cand.size() <= atoms.size()` test
  (they want a strictly longer row; the relation is non-strict).
  - Green: same command, `layout-table tests: <N> passed, 0 failed`; set `EXPECTED = N`.
- [ ] **1.3** Add the workflow step; `scripts/check-engine-release.sh`; `actionlint`; `python3 -m unittest discover -s scripts/tests -v` (the suite CI runs).
- [ ] **1.4** Show the wrapper can fail: run it against a build dir without the executable
  (must exit non-zero with a "missing" message, not pass), and with `EXPECTED` off by one.

### Task 2: `layoutCellsLen` in both producers, ABI 13

Production: about 12 lines. Tests: about 8 lines Rust.

**Files:** `runtime/NightEnv.h`, `runtime/NightRegistration.h`, `compiler/src/wasm/mod.rs`,
`compiler/src/wasm/inprocess.rs`, `nightmonkey/src/main.rs`.

- [ ] **2.1 Red commit.** In the existing test at `compiler/src/wasm/inprocess.rs:815-845`
  (it already decodes region words by name, `:832-838`), add:
  `assert_eq!(region("layoutCellsLen"), 8 * <the test module's layout row count>)` and
  `assert_eq!(region("layoutCellsLen") % 8, 0)`. If that test's module has no layout row,
  add a second assertion on a module that has one (a constructor with two `this` stores),
  so the value asserted is nonzero.
  - Command: `cargo test -p night-compiler --locked inprocess`
  - Red output: a panic `called Option::unwrap() on a None value` at the `region` closure
    (`REGION_NAMES` has no `layoutCellsLen`), test result `FAILED`, non-zero exit.
- [ ] **2.2 Green commit.** Append `_(layoutCellsLen, Len)` to `NIGHT_ENV_REGIONS` after
  `methodCellsLen` (`NightEnv.h:62`). `NightAotAbiVersion = 13` (`NightRegistration.h:33`).
  Add `pub fn layout_cells_len(&self) -> u32 { 8 * u32::try_from(self.layout_ctors.len()).unwrap() }`
  on `EnvLayout` (fields at `mod.rs:975,995`; the same quantity as `mod.rs:1223`, which now
  calls it). Set `layoutCellsLen: env.layout_cells_len()` in both `RegionWords` literals
  (`inprocess.rs:520-550`, `main.rs:736-766`): the struct literal is exhaustive, so a
  producer that is not updated does not compile.
  - Green: `cargo test -p night-compiler --locked inprocess` passes;
    `cargo check --workspace --locked` passes (this is what proves the second producer,
    `nightmonkey`, was updated: before the edit it fails with
    `missing field layoutCellsLen in initializer of RegionWords`. Observe that error once,
    with only one producer edited, and record it in the PR).
- [ ] **2.3** Both installs accept ABI 13 with the shifted registration offsets
  (`snapshot/src/registration.rs:77-79`): rebuild (`cmake --build "$B"`), then
  `scripts/run-night-tests.sh "$B"` (in-process install; read `night tests: <n> passed, 0
  failed`, `n` equal to the base run's count) and `scripts/snapshot-roundtrip.sh "$B"`
  (snapshot install; `snapshot round-trip passed`). A stale `js` against a new tool must
  fail: confirm with the old `build/bin/js` that the tool reports
  `registration ABI version 12` (`registration.rs:84-86`).

### Task 3: `NightLayoutBlock` and `NightParseLayoutTable`

Production: about 75 lines. Tests: about 220 lines C++.

**Files:** `runtime/NightLayoutTable.h`, `tests/runtime/layout_table_test.cpp`,
`scripts/test-layout-table.py` (`EXPECTED`).

Wire (unchanged; `compiler/src/wasm/mod.rs:188-226`): `u32 flags, u32 rowCount`, then per row
`u32 nfields`, `nfields x u32 atomId`, `u32 bound`, `nfields x u32 claim`.

- [ ] **3.1 Red commit.** `NightLayoutBlock` (one `malloc`, move-only, accessors) and a stub
  `NightParseLayoutTable` that copies `layoutLen` bytes and accepts (today's install accepts
  every table, `NightRuntime.cpp:1762-1799`). Tests use a small builder in the test file that
  serializes rows exactly as `serialize_layout_table` does and computes correct bounds, so
  each rejection case is "a good table with one defect":
  - accepted: empty table (`rowCount = 0`, `cellsLen = 0`); a clump `[a]`, `[a,b]`,
    `[a,b,c]`, `[a,x]`, `[d]` with bounds 40, 40, 40, 32, 24; two identical rows; a row of 16
    fields; **more rows than the early-key ceiling** (`EARLY_KEY_MAX`,
    `compiler/src/wasm/mod.rs:1269`; take the value from the Rust constant and state it in a
    comment); block contents equal the input words and `range()` covers exactly them.
  - rejected, each with its reason string asserted: `layoutLen < 8`; partial row (cut inside
    the fields, inside the claims, before the bound); trailing bytes; `nfields = 17`;
    atom id `== atomCount`; `rowCount = LayoutKey::LIMIT` (`0x7FFF`, `compiler/src/ids.rs:132`);
    valid but short (`8 * rowCount != cellsLen`, both directions); `cellsPtr` not 8-aligned;
    wrong bound (too small, too large, and a row whose bound ignores a longer extension that
    sorts far from it in table order).
  - work bound: `LIMIT - 1` rows of mixed lengths including 1,000 identical rows; accepted,
    and the test fails if the parse takes more than 2 s of `clock()` (the expected cost is
    milliseconds). When making 3.2 green, also run it once with a quadratic recomputation
    and record its time; if the quadratic form passes the 2 s limit, lower the limit to a
    tenth of the quadratic time and say so in the PR (a check that cannot fail is not
    evidence).
  - Command: `cmake --build "$B" --target night-layout-test && python3 scripts/test-layout-table.py "$B"`
  - Red output: one `FAIL parse_rejects_<case>: expected "<reason>", got accepted` per
    rejection case; the acceptance cases pass; `... passed, <k> failed`, exit 1.
- [ ] **3.2 Green commit.** One forward pass with a remaining-byte count checks extent,
  `rowCount < 0x7FFF`, `nfields <= 16`, `atomId < atomCount`, exact length, and records each
  row's word offset in a temporary index (freed before return; not part of the block). Then
  `8 * rowCount == cellsLen` (64-bit) and `cellsPtr % 8 == 0`. Bound recomputation: sort the
  row indices lexicographically by fields (a prefix sorts before its extensions); one pass
  with a stack of open prefixes: pop while the top is not `LayoutRowIsPrefix` of the current
  row, **propagating the popped row's maximum into the new top on each pop**, then push the
  current row with maximum = its own length; drain the stack the same way. (Propagating on
  pop, not on push, keeps the pass linear when many rows are identical.) Each row's bound
  must equal `16 + 8 * max`. Order of reasons is fixed and tested: extent before content.
  - Green: `layout-table tests: <N> passed, 0 failed`; update `EXPECTED`.
- [ ] **3.3** Mutation check, recorded in the PR: change `nfields <= 16` to `<= 17`, the
  bound comparison to `>=`, and the pop-propagation to none; each must turn a named test red.

### Task 4: `NightAcceptLayout`, the one sequence

Production: about 30 lines. Tests: about 110 lines C++.

**Files:** `runtime/NightLayoutTable.h`, `tests/runtime/layout_table_test.cpp`.

- [ ] **4.1 Red commit.** Stub: `NightAcceptLayout` calls `NightCountAtoms` and
  `NightParseLayoutTable` only (no range check, no overlap check). Tests build a
  `NightEnvDesc` over buffers in the test's own memory and pass `memBytes` explicitly:
  - input ranges, for **both** inputs (layout, atoms): declared end one past `memBytes`
    rejected with `layout input out of range` / `atom input out of range`, and **no byte of
    the input is read** (the header sits in memory, the declared end does not: the test
    places the input at the end of a buffer and sets `memBytes` to the buffer's end, so a
    read past it is detectable under the stub only by the wrong verdict; assert the verdict
    and the reason); end exactly at `memBytes` accepted.
  - atoms: a layout row naming the atom after a `0x8000_0001`-length atom is rejected with
    the atom-id reason (id valid by the header count, past the last atom that decodes).
  - overlap, tables valid by every other check: cells overlapping the global-binding
    payload; cells overlapping the layout input; cells overlapping each of the other three
    `Table` regions (atoms, fuses, regex); cells overlapping `extraProtected`; `extraWrite`
    overlapping the layout input, `extraProtected`, and the cells' own descriptor word. A
    zero-length `Table` region whose pointer lies inside the cells does **not** reject.
  - the owned copy: `NightAcceptLayout` cannot be handed a block address in advance, so (as
    the spec says) "overlaps the owned copy" is covered at the predicate, in Task 1's overlap
    cases, plus one test here that calls the internal check with an injected block range for
    the cells and for `extraWrite`.
  - Red output: `FAIL accept_<case>: expected "<reason>", got accepted` for each range and
    overlap case.
- [ ] **4.2 Green commit.** Body, in this order: `NightInputRangeOk` for
  `(layoutPtr, layoutLen)` and `(atomPtr, atomLen)`; `NightCountAtoms`;
  `NightParseLayoutTable`; then for each write (`{layoutCellsPtr, layoutCellsLen}` and
  `extraWrite`) `NightRangesOverlap` against the five `Table` regions (atoms, gbind, layout,
  fuse, regex, `NightEnv.h:34-43`), `extraProtected`, and `out->range()`. On any failure the
  block is released and the reason returned.
  - Green: `layout-table tests: <N> passed, 0 failed`; update `EXPECTED`.

### Task 5: Both entry paths delegate; install reads the block

Production: about 40 new or changed lines (+ about 35 moved from `CompileInProcess`).
Tests: about 90 lines C++.

**Files:** `runtime/NightLayoutTable.h`, `runtime/NightInproc.cpp`,
`runtime/NightRegistration.cpp`, `runtime/NightRuntime.cpp`, `runtime/NightEnv.h`,
`docs/DESIGN.md`, `tests/runtime/layout_table_test.cpp`.

- [ ] **5.1 Red commit.** `NightInprocPrepare` as a move of today's code
  (`NightInproc.cpp:311-351`) in **today's order**: header checks, string-literal extent
  check and `memcpy` (`:331-341`), region words (`:343-351`); no accept call.
  `CompileInProcess` calls it (behaviour-identical). Tests hand-build descriptors
  (5 header words, region words, tables) in the test's memory:
  - a good descriptor: accepted, `env` words rebased as `NightEnvRegionValue` does, the
    string-literal bytes copied to the destination;
  - a malformed table (partial row) -> rejected, and the string-literal destination is
    byte-for-byte unchanged (today the copy happens first: red);
  - string-literal destination overlapping (a) the table's row-count word, (b) the
    descriptor's `layoutCellsPtr` word, each with a **valid** table -> rejected, the whole
    descriptor buffer unchanged (`memcmp` against a copy taken before the call);
  - layout offset or length past `descLen` -> rejected before any reader is built;
  - too short, wrong version, wrong region count, truncated region words: still rejected
    with today's messages (regression cover for the move).
  - Red output: `FAIL inproc_<case>` for the malformed-table and both overlap cases
    (`descriptor bytes changed` or `expected rejection, got accepted`).
- [ ] **5.2 Green commit.**
  - `NightInprocPrepare` in the spec's order: complete header check; region words into
    `*env`; descriptor-extent checks for the layout and atom inputs
    (`off <= descLen && len <= descLen - off`, the form at `NightInproc.cpp:334`);
    `NightAcceptLayout(env, memBytes, {descBase, descLen}, {strlitAddr, strlitLen}, table)`;
    the string-literal extent check; the copy, last.
  - `CompileInProcess`: `NightLayoutBlock table; if (const char* why =
    NightInprocPrepare(desc, descLen, NightLinearMemoryBytes(), &env, &table)) return
    failBeforeInstall(why);` then `InprocHostInstall` (`:353`), then
    `night_runtime_install_env(cx, env, std::move(table))` (`:365`). Nothing else in the
    function moves.
  - `JS::NightActivate` (`NightRegistration.cpp:419-425`): after the `memcpy` into `env`,
    `NightAcceptLayout(env, NightLinearMemoryBytes(), {}, {}, &table)`; on a reason,
    `fprintf(stderr, "night: layout table rejected: %s\n", why); abort();` before install is
    entered; otherwise `night_runtime_install_env(cx, env, std::move(table))`.
  - `night_runtime_install_env` (`NightRuntime.cpp:1666`, declaration `NightEnv.h:119-120`):
    third parameter `NightLayoutBlock&&`. The layout loop (`:1762-1799`) keeps its shape and
    reads `flags`, `rowCount` and each row from the block; the `br.p + 4 <= br.end` guards
    and the `bound >= 16 ? ... : fields.size()` fallback (`:1789-1790`) go, since a parsed
    table has neither case. It keeps the `if (RtEnv(cx).layoutCellsPtr)` guard (`:1782`): H
    does not claim the destination is non-null. `BuildAtoms(env.atomPtr, env.atomLen)`
    (`:1694`) is unchanged.
  - `docs/DESIGN.md` (`:23`, `:48`): one sentence each: the layout table is checked before
    install by `NightAcceptLayout`; a rejected table is a clean in-process failure before
    the mount, and fatal at snapshot activation.
  - Green: `layout-table tests: <N> passed, 0 failed`; full `cmake --build "$B"`;
    `scripts/run-night-tests.sh "$B"` and `NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B"`
    with the base counts.
- [ ] **5.3 Each entry path really delegates (mutation runs, recorded in the PR; revert
  after each).** With `NightParseLayoutTable` temporarily returning `"forced"`:
  - in-process, strict: `NIGHT_INPROC_STRICT=1 scripts/run-night-tests.sh "$B"` fails, and
    one test's stderr shows `forced` through `InprocFail`;
  - in-process, not strict: `scripts/run-night-tests.sh "$B"` on a file that prints
    `nightTierEnabled()` shows `false` and the test passes: nothing was mounted, the run
    stayed interpreted (this is the spec's "fails with nothing mounted" on the real path);
  - snapshot: `scripts/snapshot-roundtrip.sh "$B"` fails at the AOT restore with
    `night: layout table rejected: forced` on stderr and a non-zero status, while the raw
    snapshot restore still passes.

### Task 6: Snapshot round-trip case

Production: 0 lines of runtime or compiler code. Tooling and fixture: about 20 lines bash,
12 lines JavaScript; tests: about 60 lines Python.

**Files:** `scripts/snapshot-roundtrip.sh`, `scripts/tests/test_snapshot_roundtrip.py`,
`tests/fixtures/snapshot-roundtrip/main.js`, `tests/fixtures/snapshot-roundtrip/expected.txt`.

Today the script compares only stdout and the exit status (`snapshot-roundtrip.sh:79-90`),
which an inactive tier also satisfies.

- [ ] **6.1 Red commit (Python, fake binaries as today).** New tests in
  `test_snapshot_roundtrip.py`: the AOT restore printing `night-tier: false` fails with
  `AOT module: expected night-tier: true`; the snapshot restore printing `night-tier: true`
  fails; a restore with no tier line, or two, fails; with the right tier lines the rest of
  the output is still compared with the expected file and a difference still fails. Update
  the existing passing-case fakes to print the tier line.
  - Command: `python3 -m unittest discover -s scripts/tests -p test_snapshot_roundtrip.py -v`
  - Red output: the new tests `FAIL` (`AssertionError: 0 != 1`, the script exits 0 where 1
    is expected); the existing tests still pass.
- [ ] **6.2 Green commit.** `restore <label> <module> <expected-tier>`: split the output
  into lines matching `^night-tier: ` and the rest; require exactly one tier line equal to
  `night-tier: <expected-tier>`; `cmp` the rest with the expected file. Calls:
  `restore snapshot "$snapshot" false`, `restore "AOT module" "$module" true`. Fixture: a
  class with private fields (`class Box { #v = 1; #w = 2; constructor(k) { this.k = k; }
  sum() { return this.#v + this.#w + this.k; } }`), one instance created at the top level
  (in the snapshot) and one in `main()`, both printed; `main()` prints
  `"night-tier: " + nightTierEnabled()` (`shell/nightshell.cpp:109-118`, present in every
  shell). `expected.txt` gains the two `box` lines and no tier line. Expected values come
  from the interpreter: run the fixture with `NIGHT_INPROCESS_OFF=1 "$B/bin/inproc-shell.sh"`
  plus a trailing `main()` call and compare.
  - Green: the unittest command passes with every test counted; `scripts/snapshot-roundtrip.sh "$B"`
    prints `snapshot round-trip passed`; `bash -n scripts/snapshot-roundtrip.sh`.
- [ ] **6.3** What this lane covers, stated in the PR: H and pref-off behaviour only (the
  snapshot flow cannot set the pref; spec section 8, "Snapshot lane, end to end").

---

## Verification (maps to AGENTS.md "Verification")

Machine: 4 cores, 15 GB RAM, about 24 GB free on `/home/user`. Run one heavy job at a time
(a cargo build and a CMake build in parallel exhaust the memory); `-j4`.

**Engine release.** `engine/ENGINE_RELEASE` pins `tag=engine-v161.0-5` (JSOP semantics 3,
`compiler/src/opcodes/ff161.rs:12`). **No directory under `/home/user/nm-engine` matches it:**
`e161r/spidermonkey` and `t161/` are `161.0-3` (its `MANIFEST.json` says
`"package_version": "161.0-3"`, its `Opcodes.h` has `JSOP_SEMANTICS_VERSION 2`), `rel/` is
`159.0-3`, `rel2/` is an empty download, `ts161/` is the `161.0-3` test sources. The existing
build dirs (`build-ff161`, `build-wt`: against `e161r`; `build-dbgenv`: against `rel`, ff159)
are therefore stale too: CMake's opcode-table check refuses `161.0-3` for this tree. Fetch
the pinned release once (the script verifies every digest before extracting):

```sh
cd /home/user/nightmonkey/.worktrees/pr-h
R=/home/user/nm-engine/rel161-5
B=/home/user/nm-engine/build-prh
L=/home/user/nm-logs/pr-h; mkdir -p "$L"
scripts/fetch-engine-release.sh --jstests false "$R" > "$L/fetch.log" 2>&1; echo "exit $?"
grep -c verified "$L/fetch.log"     # 5 lines "... verified"; 0 means nothing was fetched
```

If the fetch is refused (no access to the YurtOS/yurt-firefox release from this session),
stop and tell the user: there is no local substitute.

**Build** (as in `/home/user/nm-logs/build-base.log`; the cache variables are those of
`/home/user/nm-engine/build-ff161/CMakeCache.txt` with the new release's paths):

```sh
cmake -S . -B "$B" -DSPIDERMONKEY_DIST="$R/spidermonkey" \
  -DNIGHT_TOOLCHAIN_ROOT="$R/toolchain/clang" \
  -DNIGHT_SYSROOT="$R/toolchain/sysroot-wasm32-wasi" > "$L/configure.log" 2>&1; echo "exit $?"
cmake --build "$B" -j4 > "$L/build.log" 2>&1; echo "exit $?"
test -x "$B/bin/inproc-shell.sh" && test -f "$B/bin/js" && test -x "$B/bin/nightmonkey"
```

**Rust** (all four; recheck the base before blaming a failure on H, AGENTS.md):

```sh
cargo fmt --all -- --check                                         > "$L/fmt.log" 2>&1; echo "exit $?"
cargo check --workspace --locked                                   > "$L/check.log" 2>&1; echo "exit $?"
cargo test --workspace --locked                                    > "$L/test.log" 2>&1; echo "exit $?"
cargo clippy --workspace --all-targets --locked -- -D warnings     > "$L/clippy.log" 2>&1; echo "exit $?"
grep -E '^test result' "$L/test.log"    # every line "ok", none "0 passed" for night-compiler
```

**H's own unit tests** (wasm32): `python3 scripts/test-layout-table.py "$B"`; read
`layout-table tests: <N> passed, 0 failed` with `N == EXPECTED`.
**Script tests:** `python3 -m unittest discover -s scripts/tests -v`; `bash -n` on
`scripts/snapshot-roundtrip.sh`; `scripts/check-engine-release.sh`; `actionlint`
(`/usr/local/bin/actionlint` here).

**Local regressions, both lanes** (base at `330ea26`: 147 `.js` files under
`tests/jit-test`; take the base's pass count from a run of the unmodified tree in the
same build setup and require the same number):

```sh
scripts/run-night-tests.sh "$B"                       2>&1 | tee "$L/night-aot.log"    | tail -1
NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B" 2>&1 | tee "$L/night-interp.log" | tail -1
NIGHT_INPROC_STRICT=1 scripts/run-night-tests.sh "$B" 2>&1 | tee "$L/night-strict.log" | tail -1
```

The strict run is the one that matters for H: without it a table H wrongly rejects would
fall back to the interpreter and every test would still pass.

**jit-tests, both lanes** (full run; on this machine the earlier full runs took about 28
minutes compiled and 5 interpreted, `/home/user/nm-logs/jit-driver.log`). Strict in the
compiled lane, as `scripts/ci-suite.sh:57-71` runs it:

```sh
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage \
  scripts/run-jit-tests.sh "$R/testsrc" "$B" -- --format=automation > "$L/jit-aot.log" 2>&1; echo "exit $?"
NIGHT_INPROCESS_OFF=1 \
  scripts/run-jit-tests.sh "$R/testsrc" "$B" -- --format=automation > "$L/jit-interp.log" 2>&1; echo "exit $?"
grep -E '^(Passed|Failed):|passing execution results verified' "$L/jit-aot.log" "$L/jit-interp.log"
```

Check `scripts/run-jit-tests.sh`'s header for the test-source argument before the first run
(the release's `testsrc/` is what `NIGHT_FIREFOX_TESTS` names in CI). Read `Passed`,
`Failed: 0` and the "passing execution results verified" count; compare with a base run.
Scoped jstests are not required: H touches no language semantics. Say so in the report.

**Shipping snapshot flow** (required: H changes snapshot activation):

```sh
scripts/snapshot-roundtrip.sh "$B"; echo "exit $?"          # the gate, with the tier line
"$B/bin/nightmonkey" --shell "$B/bin/js" "$PWD/tests/fixtures/snapshot-roundtrip/main.js" -o "$B/program-aot.wasm"
wasmtime run "$B/program-aot.wasm"                          # compare with the interpreter's output
```

**`wasmtime` is not installed on this machine** (not on `PATH`, not at `$HOME/bin/wasmtime`).
The round-trip script exits 2 without it, which is a missing prerequisite, not a pass.
Install the CLI of the version `wasm-jit-runner` locks (Wasmtime 45.0.3, `Cargo.lock`) at
`$HOME/bin/wasmtime` or set `WASMTIME`; if that is not possible in the session, report the
snapshot flow as **not run** and do not report the PR ready.

**What each check would show if H were wrong:** a wrongly rejected table: the strict
night/jit runs fail with `layout table rejected` in stderr, and the round trip aborts at the
AOT restore; a wrongly accepted table: the named unit case fails; an entry path that does
not delegate: Task 5.3's mutation runs stay green where they must go red.

**Hosted:** the PR tier runs fmt/check/test/clippy, the script tests, the engine build, the
new contract step, local regressions and the `JIT_SUBSET` jit-tests in both lanes. The
snapshot flow is not a hosted gate (AGENTS.md), so its local result is the only evidence.
Check live branch protection before calling any job required.

## Estimates

| Task | Production lines (new or changed logic) | Test and tooling lines |
|---|---|---|
| 1 Harness and primitives | 35 (+25 moved) | 130 C++, 35 Python, 14 CMake, 4 workflow |
| 2 `layoutCellsLen`, ABI 13 | 12 | 8 Rust |
| 3 Parser and block | 75 | 220 C++ |
| 4 `NightAcceptLayout` | 30 | 110 C++ |
| 5 Entry paths, install | 40 (+35 moved) | 90 C++ |
| 6 Round-trip case | 0 | 20 bash, 12 JS, 60 Python |
| **Total** | **about 190** (range 165-210), plus about 60 moved | about 700 |

Against the spec's **135-185**: the midpoint is about 20% over the spec's midpoint and the
top of the range is 14% over the spec's top; well inside the 2x signal. The excess is the
`NightLayoutBlock` class and `NightInprocPrepare`'s signature, which the spec counted as
part of the parse and of `CompileInProcess`. Test lines are about 3.7x production: the
surface is a parser with about fifteen independent rejection rules, two range predicates and
an ordering rule, and each case is one defect on a good table. Six tasks against the spec's
five: the spec's "parse" task is split into primitives (1) and parser (3) so each is
independently verifiable; still within org.md's limit of 7.

## Spec deltas (found by reading `330ea26`; none is silently adopted)

1. **`NightLayoutTable` is already a type.** `runtime/NightRuntime.cpp:289-299` defines
   `struct NightLayoutTable` (the runtime's `rows`/`extLen`/`claims`/`anyTypes` state, reached
   through `RtLayouts(cx)`). The spec uses that name for the parser's owned copy. This plan
   names the owned copy `NightLayoutBlock` and leaves the existing type alone.
2. **`Maybe<...>` cannot carry the reason.** The spec's signature returns
   `Maybe<NightLayoutTable>`, and the same section requires
   `night: layout table rejected: <reason>`. The plan returns `const char*` (null = accepted)
   with the block as an out-parameter.
3. **The parse needs a named caller that owns the whole sequence.** The spec describes the
   order (ranges, atom count, parse, overlap) twice, once per flow. To satisfy "all entry
   paths delegate to that owner" the plan adds `NightAcceptLayout` as the owner of the
   sequence; `NightParseLayoutTable` stays pure with the spec's four inputs. The in-process
   pre-mount steps move from `CompileInProcess` into `NightInprocPrepare` so that the order
   "every check, then the copy" is testable without mounting anything.
4. **There is no C++ unit-test harness in this repository**, and the spec's test plan asks
   for hand-built tables and for the atom case to "run in the in-process lane". Nothing can
   hand the in-process lane or `JS::NightActivate` a malformed table without a fault-injection
   hook, which H must not add (hooks are PR T, and section 8 confines them to `js-inproc`).
   The plan adds one wasm32-wasi test executable run under `wasm-jit-runner` (so the wasm32
   requirement is met) and covers the two real entry paths by the mutation runs of Task 5.3.
   Consequence to accept or reject: "rejected by `NightActivate`" and "nothing mounted" are
   shown on the real paths only by a forced rejection, and case by case on
   `NightAcceptLayout`/`NightInprocPrepare`, the functions those paths call.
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
   Both producers always write the 8-byte header (`mod.rs:189-192`), so no valid table is
   affected.
8. **`nfields <= 16` relies on the compiler capping every row at `LAY_CAP`**
   (`compiler/src/constants.rs:73`). Read: the caps at `likelier/emit.rs:106,742,802,811,852,
   1046,1448`; the filters at `wasm/mod.rs:1336,1348` (`<= 16`, `.min(16)`) look like rows
   could be longer, and the comment at `mod.rs:1468` says they cannot. Not exhaustively
   audited for the `assign_ctor_key`/`assign_lit_key` inputs (`emit.rs:1184,1223,1233`). If
   a strict run rejects a table for `nfields`, that is a spec defect (H would change
   behaviour for a table valid today): stop and tell the user.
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
11. **Local verification inputs.** The task brief expected a fetched engine release matching
    `engine/ENGINE_RELEASE` under `/home/user/nm-engine`; none does (see Verification), and
    `wasmtime`, which the shipping snapshot flow needs, is not installed.
12. **Size.** About 190 production lines estimated against 135-185, and 6 tasks against 5
    (see Estimates).
