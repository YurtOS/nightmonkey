# PR 1a: the representation of a private row entry — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-1a` (branch `pr-1a`).

Revision 1 (not yet reviewed).

**Goal:** Everything that lets a constructor's layout row hold a private field, **with no
producer**: nothing in this PR creates a private id, so no program compiles or runs
differently. After it:

1. the compiler has one prefix relation over rows (`row_is_prefix`), and its four consumers
   use it;
2. `Names` can hold a private id (`intern_private`, `is_private`), and such an id can never
   become an atom;
3. a MIR layout can mark a slot opaque (`Layout.opaque`, `define_field`, `define_opaque`,
   `priv` in the text), and all three writers of a layout go through that one rule;
4. the layout table's wire has a second legal entry, `0x8000_0000 | k`; the runtime's parser
   accepts exactly the well-formed ones, and the readers never take one for a name; the ABI
   version is 14;
5. the compiler writes that entry for a private id;
6. a private id's entry carries no claim, and the snapshot tool never stamps a row that has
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

**Everything below was prototyped** in a scratch clone of `16e0ccc` (never in this worktree)
and built into `/home/user/nm-engine/build-p1a`. The numbers quoted are measured there unless
a line says "derived" or "not measured". The code blocks are that prototype; the executing
agent re-creates them test-first and re-measures every predicted output.

## Step 0 (spec `:1217-1230`): does it gate this PR?

**It does not gate 1a. It gates 1b, and it has now been run once (below).**

The spec puts it "before any code" (`:1217`) and gives it one consumer: the user's decision
between "accepting slice 1's speed and funding slices 2 and 3" (`:1228-1230`, open question 1
at `:1373-1374`; `:1333` "Slice 1 speed: unmeasured (step 0)"). Three PRs of code (H, K, T)
merged without it and none of their plans mentions it, so the spec's literal order is already
missed; that is reported here, not repaired silently. For 1a the number changes nothing: 1a
builds a representation with no producer and changes no behaviour (`:1247-1248`), so the
quantity Step 0 measures ("on today's build", `:1217`) is the same before and after 1a, and
no decision in this plan depends on it. For 1b it matters: 1b is the first PR whose value is
the speed the number predicts, and the user may want slices 2 and 3 planned with it.

Step 0 needs no code. It was run for this plan on `/home/user/nm-engine/build-prt`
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

`P2 - Q` is 163 to 170 ns: the two generic check+define pairs cost about that much more than
two inline public adds. `Q - E` is 12 to 17 ns. By the spec's formula
(`Priv_after_slice1 ~= Pub + (P2 - Q)`, `:1220`), a class whose public construction costs what
`Q` costs here (about 150 ns) would be at about 2.1x after slice 1, and one at the spec's
"about 200 ns" (`:1226`) at about 1.8x. **Slice 1 alone misses a 1.25x gate by a wide margin**,
as the spec expected (`:1226-1228`).

What was measured, checked as the spec asks (`:1221-1224`), on the same programs with 20,000
constructions per run: `Q`'s MIR has two `init_field` ops; `P2`'s constructor has two
`js.rt.checkprivatefield` + `js.rt.initelem` pairs and no `init_field`; in all three programs
no exit of the constructor is taken. **One exit is taken, and the spec said zero:** a
`Continue` exit of `run` itself (pc 30, the loop), 4,856 times out of 160,000 iterations, the
same count in `E`, `Q` and `P2`. It is in the harness, not in the constructor, and it is equal
across the three, so it cancels in both differences; it is named here because "zero exits" is
not what the census shows. Limits: one machine (4 cores), one engine revision, wasmtime's JIT
under `wasm-jit-runner`, two passes. The number is good enough to answer "is slice 1 near the
gate" (no) and not good enough to size slices 2 and 3.

**For the user:** open question 1 of the spec can be answered with this. It does not block
this PR.

## Scope

- The six pieces above with their tests, two wire fixtures, and the pinned count of layout-table
  cases.
- Two refactors that carry no private-name behaviour and are needed so the rule has one owner:
  the four prefix comparisons (Task 1) and the three layout writers (Task 3).

## Non-goals (do not plan or build any of this here)

- **No producer.** No scanner change, no `WritePrivate` event, no `private_inits`, no
  `expand_ctor_row` change, no `ctor_note_private_add` (1b). `intern_private` has no caller
  outside tests when this PR merges.
- No add-check rule (D6), no stamp rule (D9), no vouched define (1b). `NightAddPropCheck` gets
  the accessor, not a rule.
- No jit-test with a private field's row: no program can have one yet. The engine-side reader
  changes (Task 4) cannot execute on an opaque entry until 1b; see "What 1a cannot test".
- No change to `NightStoreConforms` or `DefineKeepsTypes` (spec `:527-528`: they compare names
  and never match an opaque entry).
- No change to the two prefix comparisons in `compiler/src/likelier/emit.rs` (`:812`, `:1048`);
  the spec names four sites (`:366-372`) and these are not among them (delta 10).
- No pref-off facts manifest (1b, spec `:1171-1195`).
- No hosted CI dispatch.

## Global constraints

- **No behaviour change.** No test in this PR runs a program whose behaviour differs. The
  evidence is in Verification: the facts dumps of the night-test corpus are equal before and
  after, both lanes of the night tests pass with unchanged totals, and the snapshot flow works
  at ABI 14. `js` is **not** byte-identical to the base (the runtime and the ABI word change);
  that comparison, which T used, does not apply here.
- **Readers before the parser.** The commit that lets `NightParseLayoutTable` accept an opaque
  entry comes after the commit that makes every reader safe for one (Task 4, commits 2 and 3).
  No commit has a parser that accepts what a reader would index the atom table with.
- **Runtime before compiler.** Task 4 (the runtime accepts the entry) lands before Task 5 (the
  compiler writes it). Both are in one PR and one ABI version; the order matters only for
  bisecting.
- **Red test first.** Each task commits its failing tests, runs them, records the output, then
  commits the change. Two kinds of red are kept apart:
  - *feature absent*: the tests fail because the behaviour is not there yet. Where the tests
    need a new name to compile, the red commit adds it as a stub that is named in the task
    (a stub is the smallest body that compiles and is wrong);
  - *controls*: the finished check is run against a wrong implementation (a mutant) and must
    report the failure for the stated reason.
  **Task 1 has no feature-absent red**: it is a refactor with no behaviour to add. It commits
  a characterization test that is green at the base, then the refactor, and shows with
  mutants that the test can fail (org.md "Red test first" names fixes and features; K's plan
  did the same for its refactor).
- **Mutants are re-run at execution and reported per sample**: for each mutant, the tests
  that failed and the first diagnostic. The tables below hold the prototype's results.
- **Scratch edits never reach a commit.** A mutant is applied to one file, built, run, and
  undone with `git checkout -- <file>` before anything else is done. Before every commit,
  `git status --porcelain` and `git diff --stat` are read and show only the task's files.
- **One owner each** (table below).
- **Hosted CI budget.** `AGENTS.md` links no gates document (searched: no link, and no file
  under `docs/` that sets a budget). This plan dispatches no hosted CI; the PR's own checks
  run on the one push that org.md "Review before you push" allows.
- **Disk.** This machine had 5.3 GB free. Measured here: a debug `cargo test --workspace`
  target with default settings grew to **4.3 GB** (T's plan says about 1.6 GB); a CMake build
  directory is 1.9 GB. They do not fit together. Do the Rust work with
  `export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` (target
  2.2 GB after all of this plan's runs), delete the `target` directory before the CMake build,
  and check `df -h /home/user` before each.
- **Environment trap (this session's machine).** An `rm` guard is first on `PATH` and refuses
  `rm` called from a script (`rm: command not found`, status 127). At `16e0ccc`,
  `python3 -m unittest discover -s scripts/tests` therefore reports `Ran 234 tests ... FAILED
  (failures=22, skipped=10)`, all 22 in `test_snapshot_roundtrip.py`. That is the base's result
  here, not this PR's (1a adds no script test: the prototype reports the same line); hosted CI
  has `rm`. Do not work around the guard.
- **Process note.** `docs/agents/org.md` is an older copy of the org rules than
  `/home/user/yurtos-rules/org.md` (spec open question 5, `:1379-1381`). Nothing in this plan
  depends on a rule the two state differently.

## Pieces (checked against `16e0ccc`)

| # | Piece | Where it goes | What is there today |
|---|---|---|---|
| 1 | prefix relation | `compiler/src/wasm/mir/stamp.rs` (new functions beside `early_key`); callers `compiler/src/wasm/mod.rs:201-212` (serialized bound), `:1290-1300` (`ext_bound_of`), `:1307-1315` (prefix keys), `nightmonkey/src/main.rs:407-419` (the tool's copy of the bound) | four inline comparisons, three of them the same expression |
| 2 | private ids | `compiler/src/ids.rs:430-472` (`Names`); `AtomTable::intern`, `compiler/src/wasm/translate.rs:878-888` | one namespace, every id resolvable by its text |
| 3 | opaque slots in MIR | `compiler/src/mir/module.rs:23-36` (`Layout`); writers `compiler/src/wasm/mir/build/ctors.rs:137-184` (`make_ctor_layout`), `compiler/src/wasm/mir/build/props.rs:802-811` (typed site), `compiler/src/wasm/mir/inline.rs:246-256` (merge); text `compiler/src/mir/print.rs:76`, `:739-749`, `compiler/src/mir/parse.rs:803-844` | each writer matches on `fields[slot]` itself; `hole` is the only undescribed slot |
| 4 | wire, runtime side | `runtime/NightLayoutTable.h:74` (`LayoutRowIsPrefix`), `:254-270` (the check list), `:335-338` (the atom-id test); `runtime/NightRegistration.h:33` (ABI 13) | an entry is an atom id below the atom count |
| 5 | readers | `runtime/NightRuntime.cpp`: `AtomIdChecked` `:1326`, `FillConstructCellFinal` `:7284-7310` (one caller), `night_runtime_new_this_init` `:7321-7345`, `NightSlotTableFor` `:7562-7600`, `NightAddPropCheck` `:7765-7800`; unchanged: `NightStoreConforms` `:2306`, `DefineKeepsTypes` `:2417` | every row entry indexes `RtNames(cx).ids` |
| 6 | wire, compiler side | `serialize_layout_table`, `compiler/src/wasm/mod.rs:189-226` | `atoms.intern(name)` for every field |
| 7 | claims | `emit_class_rows`, `compiler/src/likelier/emit.rs:2868-2940`, the one place that builds `ClassFieldFacts` (`compiler/src/facts.rs:152`) | claims from the row's masks, ranges and the class view |
| 8 | snapshot tool | `nightmonkey/src/main.rs:402-436` (`row_of`), `:501-527` (the match), no test in the crate | rows matched to heap objects by the text of their names |
| 9 | C++ cases | `tests/runtime/layout_table_test.cpp` (90 cases), `scripts/test-layout-table.py:14` (`EXPECTED = 90`), run hosted by `engine-release.yml` "Layout table unit tests" | |

## Owners (org.md "Single owner for every invariant")

| Invariant | Owner | Everyone else |
|---|---|---|
| "Row `a` is a prefix of row `b`" in the compiler | `row_is_prefix` (`wasm/mir/stamp.rs`) | `ext_len` (the bound, three consumers) and `is_prefix_key` (the fourth) are built on it and add only their own conditions; no caller compares slices |
| The same relation over wire values | `LayoutRowIsPrefix` (`NightLayoutTable.h:74`, from H), unchanged | the parser's bound recomputation is the independent check that the two agree (D5) |
| Which `NameId`s are private | `Names` (`intern_private`, `is_private`) | everyone asks `is_private`; nobody inspects the text |
| "A private id is never an atom" | the assertion in `AtomTable::intern` | the serializer and `make_ctor_layout` branch on `is_private` before they would intern |
| What two descriptions of one layout slot agree on | `Layout::define_field` / `define_opaque` (`mir/module.rs`) | `make_ctor_layout` (through `describe_row`), the typed-site writer and the inliner's merge call them and act on `false` |
| The text of an opaque slot | `print.rs` (writer) and `parse.rs` (reader), tied by `priv_roundtrips` | |
| What an entry of the layout table may be (trust boundary: module bytes to runtime) | `NightParseLayoutTable` | readers index without further checks (spec `:517`) |
| "Is this entry opaque", "what key does it name" | `LayoutEntryIsOpaque` (`NightLayoutTable.h`) and `LayoutRowKey` (`NightRuntime.cpp`) | the five reader sites; none tests the bit itself |
| The wire value of a private id | `serialize_layout_table` | the fixture `tests/fixtures/layout-wire/private-rows.inc` ties it to the parser |
| "An opaque entry carries no claim" | `emit_class_rows` (spec `:118-123`) | the serializer asserts it and does not repair it; the parser rejects a nonzero claim word |
| Which rows the snapshot tool may stamp | `StampRows` (`nightmonkey/src/main.rs`) | the stamping loop asks `pick` |
| The ABI version | `NightAotAbiVersion` | scraped by `compiler/build.rs` and `snapshot/build.rs` |

## File structure

| File | Task | Kind |
|---|---|---|
| `compiler/src/wasm/mir/stamp.rs`, `compiler/src/wasm/mod.rs`, `nightmonkey/src/main.rs` (the bound) | 1 | production (refactor) |
| `compiler/src/wasm/translate.rs` (test helpers and one test), `tests/fixtures/layout-wire/named-rows.inc` (new), `tests/runtime/layout_table_test.cpp`, `scripts/test-layout-table.py` | 1 | test |
| `compiler/src/ids.rs`, `compiler/src/wasm/translate.rs` (`AtomTable::intern`) | 2 | production |
| `compiler/src/ids.rs` (test module, new), `compiler/src/wasm/translate.rs` (one test) | 2 | test |
| `compiler/src/mir/module.rs`, `mir/print.rs`, `mir/parse.rs`, `wasm/mir/build.rs`, `wasm/mir/build/ctors.rs`, `wasm/mir/build/props.rs`, `wasm/mir/inline.rs` | 3 | production |
| `compiler/src/mir/module.rs`, `mir/ops.rs`, `mir/tests/mod.rs`, `wasm/mir/build/ctors.rs`, `wasm/mir/inline.rs`, `wasm/translate.rs` (tests) | 3 | test |
| `runtime/NightLayoutTable.h`, `runtime/NightRuntime.cpp`, `runtime/NightRegistration.h` | 4 | production |
| `tests/runtime/layout_table_test.cpp`, `tests/fixtures/layout-wire/private-rows.inc` (new), `scripts/test-layout-table.py` | 4 | test |
| `compiler/src/wasm/mod.rs` (`serialize_layout_table`, `LAYOUT_OPAQUE`) | 5 | production |
| `compiler/src/wasm/translate.rs` (two tests) | 5 | test |
| `compiler/src/facts.rs`, `compiler/src/likelier/emit.rs`, `nightmonkey/src/main.rs` (`StampRows`) | 6 | production |
| `compiler/src/likelier/emit.rs` (test module, new), `nightmonkey/src/main.rs` (test module, new) | 6 | test |

Six tasks, the spec's six (`:1237`), in the spec's order except that the runtime half of the
wire (Task 4) comes before the compiler half (Task 5).

## What 1a cannot test, and where it is tested

Nothing produces a private id, so no compiled module carries an opaque entry, so the five
edited sites of `NightRuntime.cpp` (Task 4) never see one in any test of this PR. What 1a
shows for them:

- the two decisions they make are pure functions in `NightLayoutTable.h`
  (`LayoutEntryIsOpaque`, `LayoutRowPrefixIsNamed`) with a unit test and mutants;
- the edited functions still do what they did for named rows: the night tests in both lanes
  and the jit-test subset run them on every constructor with a row (Verification);
- the code is reviewed against spec 6.2a line by line (the hunks are below).

What 1b must add, because only 1b can (it is listed here so that 1b's plan picks it up, not
as work for this PR): a pref-on program whose row is `[P, a]` with a constructor call that
asks for a named prefill (`night_runtime_new_this_init` returns 2 and the object is still
built correctly), a by-name read and write of `a` on its instances through
`NightSlotTableFor` (slot 1, not 0), and a public property spelled like the dump text on such
an instance (the add check's name search does not find the opaque position). Each needs the
mutant "treat the opaque entry as atom id `entry & 0x7FFF_FFFF`" to fail.

`FillConstructCellFinal`'s new test is unreachable through its one caller
(`night_runtime_new_this_init` returns before calling it on such a row). It is kept because
the spec names the function (`:520-525`) and it is the function that indexes `ids[row[i]]`;
dropping it is open choice 2.

---

### Task 1: one prefix relation for layout rows

**Files:** `compiler/src/wasm/mir/stamp.rs`, `compiler/src/wasm/mod.rs`,
`nightmonkey/src/main.rs`, `compiler/src/wasm/translate.rs` (tests),
`tests/fixtures/layout-wire/named-rows.inc`, `tests/runtime/layout_table_test.cpp`,
`scripts/test-layout-table.py`.

**What changes.** Three functions in `stamp.rs`, and the four comparisons call them. The
spec asks for `row_is_prefix` (`:366-372`). `ext_len` and `is_prefix_key` are this plan's
(delta 1): three of the four sites are the same eight-line expression around the comparison,
and the spec's test ("the four compiler consumers ... agree on a table", `:972-974`) needs the
consumers as functions that take rows.

```rust
/// Whether row `a` is a prefix of row `b`. Not strict: a row is its own
/// prefix, and the empty row is a prefix of every row. The compiler's one
/// prefix relation over layout rows (D5); `LayoutRowIsPrefix`
/// (runtime/NightLayoutTable.h) is the same definition over wire values.
pub fn row_is_prefix(a: &[NameId], b: &[NameId]) -> bool {
    a.len() <= b.len() && b[..a.len()] == *a
}

/// The length of the longest of `rows` that `fields` is a prefix of, or
/// its own length when none is (the add-check bound, in fields).
pub fn ext_len<'a>(rows: impl IntoIterator<Item = &'a Vec<NameId>>, fields: &[NameId]) -> usize {
    rows.into_iter()
        .filter(|ef| row_is_prefix(fields, ef))
        .map(Vec::len)
        .max()
        .unwrap_or(fields.len())
}

/// Whether row `p` is a prefix key of row `fields`: a non-empty, strictly
/// shorter prefix of it (a restamp to `fields` admits a word keyed or
/// stamped with such a row).
pub fn is_prefix_key(p: &[NameId], fields: &[NameId]) -> bool {
    !p.is_empty() && p.len() < fields.len() && row_is_prefix(p, fields)
}
```

(`use crate::ids::{NameId, ScriptId, Site};` at the top of the file.)

**Commit 1 (the characterization test; green at the base's behaviour):**
`test: characterize the prefix relation's consumers on one table`. It adds the three
functions above (not yet called by production code), `#[derive(Default)]` on `EnvLayout`
(`mod.rs:937`; every field has a `Default`, measured: it compiles; it is there so a test can
build a table from hand-made rows, delta 3), and:

`compiler/src/wasm/mir/stamp.rs`, in `mod tests`:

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

`compiler/src/wasm/translate.rs`, at the end of `mod tests` (the helpers are used again by
Task 5):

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

/// A layout table of `rows` serialized as the producers do, as words,
/// with the atom table it filled.
fn wire_of(names: Names, rows: &[Vec<NameId>]) -> (Vec<u32>, AtomTable) {
    let mut env = crate::wasm::EnvLayout {
        layout_mode: 2 | crate::wasm::LAYOUT_ANY_TYPES,
        ..Default::default()
    };
    for (i, row) in rows.iter().enumerate() {
        let key = crate::ids::LayoutKey::new(u32::try_from(i).unwrap());
        env.layout_ctors.push(key);
        env.likely_class_layouts.insert(key, row.clone());
    }
    let mut atoms = AtomTable::new(names);
    let bytes = crate::wasm::serialize_layout_table(&env, &mut atoms);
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

/// The compiler's consumers of the prefix relation agree on one table
/// (an empty row, two equal rows, a three-deep chain), and its
/// serialized form is the fixture the runtime's recomputation accepts
/// (`wire_named_rows_accepted`, layout_table_test.cpp).
#[test]
fn prefix_consumers_agree_on_named_rows() {
    use crate::wasm::mir::stamp::{ext_len, is_prefix_key};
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
    // Per row: the longest row it is a prefix of, and its prefix keys.
    let want: [(usize, &[usize]); 8] = [
        (3, &[]),
        (3, &[]),
        (3, &[1]),
        (3, &[1, 2, 4]),
        (3, &[1]),
        (2, &[1]),
        (2, &[]),
        (2, &[6]),
    ];
    let (words, _) = wire_of(names, &rows);
    let wire = wire_rows(&words);
    let mut failures = vec![];
    for (i, row) in rows.iter().enumerate() {
        let len = ext_len(&rows, row);
        let keys: Vec<usize> = (0..rows.len())
            .filter(|&p| p != i && is_prefix_key(&rows[p], row))
            .collect();
        if (len, keys.as_slice()) != want[i] {
            failures.push(format!("row {i}: ext_len {len}, prefix keys {keys:?}"));
        }
        let bound = crate::wasm::translate::FIXED_SLOTS_BASE + 8 * want[i].0 as u32;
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

The table is the spec's: an empty row, two equal rows (2 and 4), a three-deep chain
(1, 2, 3). `tests/fixtures/layout-wire/named-rows.inc` is the serializer's output for it,
written once from the test's own failure message (`wire_text`) and then checked in:

```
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

(with a `//` comment header naming the two tests that read it; the file is a C array body, so
the C++ test includes it and the Rust test parses it with `wire_fixture`).

`tests/runtime/layout_table_test.cpp`, after `parse_rejects_order_atom_before_cells`: this is
"the runtime's recomputation" of the spec's sentence. The parser recomputes every bound
(`NightLayoutTable.h`, check 7) and accepts the compiler's table only if they are the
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
cargo test --locked -p night-compiler --lib -- row_is_prefix prefix_consumers; echo "exit $?"
# test result: ok. 2 passed; 0 failed   (exit 0)
python3 scripts/test-layout-table.py "$B"; echo "exit $?"     # layout-table: 91 passed
```

**Commit 2 (the refactor):** `refactor: one prefix relation for layout rows`.

`compiler/src/wasm/mod.rs`, the re-export the tool uses (`:33`):

```rust
    pub use super::mir::stamp::{early_key, ext_len};
```

the serialized bound (`:201-212`), where the eleven-line `let max_len = env.layout_ctors.iter().filter(...)...` becomes:

```rust
        let rows = env
            .layout_ctors
            .iter()
            .map(|e| &env.likely_class_layouts[e]);
        let max_len = mir::stamp::ext_len(rows, fields);
```

and the other two sites:

```diff
--- a/compiler/src/wasm/mod.rs
+++ b/compiler/src/wasm/mod.rs
@@ -1289,15 +1306,8 @@ pub fn layout_env(
     // bound table (the retired guard cells' region) at install.
     let ext_bound_of = |key: LayoutKey| -> u32 {
         let fields = &likely_class_layouts[&key];
-        let max_len = layout_ctors
-            .iter()
-            .filter(|&&e| {
-                let ef = &likely_class_layouts[&e];
-                ef.len() >= fields.len() && ef[..fields.len()] == fields[..]
-            })
-            .map(|&e| facts.classes[&e].fields.len())
-            .max()
-            .unwrap_or(fields.len());
+        let rows = layout_ctors.iter().map(|e| &likely_class_layouts[e]);
+        let max_len = mir::stamp::ext_len(rows, fields);
         translate::FIXED_SLOTS_BASE + 8 * u32::try_from(max_len).unwrap()
     };
     let stamp_in_of_key: HashMap<LayoutKey, translate::StampCtorIn> = layout_ctors
@@ -1307,10 +1317,7 @@ pub fn layout_env(
             let prefix_keys: Vec<u32> = layout_ctors
                 .iter()
                 .filter(|&&p| {
-                    p != key && {
-                        let pf = &likely_class_layouts[&p];
-                        !pf.is_empty() && pf.len() < fields.len() && fields[..pf.len()] == pf[..]
-                    }
+                    p != key && mir::stamp::is_prefix_key(&likely_class_layouts[&p], fields)
                 })
                 .map(|&p| ctor_layout_id[&p])
                 .collect();
```

`ext_bound_of` took the candidate's length from `facts.classes[&e].fields.len()` and now takes
it from `likely_class_layouts[e].len()`: the same number, since `likely_class_layouts` is
`facts.classes` mapped field by field to names (`mod.rs:1143-1147`).

`nightmonkey/src/main.rs:407-419`, the tool's copy of the bound:

```rust
            .map(|key| {
                let rows = env
                    .layout_ctors
                    .iter()
                    .map(|e| &env.likely_class_layouts[e]);
                night_compiler::wasm::stamp::ext_len(rows, &env.likely_class_layouts[key])
            })
```

Run: the two commands of commit 1 again, same output (the fixture comparison now goes through
`ext_len`: an unchanged table is the evidence that the serialized bound did not move), then
`cargo test --workspace --locked` with `night-compiler`'s lib line at `141 passed` (base 139).

**Controls (mutants; prototype results):**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| R1 `row_is_prefix`: `<=` to `<` (strict) | `row_is_prefix_is_not_strict` | `row_is_prefix([NameId(1), NameId(2)], [NameId(1), NameId(2)]) is not true` (derived from the case list) |
| R2 `is_prefix_key` without `!p.is_empty()` | `prefix_consumers_agree_on_named_rows` | `row 1: ext_len 3, prefix keys [0]` (derived) |
| R3 `is_prefix_key`: `<` to `<=` (equal rows are prefix keys) | `prefix_consumers_agree_on_named_rows` | `row 2: ext_len 3, prefix keys [1, 4]` (derived) |
| R4 `ext_len`: arguments of `row_is_prefix` swapped | `prefix_consumers_agree_on_named_rows` (and, once Task 5 is in, `private_ids_on_the_wire`) | a `row N: ext_len` line and `the table is not the fixture` |

All four were run on the finished prototype: each failed exactly the tests listed
(`/home/user/nm-logs/1a-mutants-rust.log`). The first diagnostics of R1 to R3 are derived;
record the real ones at execution.

**Not observable, reported:** `StampCtorIn.ext_bound`, which `ext_bound_of` fills
(`mod.rs:1326`), is read nowhere in the repository (`grep -rn ext_bound compiler nightmonkey
snapshot`: the field, its writer and test literals that set it to 0). The second consumer of
the relation therefore has no observable output; the test covers it through `ext_len`, the
function it now calls. Removing the dead field is not in scope (open choice 3).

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

`is_private` needs no second set (delta 2): a private id is exactly an id whose own text does
not resolve to it, which is what "not entered in `by_val`" (spec `:113-114`) means. It is one
hash lookup; its callers are the serializer (per row entry), `make_ctor_layout` (per row
entry), `emit_class_rows` (per row entry) and the assertion (per new atom), none of them hot.
The scope and slot are `u32` because the scanner's `CKey::Aliased { scope, slot }` carries
them so (spec `:133-134`); 1b passes them through.

Run: the same command, `2 passed`; lib total `143 passed`.

**Controls:**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| N1 `intern_private` also enters the id in `by_val` | `private_ids_are_per_binding`, `private_id_is_never_an_atom` (and every later test that uses a private id) | `the dump text resolves` / `test did not panic as expected` |
| N2 the map is keyed by slot only (`(0, slot)`) | `private_ids_are_per_binding` | `two bindings share an id` (derived) |
| N3 `is_private` is "the text does not resolve at all" (`.is_none()`) | `private_ids_are_per_binding` (and Task 3's builder test) | `a private id is not private` (derived: the id whose text was interned publicly) |
| N4 the assertion removed | `private_id_is_never_an_atom` | `test did not panic as expected` |

---

### Task 3: an opaque slot in a MIR layout, one rule, three writers, `priv`

**Files:** `compiler/src/mir/module.rs`, `mir/ops.rs` (one test literal), `mir/print.rs`,
`mir/parse.rs`, `mir/tests/mod.rs`, `wasm/mir/build.rs`, `wasm/mir/build/ctors.rs`,
`wasm/mir/build/props.rs`, `wasm/mir/inline.rs`, `wasm/translate.rs` (one test).

**The rule** (spec `:303-307`): at one slot, named and named agree iff equal, opaque and opaque
agree, named and opaque never. Today each of the three writers matches on `fields[slot]`
itself. After this task the match exists once, in `Layout`.

**Commit 1 (red; it also moves the three writers onto the rule):**
`test: an opaque layout slot, through each writer and the text`. This commit contains the
refactor with the opaque half stubbed off, and the tests. Its production content is the green
diff below **with these seven differences**, which are the stubs:

| Where | In the red commit |
|---|---|
| `Layout::define_field` | without `if self.is_opaque(slot) { return false; }` |
| `Layout::define_opaque` | body `let _ = slot; false` |
| `Layout::is_opaque` | body `let _ = slot; false` |
| `inline.rs`, the merge | without the `if lay.is_opaque(i) { ... continue; }` block |
| `ctors.rs`, `make_ctor_layout` | without the `if names.is_private(n) { return (None, MType::VAL_TOP); }` |
| `print.rs` | without the `None if l.is_opaque(i) => "priv".into(),` arm |
| `parse.rs` | without the `priv` arm (the `opaque` variable stays `FieldSet::EMPTY`) |

So in the red commit the three writers already call `define_field` (and `describe_row`), with
today's behaviour, and nothing is opaque. **The pre-existing tests are the characterization of
that refactor**: the run below must show the 143 tests of Task 2's head passing and exactly
the five new ones failing. A sixth failure is a refactor that changed behaviour: stop.

The tests. `compiler/src/mir/module.rs` (spec `:1009`: "opaque bit set, no `FieldDef`"):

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
    check(l.define_opaque(15), "opaque refused at slot 15");
    check(!l.define_opaque(16), "opaque accepted at slot 16");
    check(
        !l.is_opaque(16) && !l.is_opaque(40),
        "a slot past 15 reads as opaque",
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
```

`compiler/src/mir/tests/mod.rs` (spec `:1010`: "`priv` round-trips through printer and parser"):

```rust
/// An opaque slot is `priv` in the text: apart from an undescribed slot
/// (`hole`) and from a field named "priv", through printer and parser.
#[test]
fn priv_roundtrips() {
    use crate::mir::types::FieldSet;
    let line = "  layout L3 = { priv, a: val{int32}, hole, priv, \"priv\": val }";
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
    // `hole` and `priv` differ in the module, not only in the text.
    let holes =
        parse_ok("module {\n  layout L3 = { hole, a: val{int32}, hole, hole, \"priv\": val }\n}\n");
    assert_ne!(m, holes);
    // `opaque` records the 16 positions a constructor's row has.
    let wide = |n: usize| {
        format!(
            "module {{\n  layout L3 = {{ {}priv }}\n}}\n",
            "hole, ".repeat(n)
        )
    };
    assert_roundtrip(&parse_ok(&wide(15)));
    let e = parse(&wide(16)).expect_err("priv at slot 16");
    assert!(e.msg.contains("`priv` past slot 15"), "{e}");
}
```

`compiler/src/wasm/mir/build/ctors.rs`, a new test module (writer 1; spec `:1009-1010`:
"conflicts through each of the three writers"):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use mir::module::{FieldDef, Layout};

    /// A constructor's row goes into the module's layout through the
    /// layout's own rule: an opaque position and a named one never agree,
    /// in either order.
    #[test]
    fn describe_row_opaque_slots() {
        let a = mir::entity::AtomId::from_u32(0);
        let named = |l: &mut Layout, slot| {
            assert!(l.define_field(
                slot,
                FieldDef {
                    name: a,
                    claim: MType::VAL_TOP
                }
            ));
        };
        let row = [(None, MType::VAL_TOP), (Some(a), MType::VAL_TOP)];
        let mut failures = vec![];
        let mut l = Layout::default();
        if !describe_row(&mut l, &row) || !l.is_opaque(0) || l.fields[0].is_some() {
            failures.push(format!("the row [priv, a] on an empty layout: {l:?}"));
        }
        if l.fields[1].as_ref().map(|f| f.name) != Some(a) || l.is_opaque(1) {
            failures.push(format!("the named field of [priv, a]: {l:?}"));
        }
        if !describe_row(&mut l, &row) {
            failures.push("the same row again is refused".to_string());
        }
        let mut l = Layout::default();
        named(&mut l, 0);
        if describe_row(&mut l, &row) {
            failures.push("opaque accepted on a slot a typed site named".to_string());
        }
        let mut l = Layout::default();
        assert!(l.define_opaque(1));
        if describe_row(&mut l, &row) {
            failures.push("a named field accepted on an opaque slot".to_string());
        }
        let mut l = Layout::default();
        named(&mut l, 2);
        if describe_row(&mut l, &row) {
            failures.push("a layout describing more slots than the row accepted".to_string());
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
```

`compiler/src/wasm/mir/inline.rs`, a new test module (writer 3):

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn module(layout: &str) -> Module {
        mir::parse(&format!("module {{\n  layout L3 = {{ {layout} }}\n}}\n")).expect("parse")
    }

    /// Merging a callee's layouts keeps its opaque positions and refuses
    /// a slot one side names and the other has opaque.
    #[test]
    fn merge_opaque_slots() {
        // (caller, callee, the merged layout or the refusal)
        let cases = [
            ("", "priv, a: val", Ok("priv, a: val")),
            ("hole, a: val", "priv", Ok("priv, a: val")),
            ("priv", "priv, a: val", Ok("priv, a: val")),
            ("priv, a: val", "hole, a: val", Ok("priv, a: val")),
            ("a: val", "priv", Err(())),
            ("priv", "a: val", Err(())),
            ("priv, a: val", "priv, priv", Err(())),
        ];
        let mut failures = vec![];
        for (caller, callee, want) in cases {
            let mut mm = module(caller);
            let got = merge_module(&mut mm, &module(callee))
                .map(|_| mir::print_module(&mm))
                .map_err(|e| e.to_string());
            let ok = match (&got, want) {
                (Ok(text), Ok(l)) => *text == mir::print_module(&module(l)),
                (Err(e), Err(())) => e == "inline: layouts disagree on a field",
                _ => false,
            };
            if !ok {
                failures.push(format!("{{ {caller} }} + {{ {callee} }}: {got:?}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
```

Writer 2, the typed-site writer (`props.rs`), has no test of its own: after this task its
whole rule is `if !l.define_field(slot, FieldDef { name, claim }) { return None; }`, and
"a named field on an opaque slot is refused" is `layout_slot_rule`'s
`a named field accepted on an opaque slot`. Reaching it through a build needs a typed site
whose slot a private id holds, which only 1b's producer can make (delta 4). It is covered by
review of the two-line hunk and by mutant L1.

`compiler/src/wasm/translate.rs`, before `guard_ctor_mir` (spec `:1010-1011`: "a public atom
spelled like the dump text does not resolve to the opaque position"; it reuses
`built_standalone_ctor`, `:6576`):

```rust
/// A constructor whose row is one private id gets an opaque slot, and
/// its store of the public property spelled like the id's dump text
/// does not resolve to that slot. The control is the same build with
/// the public name in the row.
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
    let build = |n: NameId| built_standalone_ctor(h, &source, &opts, &names, &s, n, K_OK).0;
    let layout = |m: &str| {
        m.lines()
            .find(|l| l.contains("layout L"))
            .map(str::trim)
            .map(str::to_string)
    };
    let mut failures = Vec::new();
    let named = build(public);
    if !named.contains("init_field") || layout(&named).is_some_and(|l| l.contains("priv")) {
        failures.push(format!("control, the public row:\n{named}"));
    }
    let opaque = build(p);
    if opaque.contains("init_field") {
        failures.push("the public store is an init_field of the opaque slot".to_string());
    }
    if !layout(&opaque).is_some_and(|l| l.ends_with("{ priv }")) {
        failures.push(format!(
            "the layout is {:?}, not {{ priv }}",
            layout(&opaque)
        ));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
```

`compiler/src/mir/ops.rs:1227`, the test's `Layout` literal gains `opaque: FieldSet::EMPTY,`.

Run and the red output (measured with exactly these stubs, `/home/user/nm-logs/1a-red-task3.log`):

```sh
cargo test --locked -p night-compiler --lib; echo "exit $?"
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
---- mir::tests::priv_roundtrips stdout ----
parse error: line 2: expected `:`, found `,`
---- wasm::mir::build::ctors::tests::describe_row_opaque_slots stdout ----
assertion failed: l.define_opaque(1)
---- wasm::mir::inline::tests::merge_opaque_slots stdout ----
parse: ParseError { line: 2, msg: "expected `:`, found `,`" }
---- wasm::translate::tests::public_name_does_not_resolve_an_opaque_slot stdout ----
the public store is an init_field of the opaque slot
the layout is Some("layout L4094 = { \"#7.2\": val }"), not { priv }
test result: FAILED. 143 passed; 5 failed          (exit 101)
```

(Measured on the finished prototype with the stubs applied: `146 passed; 5 failed`, the 146
including three tests of Tasks 5 and 6 that do not exist yet at this commit.)

**Commit 2 (green):** `feat: Layout.opaque with one slot rule for the three writers; priv in MIR text`.
The whole production diff of the task (commit 1 has all of it but the seven stubs):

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
@@ -35,6 +40,46 @@ pub struct Layout {
 }
 
 impl Layout {
+    /// Describe slot `slot` as the named field `def`. `false` (no
+    /// definition changes) where the slot is opaque or holds another
+    /// definition. With `define_opaque`, the one rule for what two
+    /// descriptions of a slot agree on: named with named iff equal, opaque
+    /// with opaque, never named with opaque.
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
+    /// Describe slot `slot` as opaque. `false` (no definition changes)
+    /// where it holds a named field, or is past the positions a
+    /// constructor's row has (`FieldSet::WORD_BITS`).
+    pub fn define_opaque(&mut self, slot: usize) -> bool {
+        if slot >= FieldSet::WORD_BITS as usize {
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
```

```diff
--- a/compiler/src/mir/print.rs
+++ b/compiler/src/mir/print.rs
@@ -73,7 +73,7 @@ pub fn atom_str(s: &JsString) -> String {
 
 /// Words the parser gives meaning in an atom's position.
 fn is_reserved_word(s: &str) -> bool {
-    matches!(s, "types" | "slots" | "closed" | "hole" | "named")
+    matches!(s, "types" | "slots" | "closed" | "hole" | "priv" | "named")
 }
 
 pub fn tags_str(t: TagSet) -> String {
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
```

```diff
--- a/compiler/src/mir/parse.rs
+++ b/compiler/src/mir/parse.rs
@@ -803,9 +803,19 @@ impl Parser {
                     self.expect_punct("{")?;
                     let mut fields = vec![];
                     let mut named = vec![];
+                    let mut opaque = FieldSet::EMPTY;
                     while !self.eat_punct("}") {
                         if self.eat_word("hole") {
                             fields.push(None);
+                        } else if self.eat_word("priv") {
+                            let Some(i) = u32::try_from(fields.len())
+                                .ok()
+                                .filter(|&i| i < FieldSet::WORD_BITS)
+                            else {
+                                return self.err(format!("layout L{k}: `priv` past slot 15"));
+                            };
+                            opaque = opaque.with(i);
+                            fields.push(None);
                         } else if self.eat_word("named") {
                             let name = self.atom()?;
                             self.expect_punct(":")?;
@@ -835,6 +845,7 @@ impl Parser {
                             k,
                             Layout {
                                 fields,
+                                opaque,
                                 named,
                                 elements,
                                 closed,
```

```diff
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
```

```diff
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
```

and, at the end of `ctors.rs` before the test module:

```rust
/// Write a constructor's row into the module's layout `l`: `false` where
/// `l` already describes more slots than the row has, or one of them
/// otherwise.
fn describe_row(l: &mut mir::module::Layout, row: &[(Option<mir::entity::AtomId>, MType)]) -> bool {
    if l.fields.len() > row.len() {
        return false;
    }
    l.fields.resize(row.len(), None);
    row.iter().enumerate().all(|(i, &(a, claim))| match a {
        Some(name) => l.define_field(i, mir::module::FieldDef { name, claim }),
        None => l.define_opaque(i),
    })
}
```

```diff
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
```

```diff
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

- `define_opaque` refuses a slot at or past `FieldSet::WORD_BITS` (16) and the parser rejects
  `priv` there (delta 5): a `FieldSet` has 16 bits (`mir/types.rs:375-424`) and a constructor's
  row has at most 16 fields (`LAY_CAP`, spec `:101`). Without the check, `with(16)` would set
  no bit and the slot would silently read as a hole.
- `describe_row` is `make_ctor_layout`'s last twelve lines moved into a free function, so the
  "opaque onto a slot a typed site named" conflict has a unit test (delta 4). In a real build
  that order arises only through an inlined construct.
- `ctor_prefill` stops at an opaque position (spec `:317-318`); with no private id in any row
  the `let Some(f) = ... else { break }` never breaks.
- `make_ctor_layout` asks `names.is_private(n)` before `intern_atom`, so a private id's text
  is never interned in the module (spec `:315-316`).

Run: `cargo test --locked -p night-compiler --lib`, `148 passed; 0 failed`.

**Controls:**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| L1 `define_field` ignores the opaque bit | `layout_slot_rule`, `describe_row_opaque_slots`, `merge_opaque_slots` | `a named field accepted on an opaque slot` |
| L2 `define_opaque` ignores a named field | `layout_slot_rule`, `describe_row_opaque_slots`, `merge_opaque_slots` | `opaque accepted on a named slot` |
| L3 `define_opaque`: `>=` to `>` (slot 16 allowed) | `layout_slot_rule` | `opaque accepted at slot 16` (derived) |
| L4 the merge without its opaque block (the spec's "would otherwise drop them", `:311-312`) | `merge_opaque_slots` | `{  } + { priv, a: val }: Ok(...)` (derived: the merged layout prints `hole`) |
| L5 `make_ctor_layout` without the `is_private` branch | `public_name_does_not_resolve_an_opaque_slot` | `the public store is an init_field of the opaque slot` |
| L6 the printer prints `hole` for an opaque slot | `priv_roundtrips`, `public_name_does_not_resolve_an_opaque_slot` | `printed as` followed by the module text (derived) |

All six were run on the prototype and failed exactly the tests listed.

---

### Task 4: the runtime accepts an opaque entry, and no reader takes it for a name; ABI 14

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
per entry.

**Commit 1 (red):** `test: opaque entries in the layout table parser`. The cases, the
fixture, `EXPECTED = 100`, and stubs in `NightLayoutTable.h` so the cases compile:

```cpp
// STUB (red commit): no entry is opaque.
constexpr uint32_t kLayoutOpaque = 0x8000'0000;
inline bool LayoutEntryIsOpaque(uint32_t) { return false; }
inline bool LayoutRowPrefixIsNamed(const uint32_t*, size_t) { return true; }
```

`tests/runtime/layout_table_test.cpp`. In `Table::bytes`, the claim word of an opaque entry is
0 (the helper writes `0x10 + i` for every field today):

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

After `parse_rejects_order_atom_before_cells` (before Task 1's fixture block):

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
```

and, beside Task 1's fixture case:

```cpp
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

Nine `CASE(...)` lines after `CASE(parse_rejects_order_atom_before_cells),`, in the order
above. The four spec cases (`:1026-1027`) are `parse_rejects_opaque_gap`,
`parse_rejects_opaque_huge`, `parse_rejects_opaque_twice_in_row`, `parse_rejects_opaque_claim`.

`tests/fixtures/layout-wire/private-rows.inc` is the contract between this task and Task 5:
rows `[P]`, `[P, a]`, `[Q, b, c]`, `[a, Q]`, written here by hand from the wire definition and
then required of the compiler's serializer in Task 5. The spec's three rows (`:902-904`) plus
a fourth with an opaque entry after a named one (delta 9):

```
0x102, 4,
0x1, 0x80000000, 0x20, 0x0,
0x2, 0x80000000, 0x0, 0x20, 0x0, 0x0,
0x3, 0x80000001, 0x1, 0x2, 0x28, 0x0, 0x0, 0x0,
0x2, 0x0, 0x80000001, 0x20, 0x0, 0x0,
```

`wire_private_rows_collapsed_rejected` is the runtime half of the spec's D4 mutation
(`:906-908`): with one value for both private names, `[P]` becomes a prefix of the three-field
row, the recomputed bound is 40 and the table says 32.

Build and run, and the red output (measured with exactly these stubs):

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
FAIL wire_private_rows_accepted: (Parse(t, 4, &b, 3)) == nullptr (line 642)
FAIL wire_private_rows_collapsed_rejected: expected "wrong bound", got "atom id out of range" (line 653)
layout-table tests: 91 passed, 9 failed          (the script exits 1)
```

Every one of the nine is rejected today for the right reason: an entry with the top bit is an
atom id out of range. That is also why the readers are safe at the base.

**Commit 2 (the readers):** `feat: layout row readers never take an opaque entry for a name`.
The real predicates replace the stubs, and the five reader sites use them. The parser is
unchanged in this commit, so no table with an opaque entry can be installed yet.

```diff
--- a/runtime/NightLayoutTable.h
+++ b/runtime/NightLayoutTable.h
@@ -76,6 +76,20 @@ inline bool LayoutRowIsPrefix(const uint32_t* a, size_t an, const uint32_t* b,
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
+// Whether a named prefill may take a row's first n entries: none is opaque.
+inline bool LayoutRowPrefixIsNamed(const uint32_t* row, size_t n) {
+  return std::none_of(row, row + n, LayoutEntryIsOpaque);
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
@@ -7295,9 +7304,13 @@ static void FillConstructCellFinal(JSContext* cx, uint32_t cellAddr, JSObject* o
   if (nobj.slotSpan() != n || n > nobj.numFixedSlots()) {
     return;
   }
+  // A named prefill never crosses an opaque entry: the cell stays unarmed.
+  if (!js::night::LayoutRowPrefixIsNamed(row.data(), n)) {
+    return;
+  }
   for (uint32_t i = 0; i < n; i++) {
     mozilla::Maybe<js::PropertyInfo> prop =
-        nobj.lookupPure((*RtNames(cx).ids)[row[i]].get());
+        nobj.lookupPure(LayoutRowKey(cx, row[i]));
     if (prop.isNothing() || !prop->isDataProperty() || prop->slot() != i) {
       return;
     }
@@ -7334,6 +7347,10 @@ uint32_t night_runtime_new_this_init(JSContext* cx, uint32_t top,
     return 2;
   }
   const std::vector<uint32_t>& row = RtLayouts(cx).rows[k - 1];
+  // A named prefill stops before the first opaque entry: not prefilled.
+  if (!js::night::LayoutRowPrefixIsNamed(row.data(), n)) {
+    return 2;
+  }
   uint64_t out = 0;
   JS::RootedValue callee(cx, JS::Value::fromRawBits(calleeBits));
   if (!js::night::NightNewThis(cx, calleeBits, protoBits, nSlots, &out,
@@ -7569,11 +7586,11 @@ static const NightSlotTable& NightSlotTableFor(JSContext* cx, uint32_t layout) {
   }
   t.built = true;
   const std::vector<uint32_t>& atoms = RtLayouts(cx).rows[layout];
-  auto key = [cx](uint32_t atom) {
-    return (*RtNames(cx).ids)[atom].get().asRawBits();
-  };
+  // An opaque entry has no name: no (jsid, slot) pair, here or below.
   for (uint32_t i = 0; i < atoms.size(); i++) {
-    t.slots.emplace_back(key(atoms[i]), i);
+    if (!js::night::LayoutEntryIsOpaque(atoms[i])) {
+      t.slots.emplace_back(LayoutRowKey(cx, atoms[i]).asRawBits(), i);
+    }
   }
   // Extensions: (jsid, slot), with UINT32_MAX where two rows disagree.
   std::vector<std::pair<uint64_t, uint32_t>> ext;
@@ -7584,7 +7601,10 @@ static const NightSlotTable& NightSlotTableFor(JSContext* cx, uint32_t layout) {
       continue;
     }
     for (uint32_t i = uint32_t(atoms.size()); i < uint32_t(cand.size()); i++) {
-      uint64_t k = key(cand[i]);
+      if (js::night::LayoutEntryIsOpaque(cand[i])) {
+        continue;
+      }
+      uint64_t k = LayoutRowKey(cx, cand[i]).asRawBits();
       auto it = std::find_if(ext.begin(), ext.end(),
                              [k](const auto& e) { return e.first == k; });
       if (it == ext.end()) {
@@ -7765,7 +7785,7 @@ void js::night::NightAddPropCheck(JSObject* obj, JS::PropertyKey id,
   }
   uint32_t pos = UINT32_MAX;
   for (uint32_t i = 0; i < atoms.size(); i++) {
-    if ((*RtNames(cx).ids)[atoms[i]].get() == id) {
+    if (LayoutRowKey(cx, atoms[i]) == id) {
       pos = i;
       break;
     }
@@ -7783,7 +7803,7 @@ void js::night::NightAddPropCheck(JSObject* obj, JS::PropertyKey id,
       }
       for (uint32_t i = uint32_t(atoms.size()); i < uint32_t(cand.size());
            i++) {
-        if ((*RtNames(cx).ids)[cand[i]].get() == id) {
+        if (LayoutRowKey(cx, cand[i]) == id) {
           ext = i == slot;
           break;
         }
```

Against spec 6.2a (`:515-528`):

- *Named prefill may not cross one.* `night_runtime_new_this_init` returns 2 ("not prefilled",
  its existing refusal value, `:7334`) when any of the first `n` entries is opaque, before it
  allocates; `FillConstructCellFinal` leaves the cell unarmed.
- *Named slot tables skip them.* `NightSlotTableFor` adds no (jsid, slot) pair for an opaque
  entry of the own row or of an extension. The slot index is the row position, so skipping an
  entry does not shift the others.
- `LayoutRowKey` is the one accessor. It returns `JS::PropertyKey::Void()` for an opaque
  entry; the two name searches of `NightAddPropCheck` compare it with a real `id`, which is
  never void, so a private-name add does not find a position here (1b's D6 puts its own rule
  before the name search, spec `:530-532`). `NightStoreConforms` and `DefineKeepsTypes` are
  not touched (`:527-528`): they compare `row[i]` with an atom id and `atom < ids->size()`.

Run: the script reports `92 passed, 8 failed` (derived: `opaque_entry_predicates` turns green,
the eight parser cases stay red), and the full build compiles `NightRuntime.cpp`.

**Commit 3 (the parser and the ABI):** `feat: the layout table parser accepts opaque entries; ABI 14`.

```diff
--- a/runtime/NightLayoutTable.h
+++ b/runtime/NightLayoutTable.h
@@ -251,15 +265,19 @@ class NightLayoutBlock {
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
@@ -319,6 +337,7 @@ const char* NightParseLayoutTable(NightRange layout, NightRange cells,
   }
 
   uint32_t pos = 8;
+  uint32_t opaqueSeen = 0;  // distinct k so far; at most 16 * rowCount
   for (uint32_t i = 0; i < rowCount; i++) {
     uint32_t remaining = layout.len - pos;
     if (remaining < 4) {
@@ -333,8 +352,25 @@ const char* NightParseLayoutTable(NightRange layout, NightRange cells,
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
```

```diff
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

Run: `layout-table: 100 passed`, exit 0 (measured). One line of the test's output changes
with the version and is not a failure: `night: inprocess: environment descriptor is ABI v13
with 30 regions, engine expects v14 with 30` (the existing case
`inproc_header_regressions` feeds `NightAotAbiVersion - 1`).

**Controls (each run on the prototype with `scripts/test-layout-table.py`'s binary; log
`/home/user/nm-logs/1a-mutants-cpp.log`):**

| Mutant | Failed cases | First diagnostic |
|---|---|---|
| P1 no order check | `parse_rejects_opaque_gap`, `parse_rejects_opaque_huge` | `expected "opaque index out of order", got accepted` |
| P2 `opaqueSeen` never grows | `parse_accepts_opaque_rows`, `parse_rejects_opaque_twice_in_row`, `wire_private_rows_accepted` | `(Parse(t, 4, &b, 3)) == nullptr` |
| P3 no repeat check | `parse_rejects_opaque_twice_in_row` | `expected "opaque entry twice in a row", got accepted` |
| P4 no claim check | `parse_rejects_opaque_claim` | `expected "opaque entry has a claim", got accepted` |
| P5 the claim check reads the row's first claim word | `parse_accepts_opaque_rows`, `parse_rejects_opaque_claim` | `(Parse(t, 4, &b, 3)) == nullptr` |
| P6 an opaque entry is still compared with the atom count | 8 cases | `got "atom id out of range"` |
| P7 `LayoutRowPrefixIsNamed` looks at `n - 1` entries | `opaque_entry_predicates` | `!LayoutRowPrefixIsNamed(row, 2)` |
| P8 `LayoutEntryIsOpaque` is `entry == kLayoutOpaque` | 6 cases | `LayoutEntryIsOpaque(0xFFFF'FFFF)` |
| P9 the repeat check looks only at the previous entry | `parse_rejects_opaque_twice_in_row` | `expected "opaque entry twice in a row", got accepted` |

No mutant of the five `NightRuntime.cpp` sites can be killed in this PR ("What 1a cannot
test").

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
    let (words, atoms) = wire_of(names, &rows);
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
    let key = crate::ids::LayoutKey::new(0);
    let mut env = crate::wasm::EnvLayout {
        layout_ctors: vec![key],
        ..Default::default()
    };
    env.likely_class_layouts.insert(key, vec![p]);
    env.layout_field_types_tx.insert(
        key.stamp(),
        [(p, Claim::of_prims(crate::opsem::PRIM_INT32))]
            .into_iter()
            .collect(),
    );
    crate::wasm::serialize_layout_table(&env, &mut AtomTable::new(names));
}
```

Run and the red output (measured, `/home/user/nm-logs/1a-red-task5.log`): the serializer hands
the private id to `AtomTable::intern`, and Task 2's assertion fires.

```sh
cargo test --locked -p night-compiler --lib -- private_ids_on_the_wire private_id_with_a_claim; echo "exit $?"
```

```
---- wasm::translate::tests::private_id_with_a_claim_is_refused_on_the_wire stdout ----
a private name is never an atom
note: panic did not contain expected string
      panic message: "a private name is never an atom"
---- wasm::translate::tests::private_ids_on_the_wire stdout ----
a private name is never an atom
test result: FAILED. 0 passed; 2 failed          (exit 101)
```

(The two failure blocks are measured; the totals line is what this filter gives.)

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
@@ -191,25 +195,29 @@ pub fn serialize_layout_table(env: &EnvLayout, atoms: &mut translate::AtomTable)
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
         // from this at install.
-        let max_len = env
+        let rows = env
             .layout_ctors
             .iter()
-            .filter(|&&e| {
-                let ef = &env.likely_class_layouts[&e];
-                ef.len() >= fields.len() && ef[..fields.len()] == fields[..]
-            })
-            .map(|&e| env.likely_class_layouts[&e].len())
-            .max()
-            .unwrap_or(fields.len());
+            .map(|e| &env.likely_class_layouts[e]);
+        let max_len = mir::stamp::ext_len(rows, fields);
         let bound = translate::FIXED_SLOTS_BASE + 8 * u32::try_from(max_len).unwrap();
         out.extend_from_slice(&bound.to_le_bytes());
         // Each field's predicted type (`Claim` bits, 0 = none): what the
@@ -220,6 +228,10 @@ pub fn serialize_layout_table(env: &EnvLayout, atoms: &mut translate::AtomTable)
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
```

(The `let rows = ...; let max_len = mir::stamp::ext_len(rows, fields);` lines of the second
hunk are Task 1's and are already there.)

`k` is per `NameId` in first-use order within the blob (spec `:360-361`). The bound is
computed over `NameId` rows by `ext_len`, the runtime recomputes it over wire values, and the
two agree because distinct ids have distinct values (D4): `private_ids_on_the_wire` compares
the serializer's output with `private-rows.inc`, which Task 4's `wire_private_rows_accepted`
feeds to the parser. The claim assertion does not own the suppression (Task 6's
`emit_class_rows` does); it stops a table the parser would reject from being written
(delta 7). `assert!(id < LAYOUT_OPAQUE)` is the spec's "an atom id ... must be
`< 0x8000_0000`" (`:359`).

Run: the same command, `2 passed`; lib total `150 passed`.

**Controls:**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| W1 one shared value for all private ids (`k & 0`): the spec's mutation (`:906-908`) | `private_ids_on_the_wire` | `entries [[80000000], [80000000, 0], [80000000, 1, 2], [0, 80000000]]` then `[P] is not a prefix of exactly [P, a] on the wire` (derived); the same table fed to the parser is `wire_private_rows_collapsed_rejected`: `wrong bound` |
| W2 no private branch | both | `a private name is never an atom` |
| W3 no claim assertion | `private_id_with_a_claim_is_refused_on_the_wire` | `test did not panic as expected` |

---

### Task 6: no claim on an opaque entry; the snapshot tool never stamps a private row

**Files:** `compiler/src/facts.rs`, `compiler/src/likelier/emit.rs`, `nightmonkey/src/main.rs`.

**Commit 1 (red; it also moves the tool's row matching into `StampRows`):**
`test: an opaque entry claims nothing and is never stamped by the snapshot tool`. Its
production content is the green diff below **without** the two `is_private` tests:

| Where | In the red commit |
|---|---|
| `emit_class_rows` | without the second `.map(...)` (and without `ClassFieldFacts::opaque`) |
| `StampRows::new` | every row's names, private or not: `Some(fields.iter().map(...).collect())` |

So in the red commit the tool matches rows through `StampRows` exactly as it matches them
inline today. The moved logic is characterized by the six named-row expectations of the new
test (unique by name, the constructor's own row, a row extending the constructor's, a shared
list with and without a constructor, a list that is no row), which must be green in the red
commit, and by the snapshot round trip in Verification.

`compiler/src/likelier/emit.rs`, a new test module (spec `:901`: "every claim of an opaque
entry is none"):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::opsem::PRIM_INT32;
    use crate::source::Source;

    /// The claims of one emitted field.
    fn claims(f: &ClassFieldFacts) -> (Prims, Option<ValueRange>, Claim, Prims) {
        (f.prims, f.range, f.types, f.typed_prims)
    }

    /// An opaque entry is emitted with no claim at any level, whatever the
    /// row holds for it; the named entry beside it keeps its claims.
    #[test]
    fn opaque_entry_claims_nothing() {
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
        let sv = Solver::new(&source, &gn, &opts, names);
        let range = Some(ValueRange::new(0, 9));
        let mut plan = LayoutPlan::default();
        plan.rows.insert(
            0,
            LayoutRowFacts {
                names: vec![p, a],
                masks: vec![PRIM_INT32, PRIM_INT32],
                ranges: vec![range, range],
            },
        );
        let mut facts = LikelyFacts::default();
        sv.emit_class_rows(&mut facts, &plan, &HashSet::default());
        let got = &facts.classes[&LayoutKey::new(0)].fields;
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].name, got[1].name), (p, a));
        assert_eq!(
            claims(&got[0]),
            (Prims::EMPTY, None, Claim::NONE, Prims::EMPTY),
            "the opaque entry"
        );
        assert_eq!(
            claims(&got[1]),
            (PRIM_INT32, range, Claim::NONE, PRIM_INT32),
            "the named entry"
        );
    }
}
```

`nightmonkey/src/main.rs`, a new test module (spec `:1007-1008`, `:1068-1070`: "a heap object
with a public property spelled like a private id's dump text gets no stamp from either
matching route"; "in PR 1a with synthetic rows"):

```rust
#[cfg(test)]
mod tests {
    use super::StampRows;
    use night_compiler::ids::Names;

    fn chars(names: &[&str]) -> Vec<Vec<u16>> {
        names.iter().map(|n| n.encode_utf16().collect()).collect()
    }

    /// A row with a private id is in neither stamping route: not for an
    /// object whose public property names spell its dump text, and not
    /// through its constructor's prototype. Named rows are matched as
    /// before.
    #[test]
    fn private_rows_are_never_stamped() {
        let mut names = Names::default();
        let [a, b] = ["a", "b"].map(|n| names.intern_str(n));
        let p = names.intern_private(7, 2);
        let text = names.lossy(p);
        assert_eq!(text, "#7.2");
        // 0: [P, a]   1: [a]   2: [a, b]   3: [b]   4: [b]
        let table = [vec![p, a], vec![a], vec![a, b], vec![b], vec![b]];
        let rows = StampRows::new(&names, table.iter());
        let spelled = chars(&[&text, "a"]);
        let got = [
            // The private row, by name and by constructor.
            rows.pick(None, &spelled),
            rows.pick(Some(0), &spelled),
            rows.pick(Some(0), &chars(&["a"])),
            // Named rows: unique by name, the constructor's own row, a row
            // extending the constructor's, a shared list with and without
            // a constructor, and a list that is no row.
            rows.pick(None, &chars(&["a"])),
            rows.pick(Some(1), &chars(&["a"])),
            rows.pick(Some(1), &chars(&["a", "b"])),
            rows.pick(Some(4), &chars(&["b"])),
            rows.pick(None, &chars(&["b"])),
            rows.pick(Some(1), &spelled),
        ];
        let want = [
            None,
            None,
            None,
            Some(1),
            Some(1),
            Some(2),
            Some(4),
            None,
            None,
        ];
        assert_eq!(got, want);
    }
}
```

Run and the red output. `--no-fail-fast` matters: without it cargo stops after the first
failing test binary and the tool's test does not run.

```sh
cargo test --locked --no-fail-fast -p night-compiler -p nightmonkey --lib --bins -- opaque_entry_claims private_rows_are_never; echo "exit $?"
```

```
---- likelier::emit::tests::opaque_entry_claims_nothing stdout ----
assertion `left == right` failed: the opaque entry
  left: ({int32}, Some(ValueRange { lo: 0, hi: 9 }), none, {int32})
 right: ({}, None, none, {})
---- tests::private_rows_are_never_stamped stdout ----
assertion `left == right` failed
  left: [Some(0), Some(0), None, Some(1), Some(1), Some(2), Some(4), None, None]
 right: [None, None, None, Some(1), Some(1), Some(2), Some(4), None, None]
(exit 101)
```

The first block is measured (`/home/user/nm-logs/1a-red-task6.log`); the second is derived
from the test's table (the mutant T1 below was run and fails this test). In it the last six
entries already agree: that is the characterization of the move.

**Commit 2 (green):** `feat: no claim on an opaque entry; the snapshot tool skips private rows`.

```diff
--- a/compiler/src/facts.rs
+++ b/compiler/src/facts.rs
@@ -179,6 +179,19 @@ pub struct ClassFieldFacts {
     pub typed_prims: Prims,
 }
 
+impl ClassFieldFacts {
+    /// The facts of an opaque entry (a private id): its name and no claim.
+    pub fn opaque(name: NameId) -> ClassFieldFacts {
+        ClassFieldFacts {
+            name,
+            prims: Prims::EMPTY,
+            range: None,
+            types: Claim::NONE,
+            typed_prims: Prims::EMPTY,
+        }
+    }
+}
+
 /// The predicted instance layout of one class, keyed in
 /// [`LikelyFacts::classes`] by its [`LayoutKey`] -- which is what
 /// `ctor_stamps`, `this_layouts` and `deleg_restamps` point at, not the
```

```diff
--- a/compiler/src/likelier/emit.rs
+++ b/compiler/src/likelier/emit.rs
@@ -2927,6 +2927,16 @@ impl Solver<'_> {
                         .and_then(|t| t.get(i).copied())
                         .unwrap_or_else(|| prims.get(i).copied().unwrap_or(Prims::EMPTY)),
                 })
+                // An opaque entry is occupancy only: no type, numeric or
+                // range claim at any level, whatever the row and the class
+                // view hold for its id.
+                .map(|f| {
+                    if self.names.is_private(f.name) {
+                        ClassFieldFacts::opaque(f.name)
+                    } else {
+                        f
+                    }
+                })
                 .collect();
             facts
                 .classes
```

```diff
--- a/nightmonkey/src/main.rs
+++ b/nightmonkey/src/main.rs
@@ -400,41 +400,25 @@ fn main() -> Result<()> {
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
             .layout_ctors
             .iter()
             .map(|key| {
-                let fields = &env.likely_class_layouts[key];
-                env.layout_ctors
+                let rows = env
+                    .layout_ctors
                     .iter()
-                    .map(|e| &env.likely_class_layouts[e])
-                    .filter(|ef| ef.len() >= fields.len() && ef[..fields.len()] == fields[..])
-                    .map(Vec::len)
-                    .max()
-                    .unwrap_or(fields.len())
+                    .map(|e| &env.likely_class_layouts[e]);
+                night_compiler::wasm::stamp::ext_len(rows, &env.likely_class_layouts[key])
             })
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
@@ -499,31 +483,8 @@ fn main() -> Result<()> {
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
@@ -798,6 +759,67 @@ fn main() -> Result<()> {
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

(In the first `main.rs` hunk the `ext_len` lines are Task 1's and are already there.)

Notes:

- The suppression is one `.map` after the place that builds every `ClassFieldFacts`
  (spec `:118-123`: "each of the four is forced to none there for a private id, not only by
  writing a zero claim word"). The test covers `prims`, `range` and `typed_prims` with a
  nonzero input; `types` comes from the class view, which the hand-built solver does not
  populate, so it is `Claim::NONE` on both entries and its suppression rests on
  `ClassFieldFacts::opaque` setting all four at once (stated, not hidden).
- `StampRows::pick` is the tool's former `match by_proto { ... }`, unchanged for named rows.
  For a row with a private id: it is not in `row_of` (the by-name route), and a prototype
  whose constructor's row is private gives no stamp at all, including for an object that
  happens to have a named row's property list (delta 8; the conservative reading of "excludes
  every row that has a private id from both routes", spec `:740`).
- The tool's remaining `chars.starts_with(base)` compares property-name text of two named
  rows; it is not one of the relation's consumers over `NameId` rows and stays.

Run: both tests pass; lib total `151 passed`, `nightmonkey`'s `src/main.rs` line `1 passed`
(base 0).

**Controls:**

| Mutant | Failed tests | First diagnostic |
|---|---|---|
| C1 no suppression | `opaque_entry_claims_nothing` | the measured block above |
| T1 `StampRows::new` keeps private rows | `private_rows_are_never_stamped` | the derived block above |

**Reported, not changed (1b):** the group and region tables that `emit_class_rows` copies
from the plan (`group_tables`, `emit.rs:2935-2939`) and the typed-read union above the row
loop are built from `row.masks` per position, before the suppression. With no private id in
any row they hold nothing for one. 1b, which makes the first such row, must check that no
group table carries a mask for an opaque position (open question 3).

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
`wasm_jit_runner` 3. With this PR (measured on the prototype): lib **`151 passed; 0 failed`**
(2 + 2 + 5 + 2 + 1 new tests by task 1, 2, 3, 5, 6), `nightmonkey` main **`1 passed`**, every
other line as at the base. `cargo fmt --check` and clippy exit 0 on the prototype.

**Build:**

```sh
cmake -S . -B "$B" -DSPIDERMONKEY_DIST="$R/spidermonkey" -DNIGHT_TOOLCHAIN_ROOT="$R/toolchain/clang" \
  -DNIGHT_SYSROOT="$R/toolchain/sysroot-wasm32-wasi" -DNIGHT_TEST_HOOKS=ON > "$L/configure.log" 2>&1; echo "exit $?"
cmake --build "$B" -j4 > "$L/build.log" 2>&1; echo "exit $?"; test -x "$B/bin/inproc-shell.sh"; echo "exit $?"
cmp "$B/bin/js" "$BASE/bin/js"; echo "exit $?"     # 1: expected to differ (runtime and ABI word); not a gate
```

**Layout-table cases, build-level tests, scripts:**

```sh
python3 scripts/test-layout-table.py "$B" > "$L/layout.log" 2>&1; echo "exit $?"; tail -n1 "$L/layout.log"
python3 scripts/test-build-level.py "$B" > "$L/build-level.log" 2>&1; echo "exit $?"; tail -n1 "$L/build-level.log"
python3 -m unittest discover -s scripts/tests -v > "$L/scripts.log" 2>&1; echo "exit $?"; tail -4 "$L/scripts.log"
scripts/check-engine-release.sh; echo "exit $?"
```

Measured on the prototype: `layout-table: 100 passed` (base 90; exit 0); `build-level tests:
ok: ran 18 of 18, 0 skipped, 0 failed` (exit 0); discovery `Ran 234 tests`, `FAILED
(failures=22, skipped=10)` (the base's line here, see "Environment trap"; on a machine with
`rm`, 0 failures); `check-engine-release.sh` exit 0 (the hosted step's text is unchanged; only
the count inside `test-layout-table.py` moves).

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
The pref-off manifest is 1b's (`:1171-1195`); for 1a the corpus is every night test, with the
before dump from `$BASE` and the after dump from `$B`, each pair through T's strict mode:

```sh
F="$L/facts"; mkdir -p "$F"; n=0; ok=0; differ=0; nodump=0
for t in tests/jit-test/night/*.js; do
  n=$((n + 1)); b=$(basename "$t" .js)
  NIGHT_OPTIONS="--dump-facts $F/$b.old" "$BASE/bin/inproc-shell.sh" "$PWD/$t" > /dev/null 2>&1
  NIGHT_OPTIONS="--dump-facts $F/$b.new" "$B/bin/inproc-shell.sh" "$PWD/$t" > /dev/null 2>&1
  if [ ! -s "$F/$b.old" ] || [ ! -s "$F/$b.new" ]; then nodump=$((nodump + 1)); echo "NODUMP $b"; continue; fi
  if python3 tools/diff-facts.py "$F/$b.old" "$F/$b.new" --fail-on-diff > "$F/$b.diff" 2>&1; then ok=$((ok + 1))
  else differ=$((differ + 1)); echo "DIFFER $b: $(grep -m1 FAIL "$F/$b.diff")"; fi
done
echo "facts pairs: $n programs, $ok equal, $differ differ, $nodump without a dump"
[ "$differ" = 0 ] && [ "$nodump" = 0 ] && [ "$ok" = "$n" ]; echo "exit $?"
```

Measured on the prototype: `facts pairs: 148 programs, 148 equal, 0 differ, 0 without a dump`.
The directives of the tests (a `setpref`, for example) are not passed: the dumps are of the
pref-off compilation of each file, which is the same input on both sides. What it would print
if the claim were false: a `DIFFER` line with the table and its counts and `exit 1`; shown
once at execution by appending a character to one value of one `.new` file and re-running
`diff-facts.py` on that pair (measured: `diff-facts: FAIL: apply_sites: only-old 0, only-new
0, conflict 1`, exit 1). A missing dump is an error, not a pass. This gate covers the facts,
not the emitted code; the code is covered by the night tests and jit-tests in both lanes.

**ABI 14 in both installs** (spec `:512-513`). The in-process lane is every night test above
(`NightInproc.cpp` refuses a descriptor of another version). The snapshot flow:

```sh
WASMTIME="$W" scripts/snapshot-roundtrip.sh "$B" > "$L/roundtrip.log" 2>&1; echo "exit $?"; tail -n1 "$L/roundtrip.log"
"$B/bin/nightmonkey" --shell "$B/bin/js" "$PWD/tests/fixtures/snapshot-roundtrip/main.js" -o "$B/program-aot.wasm"; echo "exit $?"
"$W" run "$B/program-aot.wasm"; echo "exit $?"
```

Measured on the prototype: `snapshot round-trip passed: .../tests/fixtures/snapshot-roundtrip/main.js`,
exit 0; the tool and the run exit 0 and the run prints `night-tier: true` and the program's
lines (`box 13`, `box2 23` among them: the fixture's class with private fields, pref off, so
its row has no private entry). The round trip also runs the tool's stamping loop through
`StampRows` on named rows. `wasmtime` here is 45.0.0.

**jit-tests** (`JIT_SUBSET`, `engine-release.yml:66`; both lanes):

```sh
scripts/run-jit-tests.sh "$R/testsrc" "$B" -- warp/ baseline/ sunspider/ > "$L/jit-aot.log" 2>&1; echo "exit $?"
NIGHT_INPROCESS_OFF=1 scripts/run-jit-tests.sh "$R/testsrc" "$B" -- warp/ baseline/ sunspider/ > "$L/jit-interp.log" 2>&1; echo "exit $?"
```

Measured on the prototype: AOT lane `Passed: 379`, `Failed: 0`, `PASSED ALL`, exit 0;
interpreter lane `Passed: 381`, `Failed: 0`, `PASSED ALL`, exit 0 (logs
`/home/user/nm-logs/1a-jit-aot.log`, `1a-jit-interp.log`; the two lanes select slightly
different sets, as at the base). Record for each: the build path, the executed and passed totals from the
log, and the exit status.

**Where each check runs**

| Check | Local | Hosted |
|---|---|---|
| Rust tests (Tasks 1, 2, 3, 5, 6) | `cargo test --workspace` | `ci.yml` Rust jobs |
| layout-table cases (Tasks 1, 4), exactly 100 | `test-layout-table.py "$B"` | `engine-release.yml` "Layout table unit tests" |
| named rows behave as before | night tests, jit-tests, both lanes | `ci-suite.sh local`, the tier steps |
| facts unchanged | the loop above | **not in CI** (needs the base build); recorded in the PR |
| ABI 14, snapshot flow | `snapshot-roundtrip.sh` | the snapshot round-trip step |
| the readers on an opaque entry | **nowhere in 1a** ("What 1a cannot test") | 1b |

## Estimates

Prototype, `git diff --numstat 16e0ccc` split at each file's test module (lines added;
"removed" is production lines deleted):

| Task | Production added | of which code (no comments, no blank lines) | Production removed | Test added |
|---|---|---|---|---|
| 1 prefix relation | 34 | 20 | 30 | 174 |
| 2 private ids | 31 | 18 | 0 | 68 |
| 3 `Layout.opaque` | 105 | 79 | 37 | 237 |
| 4 runtime | 72 | 49 | 16 | 111 |
| 5 wire, compiler | 27 | 19 | 5 | 95 |
| 6 claims, tool | 96 | 72 | 43 | 107 |
| **Total** | **365** | **257** | **131** | **792** |

(Per-task code counts are apportioned from per-file counts and are approximate to a few lines;
the totals are exact. Fixture lines, 23, are in the test column.)

Against the spec's 170-210 (`:1237`):

| | vs 170 | vs 210 |
|---|---|---|
| 257 (code lines added) | 1.5x | 1.2x |
| 365 (all lines added) | 2.1x | 1.7x |
| 234 (net: added minus removed) | 1.4x | 1.1x |

**One of the six readings is past org.md's 2x line** (all added lines against the low end of
the estimate). Planned (spec): 170-210. Actual: 365 added, 257 of them code, 131 removed.
Where the difference is:

| Part | Lines added | Why |
|---|---|---|
| comments and blank lines | 108 | each new function, the wire comment and the parser's check list say what the rule is |
| moved, not new: the tool's row matching into `StampRows` (about 45), `make_ctor_layout`'s loop into `describe_row` (about 12) | about 57 | so that the tool's exclusion and the writer's conflict have unit tests (spec `:1007-1010`, `:1068-1070`); org.md counts mechanical moves as free |
| `ext_len`, `is_prefix_key` | 17 | delta 1; they remove 30 lines at the callers |
| the parser's three rules | 25 | the trust boundary; the spec counted them in "the parser's opaque rules" |

Without the comment lines and the moved lines the new logic is about 200 lines. Nothing here
is a knob or a path for a caller that does not exist, except that the whole PR is by design a
representation with no producer (the spec's slicing, `:1245-1251`). What could be cut if the
user wants it smaller: `FillConstructCellFinal`'s check (4 lines, open choice 2), `ext_len` /
`is_prefix_key` in favour of four calls to `row_is_prefix` (saves about 5 net lines and loses
the consumers test, open choice 1).

Test lines are 792 against 365 production lines (2.2 to 1). The surface they pin: two
namespaces of ids, a three-way slot rule through three writers, a wire form with three
rejection rules at a trust boundary, and two exclusions. 23 new tests (12 Rust, 1 in the tool,
10 C++), each named in a task with the mutant it kills.

Six tasks, as the spec has it. Commits: 2 + 2 + 2 + 3 + 2 + 2 = 13.

## Spec deltas (found by reading `16e0ccc` and by the prototype; none is silently adopted)

1. **`ext_len` and `is_prefix_key` beside `row_is_prefix`.** The spec says one function
   replaces four inline comparisons (`:366-372`). Three of the sites are the same expression
   (filter by prefix, longest length), so they call one `ext_len`; the fourth's extra
   conditions (`:371-372`: "non-empty, strictly shorter"; "a different row" stays at the call)
   are `is_prefix_key`. The spec's own test needs the consumers callable on a hand-built table
   (`:972-974`).
2. **`is_private` has no storage of its own.** D2 names a side map and `is_private`
   (`:111-113`); the map answers `(scope, slot) -> id`, not `id -> private?`. The plan derives
   it from `by_val` not holding the id (`:113-114`).
3. **`#[derive(Default)]` on `EnvLayout`**, so the wire tests can serialize hand-built rows.
   One line of production code for a test's sake.
4. **`describe_row`** (a free function in `ctors.rs`) so that writer 1's conflict is unit
   tested; writer 2 (the typed site) has no build-level test in 1a because only a producer can
   put a private id where a typed site is (`:1009-1010` asks for "each of the three writers").
5. **`define_opaque` refuses slot 16 and up; `priv` past slot 15 is a parse error.** Not in the
   spec; a `FieldSet` has 16 bits.
6. **The reader rules are tested as two pure predicates, not through the engine.** The task
   brief says 1a's tests are "Rust unit tests on hand-built ids plus C++/runtime tests for the
   parser and readers"; the readers' call sites cannot run on an opaque entry before 1b
   ("What 1a cannot test"). `LayoutRowPrefixIsNamed` is the "stops before the first opaque
   entry" rule of `:522-523` as a function.
7. **The serializer asserts "claim 0 for an opaque entry"** instead of writing 0 regardless.
   The owner of the suppression is `emit_class_rows` (`:118-123`); a second place that zeroes
   would hide a bug in the first.
8. **A prototype whose constructor's row is private gives no stamp at all** in the tool, even
   when the object has the property list of some named row. `:740` says the row is excluded
   "from both routes"; whether the object may then fall through to the by-name route is not
   said. The plan takes the reading that stamps less.
9. **A fourth row, `[a, Q]`, in the wire test**, beside the spec's `[P]`, `[P, a]`,
   `[Q, b, c]` (`:902-904`), so an opaque entry after a named one, and the second use of `Q`
   (no new `k`), are on the wire. The spec's D4 mutation still fails for the stated reason.
   The compiler-to-parser agreement ("the parser's recomputation accepts the table", `:906`)
   is a checked-in fixture that the Rust test compares with the serializer's output and the
   C++ test parses; there is no single process that runs both.
10. **Two prefix comparisons over `NameId` rows are left as they are**:
    `compiler/src/likelier/emit.rs:812` and `:1048`. The spec lists four sites; D5's table row
    says "all three compiler consumers" (`:61`) and 6.1 says four (`:368`). These two are in
    the row builder, which 1b changes.
11. **Three reason strings** are this plan's wording (`opaque index out of order`,
    `opaque entry twice in a row`, `opaque entry has a claim`). "Gap in `k`" and "huge `k`"
    (`:1026`) are one rule and one reason.
12. **`LayoutRowKey` returns a `JS::PropertyKey` by value** (void for an opaque entry), not a
    handle as `AtomIdChecked` does; a void key has no rooted storage to point at.
13. **Task 1 has no red commit** (a refactor), and Tasks 3 and 6 put a behaviour-preserving
    move in their red commit with the feature stubbed off. Each says what characterizes the
    move.
14. **`AGENTS.md` links no gates document**, so there is no hosted-CI budget text to follow;
    the plan dispatches nothing.
15. **Size**: 365 added (257 code) against 170-210; see Estimates.
16. **The spec's line numbers have drifted** by a few lines since T merged (`:7385` for
    `night_runtime_new_this_init`, now `:7321`, and similar). The Pieces table has the current
    ones.

## Open choices for the user

1. **Keep `ext_len` / `is_prefix_key`** (delta 1), or only `row_is_prefix` with the three
   bound computations left as three copies of the surrounding expression? The plan keeps them:
   the copies are how the tool's bound could drift from the serializer's.
2. **Keep `FillConstructCellFinal`'s check**, which its one caller makes unreachable? The plan
   keeps it (the spec names the function; four lines).
3. **`StampCtorIn.ext_bound` is dead** (written, never read). Remove it in a separate
   mechanical PR, or leave it? Not touched here. If it is meant to be read by something that
   was never written, that is a bug to file.
4. **Step 0's number** (above): slice 1 is at about 1.8x to 2.1x of a public class by the
   spec's formula. This answers the first half of the spec's open question 1 (`:1373-1374`);
   the decision on slices 2 and 3 is the user's and should precede 1b's plan.

## Open questions for 1b's plan (not for this PR)

1. The three engine-side fixtures listed under "What 1a cannot test".
2. `likelier/emit.rs:812` and `:1048` onto `row_is_prefix` (delta 10).
3. Group and region tables: no mask for an opaque position (Task 6, last paragraph).

## Review log

(empty: revision 1)
