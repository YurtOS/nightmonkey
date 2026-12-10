# PR T: test infrastructure for private-name constructor layouts — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-t` (branch `pr-t`).

Revision 5 (after plan review rounds 1 to 4; round 4: one APPROVED with nits, two CHANGES
REQUIRED; see the review log at the end), with the round-5 wording nits folded in.

**Goal:** The instruments PR 1a and 1b need to prove their claims, each shown able to fail,
and no change of behaviour for any program:

1. a `restamp` in the MIR dump prints its table entry, and the parser reads it back;
2. three test-only shell globals (`nightClassWord`, `nightTestStamp`, `nightTestLane`) that
   exist **only** in the test lane's shell (`js-inproc`) of a build configured with
   `-DNIGHT_TEST_HOOKS=ON`, and there only when the shell is not making a snapshot; never in
   `js`, and no hook globals in an image, whichever shell made it;
3. the night-test runner tells every shell run which lane it is in, and stops before the
   first test when the shell has no hooks;
4. `tools/census-check.py`, which joins the static and run-time census lines and fails closed;
5. `tools/diff-facts.py --fail-on-diff`.

**Spec:** `docs/superpowers/specs/2026-12-08-private-name-ctor-layouts-design.md`: section 8
"class-word probe" and "both functions exist only in the test lane's shell" (`:780-812`),
"it must not skip silently" (`:813-819`), the census instruments and the checker's three
rules (`:820-862`), how the checker is shown failing (`:881-893`), the restamp dump test
(`:1012-1018`), "Facts-diff gate, made able to fail" (`:1164-1169`); the T row of section 9
(`:1236`: 6 tasks, 60-85 production lines; tooling not counted, `:1266-1267`). Issue:
YurtOS/nightmonkey#53. Stack: 3/5 (H #84 and K #85 merged; then T, 1a, 1b).

**Base:** `origin/yurt` at `0172c25`. Every `file:line` below was read in that tree.

**Tech stack:** Rust (`compiler/src/mir/{print,parse}.rs`), C++ (`shell/nightshell.cpp`, one
read-only accessor in `runtime/NightRuntime.cpp`), CMake, bash and Python tooling, one
workflow file. No ABI change, no wire change, no change to the compiler's output or to any
runtime path a program reaches.

**Everything below was prototyped** in a scratch copy of `0172c25` (never in this worktree)
and the numbers quoted are measured there unless a line says "derived" or "not measured".
The code blocks are that prototype; the executing agent re-creates them test-first and
re-measures every predicted output.

## Scope

- The five pieces above, their tests and fixtures.
- The build examples in `AGENTS.md` and `README.md`, the hosted configure line and its pinned
  copy, one hosted step.
- `scripts/run-aot-differential.sh`: the smoke run leaves out tests that need the lane marker.

## Non-goals (do not plan or build any of this here)

- No private-name behaviour: no scanner, layout, wire or runtime behaviour change (1a, 1b).
- No fixture that asserts 1b's behaviour: no `class R { #x ... }` demonstration (delta 7), no
  probe assertion about private rows, no pref-off facts gate or manifest (1b).
- No new census counter, no change to what the census prints (spec `:828-829`).
- No validation added to `night_runtime_ctor_stamp` / `_restamp`: their callers are compiled
  code. The hook validates what a script passes (Task 2) and is kept out of production
  builds (spec `:786-794`, user decision, round 7).
- No hook in `js`, under any option; no in-process shell is shipped.

## Global constraints

- **The hooks never land without their gate.** The `#ifdef`, the target-scoped definition,
  the snapshot guard, the argument validation and the scope tests are one task (Task 2) and
  land in consecutive commits; no commit has the functions outside the `#ifdef`.
- **Red test first.** Each task commits its failing tests, runs them, records the output,
  then commits the change. Two kinds of red are kept apart in every task:
  - *feature absent*: the test fails because the script, flag or text does not exist yet;
  - *controls*: the finished check is run against a wrong implementation (a mutant) or a
    rejecting input and must report the failure for the stated reason.
  Only the second shows that a check can fail for the right reason.
- **Mutants are re-run at execution and reported per sample**: for each mutant, the tests
  that failed and the first diagnostic. The tables below hold the prototype's results in
  that form.
- **Scratch edits never reach a commit.** A mutant or control is applied to one file, built,
  run, and undone with `git checkout -- <file>` before anything else is done. Before every
  commit, `git status --porcelain` and `git diff --stat` are read and show only the task's
  files.
- **One owner each** (table below).
- **No behaviour change.** `js` is byte-identical before and after (measured, Task 2).
- **Hosted CI budget:** follow the repository's gates documentation linked from `AGENTS.md`
  if it caps hand-dispatched runs; review on the committed, unpushed head; push once.
- **Environment trap (this session's machine).** An `rm` guard is first on `PATH`
  (`rm: command not found`, status 127). At `0172c25`, `python3 -m unittest discover -s
  scripts/tests` therefore reports `Ran 199 tests ... FAILED (failures=22, skipped=2)`, all
  22 in `test_snapshot_roundtrip.py`. That is the base's result here, not T's; hosted CI has
  `rm`. Do not work around the guard; compare T's totals with this base (below).

## Pieces (checked against `0172c25`)

| # | Piece | Where it goes | What is there today |
|---|---|---|---|
| 1 | restamp entry in the dump | `compiler/src/mir/print.rs:674` (`Restamp(i) => i.to_string()`), `compiler/src/mir/parse.rs:1319` (`Restamp(_) => Restamp(self.int()?)`), the `Parser` struct (`parse.rs:246-250`) | only the index is printed and read; the entry lives in `Module::restamps: Vec<[u32; 7]>` (`mir/module.rs:148-151`), built by `restamp_args` (`wasm/mir/stamp.rs:175-190`): `[target unbiased, n fields, kept bits, four prefixes as id + 1, 0 for none]` |
| 2 | option | `CMakeLists.txt:27-34` (options), `:362` (`night_shell(js)`), `:364-375` (the `js-inproc` block, `night_shell(js-inproc ...)` at `:371`) | two shells from one source; one `night_runtime` library for both (`:262`, `:354`); no per-target definition |
| 3 | hooks | `shell/nightshell.cpp:110-119` (`NightTierEnabled`, `DefineGlobals`), registered at `:169`; `enableNightSnapshot` (`:46`, set at `:89` in `OptionsParsed`) | `DefineGlobals` is unconditional and defines one global |
| 4 | stamp helpers the hook calls | `runtime/NightRuntimeLeaf.h:55-68`, `runtime/NightRuntime.cpp:5638`, `:5663`; new word built by `NightClosedIfExact` (`:5625-5634`) as `(layoutId + 1) \| (w0 & keepBits & ~CLOSED)` | exported leaf helpers; they do not check `layoutId`, `keepBits` or the prefixes |
| 5 | installed rows | `NightLayoutTable::rows` (`runtime/NightRuntime.cpp:262-272`), reached by the file-static `RtLayouts(cx)` (`:8120`); fewer than `0x7FFF` rows (`runtime/NightLayoutTable.h:258`, `:308-310`), each of at most 16 fields (`:259`, `:328-329`); `LayoutRowIsPrefix` (`:74-77`). What compiled code passes: `nFields` is the target row's field count (`compiler/src/wasm/mir/build/ctors.rs:18-22`, `si.fields.len()`), the prefixes are the rows that are proper nonempty prefixes of the target (`wasm/mod.rs:1307-1316`, `wasm/mir/stamp.rs:175-190`) | no accessor outside `NightRuntime.cpp` |
| 6 | lane marker, presence check | `scripts/run-night-tests.sh:38` (before `fail=0`); the two shell runs at `:64` and `:67`; the lane test at `:66`; `scripts/inproc-shell.sh.in:52-54` picks `--night-inprocess` from the same variable | the runner passes nothing about the lane |
| 7 | differential smoke | `scripts/run-aot-differential.sh:59-78` builds the corpus from every `tests/jit-test/**.js`; `scripts/aot-differential.py:123-132` runs each in both lanes with no directive and no marker; equal results are `same` (`:175-183`) | |
| 8 | census lines | static `night: mir exit <id> sid#<s> pc <p> <what>` (`compiler/src/wasm/mir/lower/exits.rs:104-115`), `night: mir block <id> sid#<s> <block> <ops>` (`lower/flow.rs:66-85`); run time (`runtime/NightRuntime.cpp:4963-4980`): `night: census sites N` where N is the size of the primary map, one `night: census kind K id I n N` per entry of that map, then one line of kind 98 per **nonzero** element of the separate block vector; kinds 90 and 98 (`compiler/src/options.rs:140`, `:163`) | no checker |
| 9 | facts diff | `tools/diff-facts.py` (99 lines; `parse` `:15-32` keeps the last value of a repeated `table key`; `main` ends `return 0` at `:95`) | cannot fail |
| 10 | hosted configure | `.github/workflows/engine-release.yml:120-125`; pinned verbatim in `scripts/check-engine-release.sh:48-55`; no other step may mention `cmake` (`:194-198`) | no option |
| 11 | where tests run | `ci.yml:156` runs `python3 -m unittest discover -s scripts/tests -v` in the `scripts` job, **with no build**; `ci.yml:82-92` runs `cargo test --workspace`; `ci.yml` calls `engine-release.yml` once with `lane: both`, which runs the night tests from the one build (`:139-166`: `ci-suite.sh local`, then `--pipeline baseline` and `--pipeline mir --mir-stress 3`, then the differential smoke); `jstests.yml` and `jstests-aot.yml` call the same workflow | |

## Owners (org.md "Single owner for every invariant")

| Invariant | Owner | Everyone else |
|---|---|---|
| Which target has the hooks | the `if(NIGHT_TEST_HOOKS)` block in the `js-inproc` section of `CMakeLists.txt`, plus the configure-time refusal next to the option | `nightshell.cpp` only tests the macro; no other file defines it |
| What the hooks are, and when a shell has them | the `#ifdef NIGHT_TEST_HOOKS` blocks of `shell/nightshell.cpp`; `DefineGlobals` decides (not while making a snapshot) | tests call them; the runner only asks whether they exist |
| What `nightTestStamp` accepts | `NightTestStamp` in `shell/nightshell.cpp` (the trust boundary: script to compiled-code helpers) | the helpers stay as they are; the runtime, which owns the table, hands out an installed row (`NightInstalledLayoutRow`); "is a prefix" is `LayoutRowIsPrefix`, its existing owner, and "proper and nonempty" is the compiler's rule for a delegate's prefixes (`wasm/mod.rs:1307-1316`), applied to the hook's input |
| Which lane a night-test run is in | `scripts/run-night-tests.sh` (it already owns the lane: `NIGHT_INPROCESS_OFF`), which exports `NIGHT_TEST_LANE` once | `nightTestLane()` validates and cross-checks; a test asks `nightTestLane()` and nothing else |
| "The shell has hooks" before the suite | the one probe in `scripts/run-night-tests.sh` | `ci-suite.sh` and the tier steps call the runner and inherit it |
| Which night tests need the lane marker | the test itself, by the directive `// \|night-test\| lane-marker=required`. `scripts/night-test-directives.sh` is the one reading of a test's directives (the leading block, CR removed); `scripts/run-night-tests.sh` owns what each means and fails a test that names `nightTestLane` without this one | the corpus loop of `scripts/run-aot-differential.sh` asks the same reader and leaves declared tests out |
| The text of a restamp entry | `print.rs` (writer) and `parse.rs::restamp_entry` (reader), tied by the round-trip test | |
| Census verdict | `tools/census-check.py` | tests pass it one output and options |
| Facts-diff verdict | `tools/diff-facts.py --fail-on-diff` | 1b's gate script calls it |

## File structure

| File | Task | Kind |
|---|---|---|
| `compiler/src/mir/print.rs`, `parse.rs` | 1 | production |
| `compiler/src/mir/tests/mod.rs`, `tests/jit-test/night/mir-stamps.js` (one directive line) | 1 | test |
| `CMakeLists.txt`, `shell/nightshell.cpp`, `runtime/Night.h`, `runtime/NightRuntime.cpp` | 2 | production |
| `scripts/tests/test_cmake_dist.py` (extended), `scripts/tests/test_no_test_hooks.py` (new) | 2 | test |
| `scripts/run-night-tests.sh`, `scripts/run-aot-differential.sh`, `scripts/night-test-directives.sh` (new) | 3 | tooling |
| `scripts/tests/test_run_night_tests.py` (extended), `scripts/tests/test_run_aot_differential.py` (new), `tests/jit-test/night/test-hooks.js` (new) | 3 | test |
| `AGENTS.md`, `README.md`, `.github/workflows/engine-release.yml` (configure line), `scripts/check-engine-release.sh` | 3 | docs, CI |
| `tools/census-check.py` (new) | 4 | tooling |
| `scripts/tests/test_census_check.py`, `tests/fixtures/census/{ctor,exits}.js` (new) | 4 | test |
| `scripts/test-build-level.py` (new), `.github/workflows/engine-release.yml` (the new step) | 4 | tooling, CI |
| `tools/diff-facts.py` | 5 | tooling |
| `scripts/tests/test_diff_facts.py`, `tests/fixtures/diff-facts/{ctor,ctor-one-row,empty}.dump` (new) | 5 | test |

Five tasks (the spec's six: its "probe and stamp function" and "option, absence test" are one
task here, because the functions must not exist without the gate; its "presence check and
AGENTS.md line" go with the lane marker, because both edit the same lines of the runner and
the same fakes).

---

### Task 1: the MIR dump prints a `restamp`'s table entry; the parser reads it back

**Text.** `restamp v1 <index>, L<target>, <n fields>, <kept bits, hex>, [<p0>, <p1>, <p2>, <p3>]`,
for example `restamp v1 0, L7, 3, 0x30000, [L4, L0, *, *]`. Always four prefix slots; a slot
is a layout id (`L4`; the table keeps id + 1) or `*` for none. When the module's table has
no entry at that index the printer prints the index alone, as today (the printer must be
total: `one_op_mir("restamp v1 0")` in `wasm/translate.rs:6485`, `:6525` builds such modules),
and the parser accepts the index alone.

**Parser rules** (round 1, H2):

- An entry's index must be below `RESTAMP_ENTRIES_MAX` = 65,536, else a normal parse error.
  The table is a `Vec` filled up to the index, and the index is text: without the limit one
  line asks for `(i + 1) * 28` bytes, about 112 GiB at `u32::MAX`. With it, at most 1.8 MB.
  An index without an entry allocates nothing and has no limit.
  **This is a limit of the text, not of the compiler** (round 2, M5): the builder numbers
  entries from `restamps.len()` with no cap (`wasm/mir/build/ctors.rs:113-114`,
  `wasm/mir/inline.rs:185`). Of the two options, a matching producer limit or a narrower guarantee,
  the plan takes the simpler: the round-trip guarantee is narrowed to modules with at most
  65,536 restamp entries. A module with more still prints (the printer is total); its dump
  does not parse back, with the error naming the entry. Both sides of the boundary are
  tested as a boundary of the parser (index 65,535 parses into a table of 65,536; index
  65,536 is refused); that entry is not printed and read back, which the round-trip test
  does for small indices. A real
  module is far below it: one entry per restamp site, and the
  layout table itself holds fewer than 32,767 rows.
- Which indices have been given is kept in the parser (`restamps_given`), not read off the
  stored words: `[0; 7]` is both the table's filler and the real entry `L0, 0, 0x0, [*, *,
  *, *]`. One entry may be given by several instructions; a second one with different words
  is a parse error, in either order, the all-zero entry included.

**Red commit** (`test: a restamp's table entry round-trips through the MIR text`): add to
`compiler/src/mir/tests/mod.rs`:

````diff
--- a/compiler/src/mir/tests/mod.rs
+++ b/compiler/src/mir/tests/mod.rs
@@ -102,6 +102,135 @@ fn parse_errors() {
     }
 }
 
+/// A `restamp` prints its table entry (the module's restamp descriptor:
+/// target layout id unbiased, field count, kept bits, four prefixes as
+/// id + 1 with 0 for none), and the parser reads the printed text back to
+/// the same index and the same seven words.
+#[test]
+fn restamp_entry_roundtrips() {
+    // (entry, its index, the immediates the printer must give)
+    let cases: [([u32; 7], usize, &str); 4] = [
+        (
+            [7, 3, 0x0003_0000, 5, 1, 0, 0],
+            0,
+            "0, L7, 3, 0x30000, [L4, L0, *, *]",
+        ),
+        ([0; 7], 0, "0, L0, 0, 0x0, [*, *, *, *]"),
+        (
+            [7, 3, 0x0003_0000, 5, 0, 1, 0],
+            0,
+            "0, L7, 3, 0x30000, [L4, *, L0, *]",
+        ),
+        (
+            [9, 2, 0x4003_0000, 1, 2, 3, 4],
+            2,
+            "2, L9, 2, 0x40030000, [L0, L1, L2, L3]",
+        ),
+    ];
+    let mut failures = vec![];
+    for (entry, index, imm) in cases {
+        let mut m = parse_ok(&restamp_src(&format!("  restamp v1 {index}\n")));
+        m.restamps = vec![[0; 7]; index];
+        m.restamps.push(entry);
+        let text = print_module(&m);
+        let line = text
+            .lines()
+            .find(|l| l.contains("restamp"))
+            .unwrap_or("")
+            .trim();
+        if line != format!("restamp v1 {imm}") {
+            failures.push(format!(
+                "print {entry:?}: got `{line}`, want `restamp v1 {imm}`"
+            ));
+        }
+        // The printer's own output, and the spelling above.
+        for src in [text.clone(), restamp_src(&format!("  restamp v1 {imm}\n"))] {
+            match parse(&src) {
+                Ok(m2) if m2.restamps != m.restamps => failures.push(format!(
+                    "parse `{imm}`: got {:?}, want {:?}",
+                    m2.restamps, m.restamps
+                )),
+                Ok(m2) if print_module(&m2) != text => failures.push(format!(
+                    "parse `{imm}`: reprinted as\n{}",
+                    print_module(&m2)
+                )),
+                Ok(_) => {}
+                Err(e) => failures.push(format!("parse `{imm}`: {e}")),
+            }
+        }
+    }
+    assert!(failures.is_empty(), "{}", failures.join("\n"));
+}
+
+fn restamp_src(body: &str) -> String {
+    format!(
+        "func @s1 (formals=0, locals=0, depths={{0:0}}) {{\n  root entry b0\nb0(v0: obj{{Function(s1)}}, v1: val):\n{body}  return v1\n}}\n"
+    )
+}
+
+/// What the parser refuses in a `restamp` entry; and one entry given by two
+/// instructions must be the same both times, the all-zero entry included.
+#[test]
+fn restamp_entry_parse_errors() {
+    let one = "  restamp v1 0, L7, 3, 0x30000, [L4, *, *, *]\n";
+    let zero = "  restamp v1 0, L0, 0, 0x0, [*, *, *, *]\n";
+    let twice = parse_ok(&restamp_src(&format!("{one}{one}  restamp v1 0\n")));
+    assert_eq!(twice.restamps, vec![[7, 3, 0x0003_0000, 5, 0, 0, 0]]);
+    assert_eq!(
+        parse_ok(&restamp_src(&format!("{zero}{zero}"))).restamps,
+        vec![[0; 7]]
+    );
+    let differently = "restamp entry 0 is given twice, differently";
+    let cases = [
+        (
+            format!("{one}  restamp v1 0, L7, 3, 0x30000, [L5, *, *, *]\n"),
+            differently,
+        ),
+        (format!("{zero}{one}"), differently),
+        (format!("{one}{zero}"), differently),
+        (
+            "  restamp v1 0, L7, 3, 0x30000, [L0, L1, L2, L3, L4]\n".into(),
+            "expected `]`",
+        ),
+        (
+            "  restamp v1 0, L7, 3, 0x30000, [L0, L1, L2]\n".into(),
+            "expected `,`",
+        ),
+        (
+            "  restamp v1 0, L7, 3, 0x30000, [L4294967295, *, *, *]\n".into(),
+            "restamp prefix out of range",
+        ),
+        ("  restamp v1 0, L7, 3\n".into(), "expected `,`"),
+        (
+            "  restamp v1 65536, L7, 3, 0x30000, [*, *, *, *]\n".into(),
+            "restamp entry 65536 is past the text's limit",
+        ),
+    ];
+    let mut failures = vec![];
+    for (body, needle) in cases {
+        match parse(&restamp_src(&body)) {
+            Ok(m) => failures.push(format!("{needle:?}: parsed, {} restamps", m.restamps.len())),
+            Err(e) if !e.msg.contains(needle) => failures.push(format!("{needle:?} not in {e}")),
+            Err(_) => {}
+        }
+    }
+    assert!(failures.is_empty(), "{}", failures.join("\n"));
+    // The limit is on entries; an index alone allocates nothing. The last
+    // index below it parses (a boundary of the parser only: this entry is
+    // not printed and read back).
+    assert!(parse_ok(&restamp_src("  restamp v1 4294967295\n"))
+        .restamps
+        .is_empty());
+    assert_eq!(
+        parse_ok(&restamp_src(
+            "  restamp v1 65535, L1, 1, 0x0, [*, *, *, *]\n"
+        ))
+        .restamps
+        .len(),
+        65536
+    );
+}
+
 // A minimal function frame for the validator tests: no formals, no
 // locals, stack depth 0 at pc 0 and 1 at pc 4.
 const HEAD: &str = "func @s1 (formals=0, locals=0, depths={0:0, 4:1}) {\n  root entry b0\n";
````

`restamp_entry_roundtrips` parses **the printer's own output** (`print_module(&m)`) and the
literal spelling, and requires the same seven words and, by reprinting, the same instruction
index (round 1, M2).

Red, feature absent (measured at base): `cargo test --locked -p night-compiler --lib
restamp_entry` gives `test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 137
filtered out`. `restamp_entry_roundtrips` prints three lines per case, of the form

```
print [7, 3, 196608, 5, 1, 0, 0]: got `restamp v1 0`, want `restamp v1 0, L7, 3, 0x30000, [L4, L0, *, *]`
parse `0, L7, 3, 0x30000, [L4, L0, *, *]`: got [], want [[7, 3, 196608, 5, 1, 0, 0]]
parse `0, L7, 3, 0x30000, [L4, L0, *, *]`: line 4: expected a word, found `,`
```

and `restamp_entry_parse_errors` panics in `parse_ok` with ``parse error: line 4: expected a
word, found `,` ``.

**Green commit** (`feat: print and parse a restamp's table entry in the MIR dump`):

````diff
--- a/compiler/src/mir/print.rs
+++ b/compiler/src/mir/print.rs
@@ -671,7 +671,21 @@ fn immediates(m: &Module, op: &Opcode) -> Option<String> {
                 if *types { " types" } else { "" }
             )
         }
-        Restamp(i) => i.to_string(),
+        // With its table entry (`Module::restamps`), when the module has
+        // one: target layout, field count, kept bits, the four prefix slots
+        // (`*`: none). The table holds a prefix as id + 1; the text gives
+        // layout ids.
+        Restamp(i) => match m.restamps.get(*i as usize) {
+            None => i.to_string(),
+            Some(r) => {
+                let p = |p: u32| p.checked_sub(1).map_or("*".into(), |id| format!("L{id}"));
+                let (p0, p1, p2, p3) = (p(r[3]), p(r[4]), p(r[5]), p(r[6]));
+                format!(
+                    "{i}, L{}, {}, {:#x}, [{p0}, {p1}, {p2}, {p3}]",
+                    r[0], r[1], r[2]
+                )
+            }
+        },
         StampFresh(w) => format!("{w:#x}"),
         CtorStamp(l, n, k) | CtorPublish(l, n, k) => format!("{l}, {n}, {k}"),
         _ => return None,
--- a/compiler/src/mir/parse.rs
+++ b/compiler/src/mir/parse.rs
@@ -247,8 +247,15 @@ struct Parser {
     toks: Vec<Lexed>,
     pos: usize,
     m: Module,
+    /// The indices of `m.restamps` that an instruction gave an entry for
+    /// (the others are the table's filler).
+    restamps_given: std::collections::HashSet<usize>,
 }
 
+/// The largest `restamp` table the text may describe: an index is text, and
+/// the table is allocated up to it.
+const RESTAMP_ENTRIES_MAX: u32 = 1 << 16;
+
 fn num_word<T: std::str::FromStr>(w: &str) -> Option<T> {
     w.parse().ok()
 }
@@ -1316,7 +1323,13 @@ impl Parser {
                 JsRt(RtOp::CheckPrivateField(c, self.int()?))
             }
             JsRt(RtOp::Symbol(_)) => JsRt(RtOp::Symbol(self.int()?)),
-            Restamp(_) => Restamp(self.int()?),
+            Restamp(_) => {
+                let i: u32 = self.int()?;
+                if self.eat_punct(",") {
+                    self.restamp_entry(i)?;
+                }
+                Restamp(i)
+            }
             StampFresh(_) => StampFresh(self.int()?),
             JsRt(RtOp::BuiltinObject(_)) => JsRt(RtOp::BuiltinObject(self.int()?)),
             JsRt(RtOp::NewArray(_)) => JsRt(RtOp::NewArray(self.int()?)),
@@ -1447,6 +1460,43 @@ impl Parser {
         })
     }
 
+    /// The table entry printed after a `restamp`'s index (`print.rs`), into
+    /// `Module::restamps[i]`: prefixes are stored as id + 1, 0 for none. One
+    /// entry may be given by several instructions, with the same words.
+    fn restamp_entry(&mut self, i: u32) -> PResult<()> {
+        if i >= RESTAMP_ENTRIES_MAX {
+            return self.err(format!("restamp entry {i} is past the text's limit"));
+        }
+        let mut r = [self.layout_key()?.get(), 0, 0, 0, 0, 0, 0];
+        self.expect_punct(",")?;
+        r[1] = self.int()?;
+        self.expect_punct(",")?;
+        r[2] = self.int()?;
+        self.expect_punct(",")?;
+        self.expect_punct("[")?;
+        for (n, slot) in r.iter_mut().enumerate().skip(3) {
+            if n > 3 {
+                self.expect_punct(",")?;
+            }
+            if !self.eat_punct("*") {
+                let Some(p) = self.layout_key()?.get().checked_add(1) else {
+                    return self.err("restamp prefix out of range");
+                };
+                *slot = p;
+            }
+        }
+        self.expect_punct("]")?;
+        let i = i as usize;
+        if self.m.restamps.len() <= i {
+            self.m.restamps.resize(i + 1, [0; 7]);
+        }
+        if !self.restamps_given.insert(i) && self.m.restamps[i] != r {
+            return self.err(format!("restamp entry {i} is given twice, differently"));
+        }
+        self.m.restamps[i] = r;
+        Ok(())
+    }
+
     fn attachment(&mut self) -> PResult<Attachment> {
         self.expect_punct("{")?;
         let mut a = Attachment::default();
@@ -1916,6 +1966,7 @@ pub fn parse(src: &str) -> Result<Module, ParseError> {
         toks,
         pos: 0,
         m: Module::default(),
+        restamps_given: Default::default(),
     };
     p.top()
 }
````

Run the same command: `2 passed`; then the whole crate: the lib line reads `139 passed; 0
failed` (base 137).

**Controls** (each mutant applied alone, `cargo test --locked -p night-compiler --lib
mir::tests`, 39 tests selected; measured):

| # | Mutant | Failed | First diagnostic |
|---|---|---|---|
| R1 | printer prints a prefix as stored (id + 1) | `restamp_entry_roundtrips` | ``print [7, 3, 196608, 5, 1, 0, 0]: got `restamp v1 0, L7, 3, 0x30000, [L5, L1, *, *]`, want `... [L4, L0, *, *]` `` |
| R2 | parser stores a prefix unbiased | both tests | `assertion left == right failed` (the accepted repeat's words) |
| R3 | parser reads `L0` as "no prefix" | `restamp_entry_roundtrips` | ``parse `0, L7, 3, 0x30000, [L4, L0, *, *]`: got [[7, 3, 196608, 5, 0, 0, 0]], want [[7, 3, 196608, 5, 1, 0, 0]]`` |
| R4 | parser biases the target | both tests | `assertion left == right failed` |
| R5 | parser accepts a second, different entry | `restamp_entry_parse_errors` | `"restamp entry 0 is given twice, differently": parsed, 1 restamps` |
| R6 | presence read off the words ("stored entry is not all zero", revision 1's rule) | `restamp_entry_parse_errors` | the same line (the all-zero entry followed by another) |
| R7 | parser stores every entry at index 0 | `restamp_entry_roundtrips` | ``parse `2, L9, ...`: got [[9, 2, 1073938432, 1, 2, 3, 4], [0; 7], [0; 7]], want ...`` |
| R10 | no limit on the entry index | `restamp_entry_parse_errors` | `"restamp entry 65536 is past the text's limit": parsed, 65537 restamps` |
| R11 | printer swaps two prefix slots | `restamp_entry_roundtrips` | ``got `... [L0, L4, *, *]`, want `... [L4, L0, *, *]` `` |

Not re-run after the format change (their patterns no longer matched after `rustfmt`); run at
execution: R8 "printer prints the target as id + 1", R9 "printer swaps field count and kept
bits". Both were killed by `restamp_entry_roundtrips` in revision 1's prototype. The limit
test uses index 65,536, one above the limit, so the mutant run allocates 1.8 MB, not 112 GiB.

**A real restamp in a real dump.** The unit tests build their tables by hand; the
crate has no source of bytecode, so a Rust test cannot compile a real delegate restamp (round
1, low 5). The existing night test `tests/jit-test/night/mir-stamps.js` does compile one, and
the runner already greps the `--dump-mir` output for `mir-has` directives. The red commit
adds one line at its top:

```js
// |night-test| mir-has=, 0x400b0000, [L
```

This is a **smoke check**, not a check of every restamp (round 2, low 3): the directive asks
whether the dump contains the text at least once, and a per-line check would need a new
directive in the runner, which this does not earn; the entry format itself is pinned by the
unit tests. `0x400b0000` is `RANGES | CLOSED | SLOTS | TYPES`, the bits this file's restamp
keeps (the class is closed and typed); it is in the needle so that the text can only match a
restamp entry with its prefix list, not another `[L`. No layout id is spelled. If a later
change alters what this restamp keeps, the test fails and names the needle. Measured: with
the old printer the AOT-lane run reports `FAIL tests/jit-test/night/mir-stamps.js: the
compiled module lacks , 0x400b0000, [L` and `147 passed, 1 failed`; with the new one it
passes. The real dump of that file, from a build with this task's Rust, has two `restamp`
lines and both carry their entry: `restamp v1 0, L2, 4, 0x400b0000, [L1, *, *, *]` and
`restamp v74 0, L2, 4, 0x400b0000, [L1, *, *, *]`. This runs in hosted CI with the night
tests (AOT lane; the directive is not evaluated in the interpreter lane,
`run-night-tests.sh:66`).

---

### Task 2: `NIGHT_TEST_HOOKS`, the three hooks, and the tests that they stay in `js-inproc`

**Design.**

- `option(NIGHT_TEST_HOOKS ... OFF)`. The definition goes on the `js-inproc` target only
  (`target_compile_definitions(js-inproc PRIVATE NIGHT_TEST_HOOKS=1)`), inside the existing
  `if(NIGHT_INPROCESS)` block. `night_shell(js)` is untouched.
- Configure fails when the option is ON without the runner-hosted test lane
  (`NIGHT_INPROCESS=OFF`, or `NIGHT_INPROC_HOST=yurt`) (delta 9).
- **Not while making a snapshot** (round 1, M4). `nightmonkey --shell build/bin/js-inproc`
  works today (measured: it exits 0 and the image runs), so an ON build's test shell could
  be wizened. `DefineGlobals` therefore defines the hooks only when `!enableNightSnapshot`
  (set in `OptionsParsed`, before the globals are defined; under wizer `--night-snapshot` is
  always passed, `nightshell.cpp:185`). An image made with either shell has no hook global.
  The hooks' code and names are still bytes of an image made with `js-inproc`; they are not
  reachable from script.
- `nightClassWord(obj)`: the raw class word as a number.
- `nightTestStamp(obj, layoutId, nFields, keepBits[, p0, p1, p2, p3])` calls
  `night_runtime_ctor_stamp`, or with the four prefixes (ids + 1, 0 for none)
  `night_runtime_ctor_restamp`. **A script may pass only arguments of the shape compiled code
  passes** (round 1, H1; round 2, M1); a refused call throws and changes nothing:

  | Argument | Accepted |
  |---|---|
  | count, receiver | 4 or 8 arguments; the first an object |
  | every number | a JS number that is exactly an integer in range: no `NaN`, negative, fraction, or value that would wrap (`2**32 + id`) |
  | `layoutId` | below `0xFFFF`, and an **installed** row (`NightInstalledLayoutRow(cx, id)` is not null) |
  | `nFields` | **equal** to that row's field count |
  | `keepBits` | a subset of `SLOTS \| CLOSED` (`0xA0000`): not `TYPES` or `RANGES`, not the sentinel, not the early-key bits, not the low half (PR review round 1, F1) |
  | each prefix | 0, or at most `0xFFFF` with `prefix - 1` an installed row that is a **proper, nonempty prefix** of the target row: not empty, shorter than the target, and `LayoutRowIsPrefix` |

  In the interpreter lane no layout is installed, so every call is refused.

  The prefix rule is the compiler's own (round 3, medium 1): it lists as a delegate's
  prefixes the rows that are nonempty, shorter than the target and equal to its start
  (`wasm/mod.rs:1307-1316`), and the hook accepts exactly those. `LayoutRowIsPrefix` alone
  is not strict, and the two cases it lets through are not harmless: an installed empty row
  (the table parser accepts `nfields = 0`, `NightLayoutTable.h:327-330`) would let an object
  advance to any row its slots cover, and an equal row under another id would let a stamped
  object move to an unrelated row and keep `TYPES`.

  `TYPES` and `RANGES` are not keepable from script, although compiled code passes them (PR
  review round 1, F1). They are claims about the values in the slots under one layout's
  predictions, and only the compiler can establish them: it passes them where it has proved
  the target row's predictions for those values. The helpers keep `w0 & keepBits`, so a
  script passing them could carry an object's claims onto another row whose predictions
  differ, and `RANGES` is read with no check (`NightObjectWord.h`, the store policy). With
  them excluded, what a script can still do is the residual below (wrong property names,
  #83), with no type or range claim attached. No epoch bump is added: a restamp writes no
  slot value, and dropping a claim bit leaves true what a caller's facts describe (the
  production restamp's contract, `NightRuntime.cpp`, the restamp helper's comment).

  **What is not checked, in the hook or in the helpers** (named here, in the hook's comment
  and in delta 13): the receiver's property names. The helpers test the receiver's word (the
  early key under the sentinel, or the stamped id against the listed prefixes) and that its
  slots cover the row; `NightSlotsCovered` is satisfied by a span at least as large as the
  row, not only an equal one (`NightRuntime.cpp:7699-7702`). So two things stay possible
  for a script:

  - an object under the sentinel with **no early key** (key 0) takes any installed row its
    slots cover (both forms; `NightRuntime.cpp:5649-5655`, `:5688-5696`);
  - an object stamped with prefix row X that added a property under another name can
    still be restamped to a listed row extending X, in one case. The restamp has more gates
    than the prefix id: the word must not be advance-ineligible (`:5692`), and while the
    object carries `SLOTS` the add check marks it ineligible (or clears `SLOTS`) unless
    some installed extension of X predicts the added name at that slot **and** the slot is
    below `nfixed` (`NightAddPropCheck`, `:7773-7806`: `clear = !ext || slot >= nfixed`).
    What is left is the existential case: **some** installed extension of X predicts the
    name at that slot, the slot is a fixed one, and the restamp targets **another** listed
    extension that names the slot differently. That is a property of the helper for
    compiled code too, already filed as YurtOS/nightmonkey#83 ("Restamp can publish SLOTS
    for a row whose filled slots hold different names"); T does not change it. The add
    check's early return for `slot >= extLen` (`:7758-7763`) adds no gap: `extLen` of X is
    the longest installed row X is a prefix of (`NightLayoutTable.h:266-267`, check 7), so
    every listed target is at most that long and such an add lands outside the slots the
    restamp vouches for. (An object without `SLOTS` is not tracked by the add check, and a
    restamp gives it none: the new word has `SLOTS` only if the old word had it and
    `keepBits` asks for it. The restamp also sets the new id, and may set `CLOSED`
    afresh, `NightClosedIfExact`, `:5625-5634`.)

  Both are covered by containment, not by a check: the hooks exist only in the test lane's
  shell (spec `:786-794`, the round-7 decision). Receiver validation was considered and is
  not added: it would walk the receiver's shape and map each property key to the row's
  atom ids, which needs the runtime's atom table behind a second accessor, some 25 to 30
  lines of production code for a test-only entry point.
- `const std::vector<uint32_t>* js::night::NightInstalledLayoutRow(JSContext*, uint32_t
  layoutId)` (`runtime/Night.h`, defined in `runtime/NightRuntime.cpp` next to `RtLayouts`):
  the installed row (its field atoms in slot order), null when the tier is not active or
  there is no such row. It reads only. `js` does not reference it and the linker drops it:
  `js` stays byte-identical (measured below).
- `nightTestLane()`: Task 3 uses it; it is defined here so that all hook code lands under
  the gate in one commit.

**Red commit** (`test: the test-only shell globals exist only in js-inproc of an opted-in build`):

1. `scripts/tests/test_cmake_dist.py` (configure only; hosted `scripts` job):

````diff
--- a/scripts/tests/test_cmake_dist.py
+++ b/scripts/tests/test_cmake_dist.py
@@ -153,6 +153,40 @@ class CMakeDistTests(unittest.TestCase):
             lines.append(shlex.split((build / f"CMakeFiles/{shell}.dir/link.txt").read_text()))
         return lines
 
+    def hook_defines(self, build):
+        """The compile outputs whose command line defines NIGHT_TEST_HOOKS."""
+        compiles = json.loads((build / "compile_commands.json").read_text())
+        self.assertTrue([e for e in compiles if "/js.dir/" in e["output"]], "no compile line for js")
+        return sorted(e["output"] for e in compiles
+                      if any("NIGHT_TEST_HOOKS" in t for t in shlex.split(e["command"])))
+
+    def cached(self, build, name):
+        lines = [l for l in (build / "CMakeCache.txt").read_text().splitlines()
+                 if l.startswith(name + ":")]
+        self.assertEqual(len(lines), 1, lines)
+        return lines[0]
+
+    def test_test_hooks_are_off_by_default(self):
+        self.legacy_config()
+        build = self.configured()
+        self.assertEqual(self.cached(build, "NIGHT_TEST_HOOKS"), "NIGHT_TEST_HOOKS:BOOL=OFF")
+        self.assertEqual(self.hook_defines(build), [])
+
+    def test_test_hooks_reach_only_the_test_lane_shell(self):
+        self.legacy_config()
+        build = self.configured(NIGHT_TEST_HOOKS="ON")
+        self.assertEqual(self.cached(build, "NIGHT_TEST_HOOKS"), "NIGHT_TEST_HOOKS:BOOL=ON")
+        self.assertEqual(self.hook_defines(build),
+                         ["CMakeFiles/js-inproc.dir/shell/nightshell.cpp.obj"])
+
+    def test_test_hooks_need_the_runner_hosted_test_lane(self):
+        self.legacy_config()
+        for variables in ({"NIGHT_INPROC_HOST": "yurt"}, {"NIGHT_INPROCESS": "OFF"}):
+            with self.subTest(variables=variables):
+                _, result = self.configure(NIGHT_TEST_HOOKS="ON", **variables)
+                self.assertNotEqual(result.returncode, 0)
+                self.assertIn("NIGHT_TEST_HOOKS is for the runner-hosted test lane only", result.stderr)
+
     def test_legacy_absolute_config_is_used_as_is(self):
         self.legacy_config()
         build = self.configured()
````

2. new `scripts/tests/test_no_test_hooks.py` (needs a build; see its docstring for what is
   skipped when). Its sixth test, the one that reads the runner's question out of
   `scripts/run-night-tests.sh`, is added in Task 3's red commit, where that line first
   exists (round 2, M2); the file as committed here has five:

````python
"""The test-only shell globals exist only in the test lane's shell.

nightTestStamp stamps an object with a layout a script chooses, so nothing
the snapshot flow makes may have the globals of shell/nightshell.cpp's
NIGHT_TEST_HOOKS block. Two observations, made separately:

- behaviour: the own globals whose names start with "night" are listed by a
  script, and the list is exactly the control (`nightTierEnabled`) in `js`,
  in a shell that is making a snapshot, and in a snapshot image and its AOT
  module, whichever shell made them;
- bytes: `js`, and an image and module made with it, hold no hook's name.
  (An image made with the test lane's shell holds that shell's code, names
  included; there only the behaviour is checked.)

The test lane's shell (`js-inproc`) run as a shell has all of them when the
build's NIGHT_TEST_HOOKS is ON and none when it is OFF.

Needs a real build: NIGHT_TEST_BUILD names a configured and built CMake build
directory. Without it every test is skipped, saying so. With it, on an ON
build nothing is skipped; on an OFF build the tests of the hooks' behaviour
are skipped. Hosted CI runs this on its one build (ON) and fails on
any skip; the OFF half needs a second build and runs locally.
"""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

BUILD = os.environ.get("NIGHT_TEST_BUILD")
BIN = Path(BUILD).resolve() / "bin" if BUILD else None

# The globals, and their natives as the linker's name section spells them.
GLOBALS = ("nightClassWord", "nightTestStamp", "nightTestLane")
NATIVES = ("NightClassWord", "NightTestStamp", "NightTestLane")
# A global every shell has: shows that the probe and the scan can see one.
CONTROL = ("nightTierEnabled", "NightTierEnabled")

# Every own global whose name starts with "night", sorted: no hook's name is
# spelled here, because a snapshot image holds its program's source text and
# the strings its top level made, and either would fail the byte scan.
NAMES = 'Object.getOwnPropertyNames(globalThis).filter(n => /^night/i.test(n)).sort().join(" ")'
PROBE = f"print({NAMES})"
ABSENT = CONTROL[0]
PRESENT = " ".join(sorted(GLOBALS + CONTROL[:1]))
AOT = ["--night-inprocess", "--night-warmup", "0"]


def hooks_on():
    """NIGHT_TEST_HOOKS of the build, from its cache; anything but a BOOL
    spelled ON or OFF is a failure, not OFF."""
    lines = [l for l in (BIN.parent / "CMakeCache.txt").read_text().splitlines()
             if l.startswith("NIGHT_TEST_HOOKS:")]
    if lines not in (["NIGHT_TEST_HOOKS:BOOL=ON"], ["NIGHT_TEST_HOOKS:BOOL=OFF"]):
        raise AssertionError(f"{BIN.parent}/CMakeCache.txt: expected NIGHT_TEST_HOOKS:BOOL=ON or =OFF, found {lines}")
    return lines[0].endswith("=ON")


@unittest.skipUnless(BUILD, "NIGHT_TEST_BUILD is not set (a built CMake build directory)")
class NoTestHooksTests(unittest.TestCase):
    def run_raw(self, module, *args, env=None):
        with tempfile.TemporaryDirectory() as cache:
            return subprocess.run(
                [BIN / "wasm-jit-runner", "--dir", "/", "--cache-dir", cache, module, "--", *args],
                capture_output=True, text=True, check=False, timeout=600, env=env)

    def run_module(self, module, *args):
        result = self.run_raw(module, *args)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout.strip()

    def names_in(self, module):
        data = Path(module).read_bytes()
        return [n for n in GLOBALS + NATIVES + CONTROL if n.encode() in data]

    def test_snapshot_shell_has_no_hooks(self):
        with self.subTest("bytes"):
            self.assertEqual(self.names_in(BIN / "js"), list(CONTROL))
        with self.subTest("behaviour"):
            self.assertEqual(self.run_module(BIN / "js", "-e", PROBE), ABSENT)

    def test_a_shell_making_a_snapshot_has_no_hooks(self):
        for shell in ("js", "js-inproc"):
            with self.subTest(shell=shell):
                self.assertEqual(self.run_module(BIN / shell, "--night-snapshot", "-e", PROBE), ABSENT)

    def test_snapshot_image_and_aot_module_have_no_hooks(self):
        for shell in ("js", "js-inproc"):
            with tempfile.TemporaryDirectory() as tmp:
                program, snapshot, module = (Path(tmp) / n for n in ("main.js", "snapshot.wasm", "aot.wasm"))
                # While wizening (the top level) and after the restore (main).
                program.write_text(f"var top = {NAMES};\nfunction main() {{ print(top); {PROBE}; }}\n")
                made = subprocess.run(
                    [BIN / "nightmonkey", "--shell", BIN / shell, program, "--keep-snapshot", snapshot,
                     "-o", module], capture_output=True, text=True, check=False, timeout=600)
                self.assertEqual(made.returncode, 0, made.stderr)
                for image in (snapshot, module):
                    with self.subTest("behaviour", shell=shell, image=image.name):
                        self.assertEqual(self.run_module(image), ABSENT + "\n" + ABSENT)
                    if shell == "js":
                        # (The AOT module has no name section: no native's name.)
                        with self.subTest("bytes", image=image.name):
                            self.assertEqual([n for n in self.names_in(image) if n != CONTROL[1]],
                                             list(CONTROL[:1]))

    def test_test_lane_shell_follows_the_option(self):
        on = hooks_on()
        with self.subTest("bytes"):
            self.assertEqual(self.names_in(BIN / "js-inproc"),
                             list(GLOBALS + NATIVES + CONTROL) if on else list(CONTROL))
        for lane_args in (AOT, []):
            with self.subTest("behaviour", lane=lane_args[:1]):
                self.assertEqual(self.run_module(BIN / "js-inproc", *lane_args, "-e", PROBE),
                                 PRESENT if on else ABSENT)

    def test_lane_hook_checks_the_marker(self):
        """nightTestLane() returns the runner's marker only when it is one of
        the two legal values and agrees with what the shell did."""
        if not hooks_on():
            self.skipTest("NIGHT_TEST_HOOKS is OFF in this build: no hook to check")
        cases = [
            (AOT, "aot", "aot"),
            ([], "interpreter", "interpreter"),
            (AOT, "interpreter", "nightTestLane: lane interpreter, but the compiled tier is active"),
            ([], "aot", "nightTestLane: lane aot, but the compiled tier is not active"),
            ([], None, "nightTestLane: NIGHT_TEST_LANE is not aot or interpreter"),
            (AOT, "AOT", "nightTestLane: NIGHT_TEST_LANE is not aot or interpreter"),
        ]
        for lane_args, marker, want in cases:
            with self.subTest(lane=lane_args[:1], marker=marker):
                env = {k: v for k, v in os.environ.items() if k != "NIGHT_TEST_LANE"}
                if marker is not None:
                    env["NIGHT_TEST_LANE"] = marker
                result = self.run_raw(BIN / "js-inproc", *lane_args, "-e", "print(nightTestLane())", env=env)
                if want == marker:
                    self.assertEqual((result.returncode, result.stdout.strip()), (0, want), result.stderr)
                else:
                    self.assertNotEqual(result.returncode, 0, result.stdout)
                    self.assertEqual(result.stdout, "")
                    self.assertIn(want, result.stderr)


if __name__ == "__main__":
    unittest.main()
````

What the test observes (delta 3): it does **not** ask `typeof` per name. A script lists the
own globals whose names start with `night`; a program that spelled a hook's name would put
the name into its own snapshot image and fail the byte scan. The behaviour and the byte scan
are separate subtests, so each is shown failing on its own (round 1, M5).

Red, feature absent:

- `python3 -m unittest scripts/tests/test_cmake_dist.py`: `Ran 12 tests`, `FAILED
  (failures=4)` (measured): `test_test_hooks_are_off_by_default` `AssertionError: 0 != 1 :
  []`; `test_test_hooks_reach_only_the_test_lane_shell` `'NIGHT_TEST_HOOKS:UNINITIALIZED=ON'
  != 'NIGHT_TEST_HOOKS:BOOL=ON'`; the two subtests of
  `test_test_hooks_need_the_runner_hosted_test_lane` (yurt host: the message is not in the
  configure error; `NIGHT_INPROCESS=OFF`: `0 == 0`).
- `NIGHT_TEST_BUILD=$BASE python3 -m unittest scripts/tests/test_no_test_hooks.py` on the base
  build: `Ran 5 tests`, `FAILED (failures=2)` (derived from the measured six-test run, which
  had 3): the two tests that read the option fail with `.../CMakeCache.txt: expected
  NIGHT_TEST_HOOKS:BOOL=ON or =OFF, found []`; the three absence tests pass, because the base
  has no hooks. Those three are shown able to fail only by the controls below.

**Green commit** (`feat: NIGHT_TEST_HOOKS: class-word probe, validated stamp helper and lane for js-inproc only`):

````diff
--- a/CMakeLists.txt
+++ b/CMakeLists.txt
@@ -26,12 +26,16 @@ set(SPIDERMONKEY_DIST "" CACHE PATH
     "dist/ directory of a SpiderMonkey build with --enable-external-compiler-hooks")
 option(NIGHT_INPROCESS "Build the in-process test lane (guest compiler, wasm-jit-runner)" ON)
 option(NIGHT_DEBUG "Runtime diagnostics and crash-on-failure in the in-process lane" OFF)
+option(NIGHT_TEST_HOOKS "Test-only shell globals in js-inproc (class-word probe, stamp helpers, lane), for scripts/run-night-tests.sh; never in js" OFF)
 option(NIGHT_DEBUG_ENV "Read the NIGHT_GC_STATS and NIGHT_CENSUS_TRACE diagnostics from the environment" OFF)
 # How js-inproc installs a compiled batch (runtime/NightInprocHost.h):
 #   runner  wasm-jit-runner's hostcalls (env.wasm_table_size/wasm_add_funcs2)
 #   yurt    Yurt's JIT mount ABI (yurt_jit_reserve + a reserved module mount)
 set(NIGHT_INPROC_HOST "runner" CACHE STRING "in-process host: runner or yurt")
 set_property(CACHE NIGHT_INPROC_HOST PROPERTY STRINGS runner yurt)
+if(NIGHT_TEST_HOOKS AND NOT (NIGHT_INPROCESS AND NIGHT_INPROC_HOST STREQUAL "runner"))
+  message(FATAL_ERROR "NIGHT_TEST_HOOKS is for the runner-hosted test lane only (NIGHT_INPROCESS=ON, NIGHT_INPROC_HOST=runner)")
+endif()
 # For a Yurt guest SDK whose libyurt_abi predates the reservation wrappers
 # (yurt_jit_reserve, yurt_jit_mount_module_reserved): a directory holding a
 # yurt_jit.h that declares them, and objects or libraries defining them. The
@@ -372,6 +376,11 @@ if(NIGHT_INPROCESS)
   night_inprocess_target(js-inproc)
   add_dependencies(js-inproc night_guest)
   target_link_options(js-inproc PRIVATE -Wl,--allow-multiple-definition)
+  # The night-test lane's globals (shell/nightshell.cpp): on this target
+  # only, so the snapshot flow's shell above never has them.
+  if(NIGHT_TEST_HOOKS)
+    target_compile_definitions(js-inproc PRIVATE NIGHT_TEST_HOOKS=1)
+  endif()
 endif()
 
 if(NIGHT_INPROCESS AND NIGHT_INPROC_HOST STREQUAL "runner")
--- a/runtime/Night.h
+++ b/runtime/Night.h
@@ -7,6 +7,8 @@
 #include <stddef.h>
 #include <stdint.h>
 
+#include <vector>
+
 #include "js/TypeDecls.h"
 
 // NIGHTMONKEY_DEBUG gates the runtime's diagnostic surface: the batch and
@@ -89,6 +91,11 @@ void NightRearmDynamicCodeFuse();
 bool NightWizening();
 void NightSetWizening(bool on);
 
+// Installed layout row `layoutId` (its field atoms in slot order); null when
+// the compiled tier is not active or no such row is installed. Reads only;
+// for the test hooks of shell/nightshell.cpp.
+const std::vector<uint32_t>* NightInstalledLayoutRow(JSContext* cx, uint32_t layoutId);
+
 // The fixed-slot floor of an object constructed while wizening. An image
 // object never meets the compiled construct path, which sizes an
 // allocation to the analysis's full layout row; the interpreter sizes it
--- a/runtime/NightRuntime.cpp
+++ b/runtime/NightRuntime.cpp
@@ -8132,6 +8132,17 @@ static std::vector<NightSlotTable>& RtSlotTables(JSContext* cx) {
 }
 static NightAddMemo& RtAddMemo(JSContext* cx) { return Rt(cx).addMemo; }
 static NightCensusState& RtCensus(JSContext* cx) { return Rt(cx).census; }
+
+extern "C++" {
+const std::vector<uint32_t>* js::night::NightInstalledLayoutRow(JSContext* cx,
+                                                               uint32_t layoutId) {
+  if (!js::night::gNightActivated || !js::nightrt::NightStateOf(cx) ||
+      layoutId >= RtLayouts(cx).rows.size()) {
+    return nullptr;
+  }
+  return &RtLayouts(cx).rows[layoutId];
+}
+}  // extern "C++"
 static js::night::NightRuntimeData& RtRegex(JSContext* cx) {
   return Rt(cx).regex;
 }
--- a/shell/nightshell.cpp
+++ b/shell/nightshell.cpp
@@ -31,6 +31,11 @@
 #include "runtime/Night.h"
 #include "runtime/NightHooks.h"
 #include "runtime/NightRegistration.h"
+#ifdef NIGHT_TEST_HOOKS
+#  include "runtime/NightLayoutTable.h"  // LayoutRowIsPrefix
+#  include "runtime/NightObjectWord.h"  // the word's bits
+#  include "runtime/NightRuntime.h"  // the stamp helpers
+#endif
 #include "shell/jsoptparse.h"
 #include "shell/jsshell.h"
 #include "vm/JSContext.h"
@@ -113,7 +118,128 @@ static bool NightTierEnabled(JSContext* cx, unsigned argc, JS::Value* vp) {
   return true;
 }
 
+#ifdef NIGHT_TEST_HOOKS
+// Test-only globals. They exist only in a shell compiled with
+// NIGHT_TEST_HOOKS, which CMake defines for js-inproc alone and only under
+// -DNIGHT_TEST_HOOKS=ON: nightTestStamp gives any object any layout id, so
+// the snapshot flow's shell (`js`) and every image made from it must never
+// have them (scripts/tests/test_no_test_hooks.py).
+
+// nightClassWord(obj): the object's raw class word (NightObjectWord.h).
+static bool NightClassWord(JSContext* cx, unsigned argc, JS::Value* vp) {
+  JS::CallArgs args = JS::CallArgsFromVp(argc, vp);
+  if (!args.get(0).isObject()) {
+    JS_ReportErrorASCII(cx, "nightClassWord: not an object");
+    return false;
+  }
+  args.rval().setNumber(args[0].toObject().externalWord());
+  return true;
+}
+
+// One argument of nightTestStamp: exactly an integer that fits a uint32_t.
+static bool TestStampArg(const JS::Value& v, uint32_t* out) {
+  if (!v.isNumber()) {
+    return false;
+  }
+  double d = v.toNumber();
+  if (!(d >= 0 && d <= double(UINT32_MAX)) || d != double(uint32_t(d))) {
+    return false;
+  }
+  *out = uint32_t(d);
+  return true;
+}
+
+// nightTestStamp(obj, layoutId, nFields, keepBits): the ctor-exit stamp
+// helper on `obj`; with four more arguments (prefix layout ids + 1, 0 for
+// none), the restamp helper. The helpers trust their callers (compiled
+// code), so a script may pass only what compiled code passes: integers in
+// range, `layoutId` an installed row and `nFields` its field count, each
+// prefix an installed row that is a proper nonempty prefix of it (the
+// compiler's rule for a delegate's prefixes), and as keep bits only SLOTS
+// and CLOSED. TYPES and RANGES are claims about the values in the slots
+// under one layout's predictions, which only the compiler can establish
+// (RANGES is read with no check), so a script may not carry them onto
+// another row. A refused call throws and changes nothing. An accepted one
+// is still the helper's decision: read the word.
+// Not checked, here or in the helpers: the object's property names. The
+// helpers test the word and that the object's slots cover the row. So an
+// object under the sentinel with no early key takes any installed row its
+// slots cover; and an object stamped with a prefix row, which the add check
+// (NightAddPropCheck) leaves eligible when some installed extension of that
+// row predicts the added name at its slot and the slot is a fixed one, takes
+// any listed extension, also one that names the slot differently (issue
+// #83), with no type or range claim attached. That is why the hooks
+// exist in the test lane's shell only.
+static bool NightTestStamp(JSContext* cx, unsigned argc, JS::Value* vp) {
+  JS::CallArgs args = JS::CallArgsFromVp(argc, vp);
+  const uint32_t kKeep = js::night::kWordSlots | js::night::kWordClosed;
+  uint32_t a[7] = {};
+  bool ok = (args.length() == 4 || args.length() == 8) && args[0].isObject();
+  for (unsigned i = 1; ok && i < args.length(); i++) {
+    ok = TestStampArg(args[i], &a[i - 1]);
+  }
+  // The word holds id + 1 in 16 bits; a prefix argument is already id + 1.
+  const std::vector<uint32_t>* row = ok ? night::NightInstalledLayoutRow(cx, a[0]) : nullptr;
+  ok = ok && a[0] < 0xFFFF && row && a[1] == row->size() && !(a[2] & ~kKeep);
+  for (unsigned i = 3; ok && i < 7; i++) {
+    const std::vector<uint32_t>* p =
+        a[i] && a[i] <= 0xFFFF ? night::NightInstalledLayoutRow(cx, a[i] - 1) : nullptr;
+    ok = a[i] == 0 ||
+         (p && !p->empty() && p->size() < row->size() &&
+          js::night::LayoutRowIsPrefix(p->data(), p->size(), row->data(), row->size()));
+  }
+  if (!ok) {
+    JS_ReportErrorASCII(cx, "nightTestStamp: (obj, layoutId, nFields, keepBits[, 4 prefixes]): "
+                            "integers, an installed layout and its field count, proper prefixes of it, "
+                            "keepable bits");
+    return false;
+  }
+  uint64_t bits = args[0].asRawBits();
+  if (args.length() == 4) {
+    night_runtime_ctor_stamp(bits, a[0], a[1], a[2]);
+  } else {
+    night_runtime_ctor_restamp(bits, a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
+  }
+  args.rval().setUndefined();
+  return true;
+}
+
+// nightTestLane(): the lane the test runner says this run is in
+// (NIGHT_TEST_LANE, scripts/run-night-tests.sh), "aot" or "interpreter",
+// checked against what the shell did: it throws when the marker is missing
+// or unknown, and when it disagrees with nightTierEnabled() (so also in an
+// AOT-lane run that has not compiled yet, NIGHT_WARMUP above 0).
+static bool NightTestLane(JSContext* cx, unsigned argc, JS::Value* vp) {
+  JS::CallArgs args = JS::CallArgsFromVp(argc, vp);
+  const char* lane = getenv("NIGHT_TEST_LANE");
+  bool aot = lane && !strcmp(lane, "aot");
+  if (!aot && (!lane || strcmp(lane, "interpreter"))) {
+    JS_ReportErrorASCII(cx, "nightTestLane: NIGHT_TEST_LANE is not aot or interpreter");
+    return false;
+  }
+  if (aot != night::gNightActivated) {
+    JS_ReportErrorASCII(cx, "nightTestLane: lane %s, but the compiled tier is %s", lane,
+                        night::gNightActivated ? "active" : "not active");
+    return false;
+  }
+  JSString* s = JS_NewStringCopyZ(cx, lane);
+  if (!s) {
+    return false;
+  }
+  args.rval().setString(s);
+  return true;
+}
+#endif
+
 static bool DefineGlobals(JSContext* cx, JS::HandleObject global) {
+#ifdef NIGHT_TEST_HOOKS
+  // Never in a shell that is making a snapshot: an image has no test hooks,
+  // whichever shell it was made with.
+  if (!enableNightSnapshot &&
+      (!JS_DefineFunction(cx, global, "nightClassWord", NightClassWord, 1, 0) ||
+       !JS_DefineFunction(cx, global, "nightTestStamp", NightTestStamp, 4, 0) ||
+       !JS_DefineFunction(cx, global, "nightTestLane", NightTestLane, 0, 0))) {
+    return false;
+  }
+#endif
   return JS_DefineFunction(cx, global, "nightTierEnabled", NightTierEnabled, 0,
                            0) != nullptr;
 }
````

Green: `test_cmake_dist.py` `Ran 12 ... OK` (measured); `test_no_test_hooks.py` at this
commit `Ran 5 ... OK` on an ON build and `Ran 5 ... OK (skipped=1)` on an OFF build (derived:
measured with the sixth test as `Ran 6 ... OK` and `OK (skipped=2)`; the skips are the tests
of the hooks' behaviour, which have nothing to check there).

**Measured scope facts** (re-measure and put in the PR description). All four binaries were
built from the same scratch tree (the plan's C++ and CMake changes on `0172c25`), against the
same engine release, with the same flags except the option; the Rust artifacts of all of them
were K's (`-DNIGHT_CARGO_TARGET_DIR` pointing at the base build's cargo directory), so these
comparisons isolate the C++ and CMake changes and say nothing about Task 1:

- ON `bin/js` and OFF `bin/js` are byte-identical to each other and to the base build's
  (`cmp` 0; 15,135,842 bytes): neither the option nor the new runtime accessor changes `js`.
- OFF `bin/js-inproc` is byte-identical to the base's (21,950,706 bytes).
- The ON build's `js-inproc` holds the six names; `js` holds only `nightTierEnabled` and
  `NightTierEnabled` (the control that shows the scan can find a name).

**Acceptance check for "`js` is unchanged"** (round 2, low 4). The claim is before against
after, so its check is the matched-base comparison: `cmp "$B/bin/js" "$BASE/bin/js"` is 0,
where `$BASE` is a build of `0172c25` against the same engine release with the same
configure flags (the option does not exist there). ON against OFF at one commit proves
something else, the option's scope, and is checked too. `js` never links the guest compiler
(`CMakeLists.txt:362` passes no guest library), so Task 1 does not change it; measured: a
build with this branch's own Rust has the same `js` as the base. If either `cmp` is not 0,
report the difference, do not explain it away. The OFF `js-inproc` links the guest compiler,
so its comparison with the base is meaningful only at Task 2's green commit built before
Task 1's change, which is how the prototype measured it.

**Controls** (measured; each mutant built, then `test_no_test_hooks.py` on the ON build, for
A-mutants also `test_cmake_dist.py`, and Task 3's fixture in the AOT lane, under `--pipeline
baseline` and in the interpreter lane):

| # | Mutant | Failed | First diagnostic |
|---|---|---|---|
| A | `target_compile_definitions(js PRIVATE NIGHT_TEST_HOOKS=1)` after `night_shell(js)` | `test_cmake_dist`: `test_test_hooks_are_off_by_default`, `test_test_hooks_reach_only_the_test_lane_shell`. `test_no_test_hooks`: `test_snapshot_shell_has_no_hooks` `[bytes]` and `[behaviour]`; `test_snapshot_image_and_aot_module_have_no_hooks` `[bytes]` for `snapshot.wasm` and `aot.wasm` | the object list gains `CMakeFiles/js.dir/shell/nightshell.cpp.obj`; the shell's byte scan finds all eight names; the shell lists the three hooks |
| A2 | every `#ifdef NIGHT_TEST_HOOKS` of `shell/nightshell.cpp` (three: the includes, the definitions, the registration) replaced by `#if 1` | the same four `test_no_test_hooks` failures; `test_cmake_dist` **passes** | as A |
| A3 | the `!enableNightSnapshot &&` guard removed | `test_a_shell_making_a_snapshot_has_no_hooks` (`js-inproc`); `test_snapshot_image_and_aot_module_have_no_hooks` `[behaviour]` for the `js-inproc` snapshot and AOT module | the list is `nightClassWord nightTestLane nightTestStamp nightTierEnabled`, want `nightTierEnabled` |
| H1 | `nightTestLane` does not compare with the tier | `test_lane_hook_checks_the_marker` (AOT run marked `interpreter`; interpreter run marked `aot`) | `AssertionError: 0 == 0 : interpreter` |
| H2 | a missing marker means "interpreter" | the same test (`marker=None`) | `AssertionError: 0 == 0 : interpreter` |
| H6 | only "compiled but not active" is checked | the same test (AOT run marked `interpreter`) | `AssertionError: 0 == 0 : interpreter` |
| H3 | `nightClassWord` returns 0 | fixture, AOT lane and baseline | `Error: nightTestStamp: (obj, layoutId, ...)` (the row read from the word is no row) |
| H4 | the eight-argument form calls the stamp helper | fixture, AOT and baseline | `test-hooks.js:103` `got 196611, expected 131073` |
| H5 | the four-argument form calls nothing | fixture, **baseline only** (under MIR the word is already published and the stamp changes nothing) | `:90` `got 2148663303, expected 131076` |
| H8 | **no range check**: arguments converted with wrapping, no integer test | fixture, AOT and baseline | `:58` `got false, expected true: [null,2,131072,3,0,0,0]` (the `NaN` target was accepted) |
| H9 | a `layoutId` that is not installed is accepted | fixture, **interpreter lane** | `:58` `... [60000,2,131072,0,0,0,0]`. In the AOT lane and baseline the fixture passes on this mutant, which proves nothing: there the mutant reads through a null row, undefined behaviour in the mutant, not a refusal |
| H10 | `nFields` not compared with the row | fixture, AOT and baseline | `:58` `... [0,1,131072,3,0,0,0]` |
| H14 | a short `nFields` accepted (revision 2's rule: at most the row's) | fixture, AOT and baseline | `:58` `... [0,1,131072,3,0,0,0]` |
| H11 | keep bits not limited | fixture, AOT and baseline | `:58` `... [0,2,393216,3,0,0,0]` (`SLOTS \| 0x40000`) |
| H11T | `TYPES` keepable again (PR review round 1) | fixture, AOT and baseline | `:58` `... [0,2,65536,3,0,0,0]` (`TYPES`) |
| H11R | `RANGES` keepable again (PR review round 1) | fixture, AOT and baseline | `:58` `... [0,2,1073741824,3,0,0,0]` (`RANGES`) |
| H11N | `CLOSED` not keepable (`kKeep` narrowed to `SLOTS`; PR review round 1) | fixture, AOT and baseline | `:104` `Error: nightTestStamp: ...` (the accepted restamp asks for `SLOTS \| CLOSED`) |
| H9b | a missing row read as a one-field row (PR review round 1, F4) | fixture, **interpreter lane** | `:58` `... [0,1,131072,0,0,0,0]` (row 0, one field, `SLOTS`, no prefix). Before the interpreter-lane case for it was added, the fixture passed on this mutant in every lane |
| H12 | prefixes not checked at all | fixture, AOT and baseline | `:58` `... [0,2,131072,60001,0,0,0]` |
| H15 | a prefix need only be installed (revision 2's rule) | fixture, AOT and baseline | `:58` `... [0,2,131072,4,0,0,0]` (`P`'s row, which is no prefix of `B`'s) |
| H19 | a prefix need not be proper (revision 3's rule: `LayoutRowIsPrefix` alone) | fixture, AOT and baseline | `:58` `... [0,2,131072,1,0,0,0]` (`B`'s own row) |
| H16 | only the target row itself is also accepted as its prefix | fixture, AOT and baseline | `:58` `... [0,2,131072,1,0,0,0]` |
| H17 | only an equal row under another id is also accepted | fixture, AOT and baseline | `:58` `... [2,1,131072,2,0,0,0]` (`A2`'s row as a prefix of `A`'s) |
| H18 | an empty row accepted as a prefix (`!p->empty()` removed) | **nothing: not reachable from JavaScript** | no script can name an installed empty row: the producer never mints one (`likelier/emit.rs:724-726`, `:792-809`, `:849-851`, `:904-906`, `:1437-1456`; one serializer, `wasm/mod.rs:189-199`), and a class without fields gets no layout (measured, and asserted by the fixture). The clause is the compiler's rule and guards against a table that has such a row |
| H13 | the two 16-bit bounds removed (`layoutId < 0xFFFF`, prefix `<= 0xFFFF`), the installed-row checks kept | **nothing: equivalent by construction** | the table parser refuses a table of `0x7FFF` rows or more (`runtime/NightLayoutTable.h:258`, `:308-310`), so every value the bounds refuse is also "not installed". The bounds are kept as the word's width (16 bits for the id). Measured as surviving on revision 2's hook; not run again |

On A and A2 the image's *behaviour* subtests pass and its *bytes* subtests fail: the
snapshot guard already keeps the globals out of a shell that is wizening, so on an image the
byte scan is the observation that catches a leak into `js`, and it is shown doing so alone.
On A3 it is the other way round, for the `js-inproc` image (whose bytes are not scanned).

Every mutant but H13 and H18 is killed; those two cannot be, for the reasons in their rows.
Each row of the acceptance table has its mutant: integers H8, `layoutId` H9, `nFields` H10
and H14, keep bits H11, H11T, H11R and H11N, prefixes H12, H15, H16, H17 and H19. Which run each row is from:

| Rows | Run on |
|---|---|
| H3, H4, H5, H8 to H12, H14 to H19 | revision 4's hook and fixture (the hook's code is the same in revision 5; only its comment changed) |
| A, A2, A3, H1, H2, H6 | revision 3's; the code they change is the same since |
| H13 | revision 2's hook; equivalent by construction, not run again |
| H11, H11T, H11R, H11N, H9b | the PR's head after review round 1 (`/home/user/nm-logs/t-r1-mut-*.log`) |

A2 is mandatory at execution: it is the control for the source guards, which
`test_cmake_dist.py` cannot see. H1, H2 and H6 are killed by the lane-marker test of this
task. After Task 3, run the fixture mutants and record them in two groups: killed by the
fixture (H3, H4, H5, H8 to H12, H14 to H17, H19; H5 in the baseline run, H9 in the
interpreter lane), and not killable (H18 survives, H13 is equivalent), each with the reason
in its row. A survivor outside the second group is a finding.

**Artifacts that carry the hooked shell.** Hosted CI packs `build/bin` (with `js-inproc`)
into the jit-test and jstests shard inputs (`engine-release.yml:200-247`). After this PR
that `js-inproc` has the hooks. These are test inputs for the shard jobs of the same run; no
workflow publishes a NightMonkey binary (the five workflows are `ci`, `engine-release`,
`jit-shards`, `jstests`, `jstests-aot`; none creates a release), and nothing ships
`js-inproc`. If one is ever shipped it is built with the option off (spec `:810-812`).

---

### Task 3: the lane marker, the presence check, the fixture, the smoke exclusion, the build lines

**Design.**

- `scripts/run-night-tests.sh` exports `NIGHT_TEST_LANE=aot` or `interpreter` once, from the
  variable that already decides the lane, so the normal run (`:64`) and the `--dump-mir` run
  (`:67`) both carry it. A value in the caller's environment is overwritten.
- `nightTestLane()` (Task 2) returns the marker, and throws when it is missing, not one of
  the two values, or disagrees with whether the compiled tier is active, in either direction
  (delta 4). With `NIGHT_WARMUP` above 0 the tier is not active when the script starts, so
  the AOT lane's call throws: that fails closed, and the hook's comment says so.
- Before the first test the runner runs the shell once (`-e`, interpreter, about 0.1 s) and
  requires **exit status 0 and** exactly the line `night-test-hooks: present` (round 1, M1);
  otherwise it prints `the shell of <build> has no test hooks: configure it with
  -DNIGHT_TEST_HOOKS=ON` and exits 2.
- **A test declares that it needs the marker** (round 2, M3) with a leading directive line,
  in the runner's existing syntax: `// |night-test| lane-marker=required`. The runner
  accepts the directive, and fails any file that names `nightTestLane` (anywhere, in any
  spelling of the call, also in a comment) without it:
  `FAIL <file>: it names nightTestLane without the directive lane-marker=required`.
  So a missing directive cannot pass.
- **One reading of the directives** (round 3, medium 3). New `scripts/night-test-directives.sh
  FILE` prints a test's directives: its leading `// |night-test|` lines up to the first
  other line, with a CR line end removed (what the runner's loop did inline). The runner
  reads them from it and the smoke asks it too, so a CRLF test and a directive further down
  the file mean the same in both: the first is declared, the second is not a directive.
  **A reader that fails stops the run** (round 4): both consumers call it as `bash
  .../night-test-directives.sh FILE` (no dependence on the file's mode), capture its output
  once per file, and on a nonzero status print `<script>: cannot read the directives of
  <file>` and exit 2. Neither reads it through a process substitution or a pipe, where a
  missing reader or a failing `awk` would look like a test without directives: every
  `mir-has`, `mir-lacks` and `setpref` gone, and a declared probe back in the smoke. The
  smoke matches the captured text with `case`, so there is no `grep -q` to close a pipe
  early.
- `scripts/run-aot-differential.sh smoke` leaves out every night test that has that
  directive and prints one line per file,
  `run-aot-differential: not compared, it needs the night-test lane marker: <path>` (round
  1, M3). Without that, such a test throws the same error in both lanes and is recorded as
  `same`: coverage that is not there. The fixture stays mandatory where it means something:
  every `scripts/run-night-tests.sh` run executes it (the file is in no
  `tests/night-tests-excludes-*.txt`), in the interpreter lane, the default MIR lane,
  `--pipeline baseline` and `--pipeline mir --mir-stress 3`. A file that declares the
  directive and never calls `nightTestLane` is left out of the smoke as well, with its line
  printed: harmless and visible.

**Red commit** (`test: the night-test runner marks the lane and needs the test hooks`):

1. `scripts/tests/test_run_night_tests.py`. The fakes answer the probe (`HOOKS_PROBE`); without
   that line 8 of the 10 existing tests fail under the presence check (measured):

````diff
--- a/scripts/tests/test_run_night_tests.py
+++ b/scripts/tests/test_run_night_tests.py
@@ -7,6 +7,11 @@ import unittest
 from pathlib import Path
 
 
+# A fake shell's answer to the runner's question whether the shell has the
+# test hooks (`-e <script>`, before the first test): it says it has.
+HOOKS_PROBE = '[ "$1" = -e ] && { echo "night-test-hooks: present"; exit 0; }\n'
+
+
 class NightTestHarnessTests(unittest.TestCase):
     def setUp(self):
         self.directory = tempfile.TemporaryDirectory()
@@ -14,15 +19,13 @@ class NightTestHarnessTests(unittest.TestCase):
         self.root = Path(self.directory.name)
         (self.root / "scripts").mkdir()
         (self.root / "tests/jit-test").mkdir(parents=True)
-        shutil.copyfile(
-            Path(__file__).resolve().parents[1] / "run-night-tests.sh",
-            self.root / "scripts/run-night-tests.sh",
-        )
+        for script in ("run-night-tests.sh", "night-test-directives.sh"):
+            shutil.copy(Path(__file__).resolve().parents[1] / script, self.root / "scripts" / script)
 
     def shell(self):
         wrapper = self.root / "build/bin/inproc-shell.sh"
         wrapper.parent.mkdir(parents=True, exist_ok=True)
-        wrapper.write_text('#!/usr/bin/env bash\nexec bash "$@"\n')
+        wrapper.write_text('#!/usr/bin/env bash\n' + HOOKS_PROBE + 'exec bash "$@"\n')
         wrapper.chmod(0o755)
 
     def run_harness(self):
@@ -86,7 +89,7 @@ class NightTestHarnessTests(unittest.TestCase):
         wrapper = self.root / "build/bin/inproc-shell.sh"
         wrapper.parent.mkdir(parents=True, exist_ok=True)
         wrapper.write_text(
-            "#!/usr/bin/env bash\n"
+            "#!/usr/bin/env bash\n" + HOOKS_PROBE +
             '[ "${NIGHT_OPTIONS:-}" = --dump-mir ] && printf \'%s\\n\' "$NIGHT_DUMP"\n'
             'exit 0\n')
         wrapper.chmod(0o755)
@@ -135,13 +138,92 @@ class NightTestHarnessTests(unittest.TestCase):
         self.directive_shell("func @s1 {}")
         wrapper = self.root / "build/bin/inproc-shell.sh"
         wrapper.write_text(
-            "#!/usr/bin/env bash\n"
+            "#!/usr/bin/env bash\n" + HOOKS_PROBE +
             '[ "${NIGHT_OPTIONS:-}" = --dump-mir ] && { echo func @s1; exit 3; }\n'
             "exit 0\n")
         bad = self.run_directives("// |night-test| mir-lacks=js.rt.initprop\n")
         self.assertNotEqual(bad.returncode, 0)
         self.assertIn("--dump-mir run failed", bad.stdout)
 
+    def logging_shell(self, probe_answer):
+        # Logs the lane marker and whether the run is the hooks probe, the
+        # --dump-mir run or a test; answers the probe with `probe_answer`.
+        wrapper = self.root / "build/bin/inproc-shell.sh"
+        wrapper.parent.mkdir(parents=True, exist_ok=True)
+        wrapper.write_text(
+            "#!/usr/bin/env bash\n"
+            'kind=test; [ "$1" = -e ] && kind=probe; [ "${NIGHT_OPTIONS:-}" = --dump-mir ] && kind=dump\n'
+            'echo "$kind lane=${NIGHT_TEST_LANE-unset} off=${NIGHT_INPROCESS_OFF-unset}" >> "$NIGHT_LOG"\n'
+            f'[ "$kind" = probe ] && {{ {probe_answer}; }}\n'
+            '[ "$kind" = dump ] && echo "func @s1 { init_field }"\n'
+            "exit 0\n")
+        wrapper.chmod(0o755)
+        self.log = self.root / "log"
+        self.log.write_text("")
+        self.env = {"NIGHT_LOG": str(self.log), "PATH": "/usr/bin:/bin"}
+
+    def test_lane_marker_reaches_every_shell_run(self):
+        self.logging_shell('echo "night-test-hooks: present"; exit 0')
+        cases = (
+            ({}, ["probe lane=aot off=1", "test lane=aot off=unset", "dump lane=aot off=unset"]),
+            ({"NIGHT_INPROCESS_OFF": "0", "NIGHT_TEST_LANE": "interpreter"},
+             ["probe lane=aot off=1", "test lane=aot off=0", "dump lane=aot off=0"]),
+            ({"NIGHT_INPROCESS_OFF": "1", "NIGHT_TEST_LANE": "aot"},
+             ["probe lane=interpreter off=1", "test lane=interpreter off=1"]),
+        )
+        for extra, runs in cases:
+            with self.subTest(extra=extra):
+                self.log.write_text("")
+                self.env = {**self.env, **extra}
+                ok = self.run_directives("// |night-test| mir-has=init_field\n")
+                self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
+                self.assertEqual(self.log.read_text().splitlines(), runs)
+                for name in extra:
+                    del self.env[name]
+
+    def test_a_lane_marker_test_must_declare_it(self):
+        self.logging_shell('echo "night-test-hooks: present"; exit 0')
+        declared = "// |night-test| lane-marker=required\n"
+        for body in ("nightTestLane();\n", "nightTestLane ();\n", "// see nightTestLane\n"):
+            with self.subTest(body=body):
+                self.log.write_text("")
+                bad = self.run_directives(body)
+                self.assertEqual(bad.returncode, 1, bad.stdout + bad.stderr)
+                self.assertIn("FAIL tests/jit-test/d.js: it names nightTestLane without the directive "
+                              "lane-marker=required", bad.stdout)
+                self.assertEqual(self.log.read_text().splitlines(), ["probe lane=aot off=1"])
+                ok = self.run_directives(declared + body)
+                self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
+        # A reader that fails stops the run: it does not mean "no directives".
+        reader = self.root / "scripts/night-test-directives.sh"
+        text = reader.read_text()
+        reader.write_text("echo '// |night-test| lane-marker=required'\nexit 1\n")
+        broken = self.run_directives(declared + "nightTestLane();\n")
+        self.assertEqual(broken.returncode, 2, broken.stdout + broken.stderr)
+        self.assertIn("run-night-tests: cannot read the directives of tests/jit-test/d.js", broken.stderr)
+        self.assertNotIn("night tests:", broken.stdout)
+        reader.write_text(text)
+        crlf = self.run_directives("// |night-test| lane-marker=required\r\nnightTestLane();\r\n")
+        self.assertEqual(crlf.returncode, 0, crlf.stdout + crlf.stderr)
+        # The directive has one value, and counts only among the leading lines.
+        self.assertEqual(self.run_directives("// |night-test| lane-marker=maybe\n").returncode, 2)
+        self.assertEqual(self.run_directives("var x;\n" + declared + "nightTestLane();\n").returncode, 1)
+
+    def test_shell_without_test_hooks_stops_before_the_first_test(self):
+        # Each answer is a shell that cannot be shown to have the hooks: it
+        # says it has none, says nothing, fails, says more than the line, or
+        # says the line and fails.
+        for answer in ('echo "night-test-hooks: absent"; exit 0', "exit 0", "exit 3",
+                       'echo "night-test-hooks: present"; echo ReferenceError; exit 0',
+                       'echo "night-test-hooks: present"; exit 3'):
+            with self.subTest(answer=answer):
+                self.logging_shell(answer)
+                bad = self.run_directives("")
+                self.assertEqual(bad.returncode, 2, bad.stdout + bad.stderr)
+                self.assertIn("-DNIGHT_TEST_HOOKS=ON", bad.stderr)
+                self.assertNotIn("night tests:", bad.stdout)
+                self.assertEqual(self.log.read_text().splitlines(), ["probe lane=aot off=1"])
+
     def test_unknown_directive_is_a_setup_failure(self):
         self.directive_shell("func @s1 {}")
         bad = self.run_directives("// |night-test| mir-lack=x\n")
````

2. new `scripts/tests/test_run_aot_differential.py`:

````python
"""scripts/run-aot-differential.sh smoke: which night tests it compares.

A test that declares `// |night-test| lane-marker=required` calls
nightTestLane(), which needs the marker only scripts/run-night-tests.sh sets;
here it would throw the same error in both lanes and count as agreeing. The
smoke run leaves it out and says so.
"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]


class SmokeCorpusTests(unittest.TestCase):
    def test_a_lane_marker_test_is_left_out_and_named(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for d in ("scripts", "build/bin", "tests/differential/corpus", "tests/jit-test/night"):
                (root / d).mkdir(parents=True)
            for script in ("run-aot-differential.sh", "night-test-directives.sh"):
                shutil.copy(REPO / "scripts" / script, root / "scripts" / script)
            # The comparison itself is replaced: it lists the files it is given.
            (root / "scripts/aot-differential.py").write_text(
                "import sys\nif sys.argv[1] == 'files':\n    print('\\n'.join(['compared:'] + sys.argv[3:]))\n")
            wrapper = root / "build/bin/inproc-shell.sh"
            wrapper.write_text("#!/usr/bin/env bash\nexit 0\n")
            wrapper.chmod(0o755)
            (root / "tests/aot-differential-allow.txt").write_text("")
            night = root / "tests/jit-test/night"
            (night / "plain.js").write_text("assertEq(1, 1);\n")
            (night / "probe.js").write_text(
                "// |night-test| setpref=a.b=true\n// |night-test| lane-marker=required\nnightTestLane ();\n")
            # The directive is read as the runner reads it: a CR line end is
            # not part of it,
            (night / "crlf.js").write_text("// |night-test| lane-marker=required\r\nnightTestLane();\r\n")
            # and it counts only in the leading block, as a whole line.
            (night / "late.js").write_text("var x;\n// |night-test| lane-marker=required\n")
            (night / "words.js").write_text(
                "// |night-test| setpref=note=// |night-test| lane-marker=required\n"
                "// nightTestLane() and // |night-test| lane-marker=required, in prose\n")
            run = subprocess.run(["bash", root / "scripts/run-aot-differential.sh", "smoke", root / "build"],
                                 capture_output=True, text=True, check=False)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            lines = run.stdout.splitlines()
            self.assertEqual([l for l in lines if l.startswith("run-aot-differential: not compared")],
                             ["run-aot-differential: not compared, it needs the night-test lane marker: night/" + n
                              for n in ("crlf.js", "probe.js")])
            compared = lines[lines.index("compared:") + 1:]
            compared = [l for l in compared if l.startswith(str(root))]
            self.assertEqual(compared, [str(root / "tests/differential/corpus"), str(night / "late.js"),
                                        str(night / "plain.js"), str(night / "words.js")])
            # A reader that fails stops the run: it does not mean "not declared".
            (root / "scripts/night-test-directives.sh").write_text(
                "echo '// |night-test| lane-marker=required'\nexit 1\n")
            run = subprocess.run(["bash", root / "scripts/run-aot-differential.sh", "smoke", root / "build"],
                                 capture_output=True, text=True, check=False)
            self.assertEqual(run.returncode, 2, run.stdout + run.stderr)
            self.assertIn("run-aot-differential: cannot read the directives of night/crlf.js", run.stderr)
            self.assertNotIn("compared", run.stdout)

    def test_the_checked_in_probe_fixture_is_one(self):
        lines = (REPO / "tests/jit-test/night/test-hooks.js").read_text().splitlines()
        self.assertIn("// |night-test| lane-marker=required", lines[:2])


if __name__ == "__main__":
    unittest.main()
````

3. `scripts/tests/test_no_test_hooks.py` gets `import re`, `REPO = Path(__file__).resolve().parents[2]`
   and its sixth test, the runner's real question in the real shell (round 2, M2):

````python
    def test_the_runners_question_needs_every_hook(self):
        """The script scripts/run-night-tests.sh asks the shell with, run in
        the real shell: yes with all three globals, no with any one gone."""
        if not hooks_on():
            self.skipTest("NIGHT_TEST_HOOKS is OFF in this build: no hook to check")
        question = re.search(r"^hooks='(.*)'$", (REPO / "scripts/run-night-tests.sh").read_text(), re.M)[1]
        self.assertEqual(self.run_module(BIN / "js-inproc", "-e", question), "night-test-hooks: present")
        for name in GLOBALS:
            with self.subTest(without=name):
                self.assertEqual(self.run_module(BIN / "js-inproc", "-e", f"delete globalThis.{name}; {question}"),
                                 "night-test-hooks: absent")
````

4. new `tests/jit-test/night/test-hooks.js`. Every stamp uses what compiled code would pass
   (round 2, M1): the constructor's own row with its field count, after the last field; and
   for the restamp a real prefix pair, `A`'s row `[a]` and `B`'s row `[a, b]`, on an `A`
   that was given `b` (the add keeps its stamp: measured `0x30003` before and after).
   Every refusal is that accepted restamp with one argument changed, and asserts the
   exception **and** the unchanged word; among them a short and a long `nFields`, an
   installed row that is not a prefix (`P`'s), `B`'s own row as its own prefix, and, with
   `A`'s row as the target, the equal row of a second class `A2` (measured: `A` and `A2`
   get different ids for the same field list: words `0x30003` and `0xb0002`). There is no
   empty-row refusal: a class without fields gets no layout (measured: its instances' word
   is 0 in both pipelines, and the fixture asserts it), so a script has no installed empty
   row to name; the `!p->empty()` clause stands as the compiler's rule and its mutant (H18)
   cannot be killed from JavaScript. That no empty row is minted follows from the producer,
   not only from this measurement: every place that makes a layout row skips an empty one
   (`compiler/src/likelier/emit.rs:724-726`, `:737-757` (an extension is longer than its
   nonempty base), `:792-809` ("No layout/stamp rows are minted"), `:849-851`, `:904-906`,
   `:1437-1456`), and both drivers serialize the table through the one
   `serialize_layout_table` (`wasm/mod.rs:189-199`; `wasm/inprocess.rs:493`,
   `nightmonkey/src/main.rs:636`). The fixture's assertion is the run-time check of that. The stamp form's success depends on the
   tier, and the fixture asserts each case: where the constructor still holds the sentinel
   after its last field (the baseline pipeline, measured `0x80120007`) the own row is
   stamped; where the row was already published at the last field (MIR) the helper leaves
   the word alone. In the interpreter lane nothing is installed, so the refusals there show
   only that (round 2, low 1):

````js
// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
//
// The test-only shell globals of a -DNIGHT_TEST_HOOKS=ON build (shell/nightshell.cpp):
// nightTestLane, nightClassWord, nightTestStamp.
const SENTINEL = 0x80000000, SLOTS = 0x20000;
const key = w => (w >>> 18) & 0xfff, id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;

const lane = nightTestLane();
assertEq(lane === "aot" || lane === "interpreter", true);
const aot = lane === "aot";

var last = 0, foreign = 0, own = 0, rowA = 0, rowP = 0;
class P {
  x = 0;
  y = -1;
  constructor(a, probe) {
    this.z = a;
    if (probe) {
      // After the last field: still under the sentinel where the tier stamps
      // at the return (baseline), already stamped where it publishes at the
      // last field (MIR).
      last = nightClassWord(this);
      if (aot) {
        // A's row is not this allocation's: the stamp helper refuses.
        nightTestStamp(this, rowA, 1, SLOTS);
        foreign = nightClassWord(this);
        // Its own row: the helper stamps a word that is still constructing.
        nightTestStamp(this, rowP, 3, SLOTS);
        own = nightClassWord(this);
      }
    }
  }
}
class A { constructor(a) { this.a = a; } }
class A2 { constructor(a) { this.a = a; } }
class B { constructor(a, b) { this.a = a; this.b = b; } }
var p, q, bare, r, s;
for (var i = 0; i < 300; i++) { p = new P(i, false); bare = q; q = new A(i); r = new B(i, i); s = new A2(i); }
const wp = nightClassWord(p), wr = nightClassWord(r), ws = nightClassWord(s);
rowA = id(nightClassWord(q)) - 1;
rowP = id(wp) - 1;
const rowB = id(wr) - 1;
new P(1, true);
// `q` gets B's second field: its row [a] is a prefix of B's [a, b], and the
// add keeps its stamp.
q.b = 5;
const wq = nightClassWord(q);

// What nightTestStamp refuses: it throws and the word stays as it was. In the
// AOT lane each call is the accepted restamp below with one argument changed.
// In the interpreter lane nothing is installed and the row ids read from the
// (zero) words are -1, so every call is refused for that alone.
function refused(...args) {
  var threw = false;
  try { nightTestStamp(...args); } catch (e) { threw = true; }
  assertEq(threw, true, JSON.stringify(args.slice(1)));
  assertEq(nightClassWord(q), wq);
}
const good = [rowB, 2, SLOTS, id(wq), 0, 0, 0];
const change = (i, v) => good.map((g, k) => k === i ? v : g);
for (var bad of [-1, NaN, 1.5, 2 ** 32 + Math.max(rowB, 0), 0xffff, 60000, "1", undefined]) refused(q, ...change(0, bad));
// Not the row's field count: short, long, wrapped.
for (var bad of [-1, 1.5, 1, 3, 17, 2 ** 32 + 2]) refused(q, ...change(1, bad));
for (var bad of [-1, SLOTS + 0.5, SLOTS | SENTINEL, SLOTS | 0x40000, SLOTS | 1, 2 ** 32 + SLOTS]) refused(q, ...change(2, bad));
// Not a row, or not a proper prefix of the target row: P's row, and B's own.
for (var bad of [-1, 1.5, 60001, 0x10000, 2 ** 32 + id(wq), id(wp), id(wr)]) refused(q, ...change(3, bad));
// A2's row has A's fields under another id: equal, so not a proper prefix.
refused(q, rowA, 1, SLOTS, id(ws), 0, 0, 0);
// (No empty row to try: a class without fields gets no layout.)
refused(q, rowB);
refused(q, rowB, 2, SLOTS, 0);
refused(1, rowB, 2, SLOTS);
var threw = false;
try { nightClassWord(1); } catch (e) { threw = true; }
assertEq(threw, true);

if (aot) {
  // Finished instances: a stamped id and SLOTS; four classes, four ids.
  for (var w of [wp, wq, wr, ws]) assertEq(!constructing(w) && id(w) !== 0 && (w & SLOTS) !== 0, true);
  assertEq(new Set([id(wp), id(wq), id(wr), id(ws)]).size, 4);
  assertEq(nightClassWord(new (class { constructor() {} })()), 0);
  // The stamp helper in the constructor: never the foreign row; its own row
  // exactly when the word was still constructing.
  assertEq(foreign, last);
  if (constructing(last)) {
    assertEq(key(last), id(wp));
    assertEq(id(last), 0b111);
    assertEq(own >>> 0, (id(wp) | SLOTS) >>> 0);
  } else {
    assertEq(id(last), id(wp));
    assertEq(own, last);
  }
  // The restamp helper: through a prefix id it advances, keeping the kept
  // bits; not without the prefix, and not an object without the slots.
  nightTestStamp(q, rowB, 2, SLOTS, 0, 0, 0, 0);
  assertEq(nightClassWord(q), wq);
  const wbare = nightClassWord(bare);
  nightTestStamp(bare, ...good);
  assertEq(nightClassWord(bare), wbare);
  nightTestStamp(q, ...good);
  assertEq(nightClassWord(q), id(wr) | SLOTS);
  assertEq(q.a + q.b, 304);
} else {
  for (var v of [last, foreign, own, wp, wq, wr, ws]) assertEq(v, 0);
  refused(q, ...good);
}
````

Red, feature absent (measured unless marked):

- `python3 -m unittest scripts/tests/test_run_night_tests.py`: `Ran 13 tests`, failures in
  `test_a_lane_marker_test_must_declare_it` (derived), in
  `test_lane_marker_reaches_every_shell_run` (three subtests, for example `['test lane=unset
  off=unset', 'dump lane=unset off=unset'] != ['probe lane=aot off=1', 'test lane=aot
  off=unset', 'dump lane=aot off=unset']`) and
  `test_shell_without_test_hooks_stops_before_the_first_test` (five subtests, `0 != 2 : night
  tests: 1 passed, 0 failed`). Record the count (revision 1 measured 7 with four answers and
  without the directive test).
- `test_the_runners_question_needs_every_hook` on the ON build: an error, `TypeError:
  'NoneType' object is not subscriptable` (the runner has no `hooks='...'` line yet; derived).
- `python3 -m unittest scripts/tests/test_run_aot_differential.py`: 1 failure, `Lists differ:
  [] != ['run-aot-differential: not compared, it needs the night-test lane marker:
  night/crlf.js', '... night/probe.js']` (measured as control X1 below, which is the same
  state);
  `test_the_checked_in_probe_fixture_is_one` passes once the fixture is committed.
- `scripts/run-night-tests.sh "$B"` on Task 2's ON build: exit 2 in both lanes with `unknown
  night-test directive in tests/jit-test/night/test-hooks.js: // |night-test|
  lane-marker=required` (derived from the base runner, `:60`; the direct run of the fixture
  without a marker prints `Error: nightTestLane: NIGHT_TEST_LANE is not aot or interpreter`
  and exits 3, measured).

**Green commit** (`feat: run-night-tests.sh marks the lane and requires the test hooks; the smoke leaves lane-marker tests out`):

new `scripts/night-test-directives.sh` (its consumers run it with `bash`, so its mode does
not matter; it is committed executable like the other scripts):

````bash
#!/usr/bin/env bash
# usage: night-test-directives.sh TEST.js
#
# The directives of a night test: its leading `// |night-test| key=value`
# lines, up to the first other line, with a CR line end removed. The one
# reading of them, for scripts/run-night-tests.sh (which owns what each
# directive means) and scripts/run-aot-differential.sh.
awk '{ sub(/\r$/, "") } !/^\/\/ \|night-test\|/ { exit } { print }' "$1"
````

````diff
--- a/scripts/run-night-tests.sh
+++ b/scripts/run-night-tests.sh
@@ -35,6 +35,21 @@ if [ ! -s "$tests" ]; then
   echo "no regression tests found in $here/tests/jit-test" >&2
   exit 2
 fi
+# The lane, for nightTestLane() in the tests (shell/nightshell.cpp): set here,
+# on every shell run below, and checked there against what the shell did.
+if [ "${NIGHT_INPROCESS_OFF:-0}" = 1 ]; then
+  export NIGHT_TEST_LANE=interpreter
+else
+  export NIGHT_TEST_LANE=aot
+fi
+# The tests use the shell's test-only globals; ask the shell once. Only a
+# run that succeeds and prints exactly the line is a yes.
+hooks='print(["nightClassWord", "nightTestStamp", "nightTestLane"].every(n => typeof this[n] === "function") ? "night-test-hooks: present" : "night-test-hooks: absent")'
+if ! answer=$(NIGHT_INPROCESS_OFF=1 "$build/bin/inproc-shell.sh" -e "$hooks" 2>&1) ||
+    [ "$answer" != "night-test-hooks: present" ]; then
+  echo "the shell of $build has no test hooks: configure it with -DNIGHT_TEST_HOOKS=ON" >&2
+  exit 2
+fi
 fail=0
 pass=0
 skipped=0
@@ -48,19 +63,33 @@ while IFS= read -r -d '' t; do
   # the file when the AOT lane's --dump-mir output (the default pipeline, not
   # the lane's NIGHT_OPTIONS) lacks or contains TEXT. A dump with no function
   # in it fails too, so an empty dump cannot satisfy mir-lacks.
+  # lane-marker=required declares that the test calls nightTestLane(), which
+  # needs this runner (scripts/run-aot-differential.sh leaves such a test
+  # out); a file that names nightTestLane without it fails.
+  marker=0
   args=()
   lacks=()
   has=()
+  # A reader that fails is not a test without directives.
+  if ! directives=$(bash "$here/scripts/night-test-directives.sh" "$t"); then
+    echo "run-night-tests: cannot read the directives of ${t#$here/}" >&2
+    exit 2
+  fi
   while IFS= read -r line; do
-    line=${line%$'\r'}
     case $line in
+      "") ;; # no directive at all: the here-string's one empty line
       "// |night-test| mir-has="*) has+=("${line#*mir-has=}") ;;
       "// |night-test| setpref="*) args+=("--setpref=${line#*setpref=}") ;;
       "// |night-test| mir-lacks="*) lacks+=("${line#*mir-lacks=}") ;;
-      "// |night-test|"*) echo "unknown night-test directive in ${t#$here/}: $line" >&2; exit 2 ;;
-      *) break ;;
+      "// |night-test| lane-marker=required") marker=1 ;;
+      *) echo "unknown night-test directive in ${t#$here/}: $line" >&2; exit 2 ;;
     esac
-  done < "$t"
+  done <<< "$directives"
+  if [ "$marker" = 0 ] && grep -q 'nightTestLane' "$t"; then
+    echo "FAIL ${t#$here/}: it names nightTestLane without the directive lane-marker=required"
+    fail=$((fail + 1))
+    continue
+  fi
   if out=$("$build/bin/inproc-shell.sh" ${args[@]+"${args[@]}"} "$t" 2>&1); then
     ok=1
     if [ "$((${#lacks[@]} + ${#has[@]}))" -gt 0 ] && [ "${NIGHT_INPROCESS_OFF:-0}" != 1 ]; then
--- a/scripts/run-aot-differential.sh
+++ b/scripts/run-aot-differential.sh
@@ -74,6 +74,25 @@ if [ "$mode" = smoke ]; then
     for s in ${skips[@]+"${skips[@]}"}; do
       if [ "$s" = "$rel" ]; then skip=1; fi
     done
+    # A test that declares it needs the night-test runner's lane marker
+    # (the directive `// |night-test| lane-marker=required`, read as the
+    # runner reads it; nightTestLane() in shell/nightshell.cpp) has no lane
+    # here: it would throw the same error
+    # in both runs and compare equal. Left out, and said so;
+    # scripts/run-night-tests.sh runs it in each lane and fails a test that
+    # names nightTestLane without the directive.
+    # A reader that fails is not a test without the directive.
+    if ! directives=$(bash "$here/scripts/night-test-directives.sh" "$t"); then
+      echo "run-aot-differential: cannot read the directives of $rel" >&2
+      exit 2
+    fi
+    case $'\n'"$directives"$'\n' in
+      *$'\n// |night-test| lane-marker=required\n'*)
+        if [ "$skip" = 0 ]; then
+          echo "run-aot-differential: not compared, it needs the night-test lane marker: $rel"
+          skip=1
+        fi ;;
+    esac
     [ "$skip" = 1 ] || corpus+=("$t")
   done < <(find "$here/tests/jit-test" -name '*.js' -type f -print0 | sort -z)
 fi
````

The two test files copy the reader next to the script they run. That loop (`for script in
(..., "night-test-directives.sh")` in `setUp` of `test_run_night_tests.py` and in the smoke
test) is committed here, with the file it copies; in the red commit each keeps its single
`copyfile`, so the red tests fail for the missing behaviour and not for a missing file.
Both tests exercise a reader that prints the directive and exits 1: the runner and the
smoke must each exit 2 and name the file (round 4). The runner test restores the reader
afterwards and goes on to its CRLF and late-directive cases.

Measured green, on a build with the option ON and this branch's own Rust:

- `test_run_night_tests.py` `Ran 13 ... OK`; `test_run_aot_differential.py` `Ran 2 ... OK`.
- `scripts/run-night-tests.sh`: `night tests: 148 passed, 0 failed` (base: 147) in each of
  the AOT lane (strict), the interpreter lane, `--pipeline baseline --strict-coverage` and
  `--pipeline mir --mir-stress 3 --strict-coverage`. On the OFF build it exits 2 with the
  message before any test.
- `scripts/run-aot-differential.sh smoke`: exit 0; one line `run-aot-differential: not
  compared, it needs the night-test lane marker: night/test-hooks.js`;
  `NIGHT-DIFF-SUMMARY tests=153 same=152 mismatch=1 nondeterministic=0 timeout=0 allowed=1
  failing=0` (46 s).

What the fixture pins. Measured words (AOT lane): `P` after its last field, default
pipeline `0xb0004` (the row is already published, so the own-row stamp leaves it alone);
under `--pipeline baseline` `0x80120007` (still constructing, early key set; the own-row
stamp gives the id with `SLOTS`, `0x20004`, and the finished instance is `0xa0004`); an `A` instance `0x30003`, before and after it
is given `b`; an `A2` instance `0xb0002`; a `B` instance `0xb0001`; the restamped `A` `0x20001` (`B`'s id with `SLOTS`).
Interpreter: all 0. The fixture asserts relations, not these numbers, so it holds in all
four configurations (delta 5). The four-argument form changes a word only under the baseline
pipeline, so that run is where it is shown to do something (mutant H5); hosted CI runs it in
the engine workflow's tier step.

**Controls** (measured; the unit tests against a mutated script):

| # | Mutant | Failed | First diagnostic |
|---|---|---|---|
| N1 | the probe is not run | both new runner tests | `['test lane=aot off=unset', 'dump lane=aot off=unset'] != ['probe lane=aot off=1', ...]` |
| N2 | the probe's exit status is ignored (revision 1's code) | `test_shell_without_test_hooks_stops_before_the_first_test` | `0 != 2 : night tests: 1 passed, 0 failed` (the answer "prints the line, exits 3") |
| N3 | the line is matched anywhere in the answer | the same test | `0 != 2 : night tests: 1 passed, 0 failed` (the answer with a second line) |
| N4 | the probe runs in the caller's lane | both new runner tests | `'probe lane=aot off=unset' ...` |
| N5 | the marker is always `aot` | `test_lane_marker_reaches_every_shell_run` | `['probe lane=aot off=1', 'test lane=aot off=1'] != ['probe lane=interpreter off=1', ...]` |
| N6 | the caller's marker wins | the same test | `['probe lane=interpreter off=1', ...] != ['probe lane=aot off=1', ...]` |
| N7 | a test may name `nightTestLane` without the directive | `test_a_lane_marker_test_must_declare_it` | `0 != 1 : night tests: 1 passed, 0 failed` |
| N8 | only the spelling `nightTestLane()` needs the directive | the same test | `0 != 1 : night tests: 1 passed, 0 failed` (the body `nightTestLane ();`) |
| N9 | any `lane-marker=` value is the directive | the same test | `0 != 2` (`lane-marker=maybe` must be an unknown directive) |
| N10 | the runner reads the file itself, not through the reader | the same test | `0 != 2 : night tests: 1 passed, 0 failed` (the broken reader changes nothing) |
| N11 | the reader's status is not checked (revision 4's code) | the same test | `0 != 2 : night tests: 1 passed, 0 failed` (a reader that prints the directive and exits 1) |
| N12 | the message is printed but the run goes on | the same test | `0 != 2 : night tests: 1 passed, 0 failed` |
| N13 | no case for a test without directives (the here-string's one empty line) | four tests | `2 != 1 : unknown night-test directive in ...` |
| X9 | the smoke does not check the reader's status (revision 4's code) | `test_a_lane_marker_test_is_left_out_and_named` | `0 != 2 : run-aot-differential: not compared, ...: night/crlf.js` |
| X10 | the smoke prints the message and goes on | the same test | `0 != 2` |
| X1 | the smoke has no exclusion | `test_a_lane_marker_test_is_left_out_and_named` | `[] != ['run-aot-differential: not compared, ...']` |
| X2 | excluded by spelling (revision 2's rule) | the same test | names `night/words.js`, want `night/crlf.js` and `night/probe.js` |
| X3 | excluded without saying so | the same test | `[] != ['run-aot-differential: not compared, ...']` |
| X4 | the smoke greps the whole file (revision 3's rule) | the same test | names `night/late.js` (a directive after code) and not `night/crlf.js` |
| X5 | the directive matched within a line | the same test | a third "not compared" line, for `night/words.js` (a `setpref` directive whose value contains the whole string) |
| X6 | the reader keeps the CR | both tests | smoke: `night/crlf.js` is compared; runner: `2 != 0 : unknown night-test directive` |
| X7 | the reader does not stop at the first other line | both tests | smoke: `night/late.js` left out; runner: `0 != 1` (a late directive counted) |
| X8 | the reader prints every line | both tests | runner: `unknown night-test directive in tests/jit-test/d.js: nightTestLane();` |

The runner's real question is also run in the real shell with one hook deleted at a time
(`test_the_runners_question_needs_every_hook`, added to Task 2's file in this task's red
commit): the answer is
`night-test-hooks: absent` for each of the three.

**Docs and CI commit** (`ci: build the hosted test lane with NIGHT_TEST_HOOKS; docs: name the option`):

- `AGENTS.md` Build (`:43-45`) and `README.md` (`:151-153`, the same example): add
  `-DNIGHT_TEST_HOOKS=ON` to the `cmake -S` example. After the `AGENTS.md` block one sentence:
  "`-DNIGHT_TEST_HOOKS=ON` gives the test lane's shell (`js-inproc`) the test-only globals
  that `scripts/run-night-tests.sh` requires; `js`, the snapshot flow's shell, never has them
  (`scripts/tests/test_no_test_hooks.py`). A test that asserts on class words starts with
  `nightTestLane()`, which needs the runner (it throws without its lane marker, and in an
  AOT-lane run with `NIGHT_WARMUP` above 0), and declares it with the leading line
  `// |night-test| lane-marker=required`. A shell that is making a snapshot defines no hook,
  so an image has no hook global; an image made with a hooked `js-inproc` still holds the
  hooks' code and names, and such an image is a test artifact, never shipped."
- `.github/workflows/engine-release.yml:123` and `scripts/check-engine-release.sh:52`: append
  ` -DNIGHT_TEST_HOOKS=ON` to the configure line, the same text in both.

Checks (measured): with both lines changed `scripts/check-engine-release.sh` prints
`check-engine-release: ok`, and `test_check_engine_release.py` is `Ran 29 ... OK`. Control:
with only one of the two lines changed it exits 1 with `step 'Build NightMonkey against the
release' must be exactly:`. Run `actionlint` on the workflow when available.

`jstests.yml` and `jstests-aot.yml` call the same engine workflow, so their `js-inproc` gets
the hooks too: three more own properties on a global that already has `nightTierEnabled`.
If a jstest notices, that is a finding to report.

---

### Task 4: `tools/census-check.py`

**Use.** `census-check.py --op MNEMONIC --count N [--allow-exit SID:PC]... OUTPUT`, where
`OUTPUT` is the combined stdout and stderr of **one** shell run with
`NIGHT_OPTIONS="--mir-exit-census --block-census"` (spec `:845-852`). `N` must be above 0
(a count of 0 would pass a run in which the op never ran).

- Rule 1 (complete join): exactly one `night: census sites N` line, and **N equals the
  number of count lines of every kind but 98** (round 1, H3: that is the emitter's
  accounting, `NightRuntime.cpp:4967-4972`; the kind-98 lines come from a separate vector
  and only for nonzero counts, `:4973-4980`, so they are not part of N. Without this, a
  taken exit's record can be deleted from the output and all three rules still pass);
  **every `(kind, id)` is counted once, of any kind** (round 2, M4: otherwise a deleted
  exit record can be covered by repeating another record of the primary map, leaving N
  right);
  static lines of both kinds; each id has one static line and one count line; every count
  with `n > 0` resolves. A line that starts `night: mir exit`, `night: mir block` or `night:
  census` and cannot be read is a failure, not skipped.
- Rule 2 (no exit): no kind-90 count above 0, except a site named by `--allow-exit`; an
  allowance that matches no taken exit is a failure.
- Rule 3 (the intended path ran): the counts of the blocks whose op list contains the
  mnemonic sum to `N`; no such block is a failure.

Output: one `census: FAIL rule <n>: ...` line per finding, then
`census: ok|FAILED: <E> exit sites, <t> taken (<a> allowed); <b> blocks with <op>, entered <n> times`.
Exit 0 pass, 1 fail, 2 usage.

**Red commit** (`test: census checker rules on recorded and live output`): the fixtures
`tests/fixtures/census/ctor.js` and `exits.js`:

```js
// ctor.js
class P { constructor(a) { this.x = a; this.y = 1; } }
var t = 0;
for (var i = 0; i < 500; i++) t += new P(i).x;
assertEq(t, 124750);
```

```js
// exits.js
class P { constructor(a) { this.x = a; this.y = 1; } }
function run(n) { var t = 0; for (var i = 0; i < n; i++) t += new P(i).x; return t; }
for (var k = 0; k < 4; k++) assertEq(run(500), 124750);
```

and `scripts/tests/test_census_check.py`:

````python
"""tools/census-check.py: every rule passes on a green census and fails alone.

GREEN is recorded: the constructor's static lines and every count of
tests/fixtures/census/ctor.js (500 constructions) run as
  NIGHT_OPTIONS="--mir-exit-census --block-census" build/bin/inproc-shell.sh ctor.js
at 0172c25 (the full output has 2,512 lines; the other functions never ran).
Each failing case is GREEN with one edit. With NIGHT_TEST_BUILD (a built
CMake build directory) the live class runs the same program, and one that
exits, through the built shell, so a change of the census line formats is a
failure here and not a checker that silently reads nothing.
"""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
CHECKER = REPO / "tools/census-check.py"
BUILD = os.environ.get("NIGHT_TEST_BUILD")

GREEN = """\
night: mir block 0 sid#11 b0 const.val guard.unbox.i32
night: mir block 1 sid#11 b2 const.val exit
night: mir exit 0 sid#11 pc 0 Continue
night: mir block 2 sid#11 b1 jump
night: mir block 3 sid#11 b4 frame.store guard.unbox.obj
night: mir block 4 sid#11 b5 guard.ctor
night: mir block 5 sid#11 b7 box init_field
night: mir block 6 sid#11 b6 const.val exit
night: mir exit 1 sid#11 pc 13 Continue
night: mir block 7 sid#11 b8 const.i32 box weaken init_field
night: mir block 8 sid#11 b10 const.val exit
night: mir exit 2 sid#11 pc 24 Continue
night: mir block 9 sid#11 b9 publish_layout return
night: census sites 0
night: census kind 98 id 0 n 500
night: census kind 98 id 2 n 500
night: census kind 98 id 3 n 500
night: census kind 98 id 4 n 500
night: census kind 98 id 5 n 500
night: census kind 98 id 7 n 500
night: census kind 98 id 9 n 500
"""
# The same run with exit 1 taken every time: one record in the primary map,
# which the header counts, and its block's count.
EXIT_TAKEN = GREEN.replace("night: census sites 0\n", "night: census sites 1\nnight: census kind 90 id 1 n 500\n") \
    + "night: census kind 98 id 6 n 500\n"


def check(text, *options):
    with tempfile.TemporaryDirectory() as tmp:
        output = Path(tmp) / "census.txt"
        output.write_text(text)
        result = subprocess.run(
            [sys.executable, CHECKER, *(options or ("--op", "publish_layout", "--count", "500")), output],
            capture_output=True, text=True, check=False)
    return result.returncode, result.stdout.splitlines() + result.stderr.splitlines()


class CensusCheckTests(unittest.TestCase):
    def assert_fails(self, text, *failures, options=()):
        status, lines = check(text, *options)
        self.assertEqual(status, 1, lines)
        self.assertEqual([l for l in lines if l.startswith("census: FAIL ")],
                         ["census: FAIL " + f for f in failures])
        self.assertTrue(lines[-1].startswith("census: FAILED: "), lines)

    def test_green_census_passes(self):
        self.assertEqual(check(GREEN), (0, [
            "census: ok: 3 exit sites, 0 taken (0 allowed); 1 blocks with publish_layout, entered 500 times"]))
        # The named op is the fixture family's: the two field stores.
        self.assertEqual(check(GREEN, "--op", "init_field", "--count", "1000")[0], 0)

    def test_rule_1_unmapped_ids(self):
        # The static line of an active block, then of a taken exit, deleted.
        self.assert_fails(GREEN.replace("night: mir block 3 sid#11 b4 frame.store guard.unbox.obj\n", ""),
                          "rule 1: kind 98 id 3 n 500 has no static line")
        self.assert_fails((EXIT_TAKEN).replace("night: mir exit 1 sid#11 pc 13 Continue\n", ""),
                          "rule 1: kind 90 id 1 n 500 has no static line")

    def test_rule_1_ambiguous_or_unreadable(self):
        self.assert_fails(GREEN + "night: mir block 9 sid#12 b0 publish_layout return\n",
                          "rule 1: two static lines for kind 98 id 9")
        self.assert_fails(GREEN + "night: census kind 98 id 9 n 1\n",
                          "rule 1: two counts for kind 98 id 9",
                          "rule 3: blocks with publish_layout ran 1 times, expected 500")
        self.assert_fails(GREEN + "night: mir exit 3 sid#11 at 30 Continue\n",
                          "rule 1: unreadable census line: night: mir exit 3 sid#11 at 30 Continue")
        status, lines = check(GREEN + GREEN)
        self.assertEqual(status, 1)
        self.assertIn("census: FAIL rule 1: 2 `night: census sites` lines, expected 1 (one census-enabled run)", lines)
        self.assertIn("census: FAIL rule 1: two static lines for kind 90 id 0", lines)

    def test_rule_1_the_header_counts_the_records(self):
        # A taken exit's record deleted, the header left: no rule 2 finding
        # to see, so the record count is what catches it.
        self.assert_fails(EXIT_TAKEN.replace("night: census kind 90 id 1 n 500\n", ""),
                          "rule 1: `night: census sites 1`, but 0 records other than block counts")
        self.assert_fails(GREEN + "night: census kind 90 id 1 n 0\n",
                          "rule 1: `night: census sites 0`, but 1 records other than block counts")
        # One record missing and another given twice: the header's count
        # still fits, so the repeat is what catches it.
        other = "night: census kind 65 id 7 n 3\n"
        two = EXIT_TAKEN.replace("night: census sites 1\n", "night: census sites 2\n" + other)
        self.assertEqual(check(two, "--op", "publish_layout", "--count", "500", "--allow-exit", "11:13")[0], 0)
        self.assert_fails(two.replace("night: census kind 90 id 1 n 500\n", other),
                          "rule 1: two counts for kind 65 id 7")
        # Records of other kinds are counted too; block counts are not.
        self.assertEqual(check(GREEN.replace("night: census sites 0\n",
                                             "night: census sites 1\nnight: census kind 65 id 7 n 3\n"))[0], 0)

    def test_rule_1_no_census(self):
        empty = ["rule 1: 0 `night: census sites` lines, expected 1 (one census-enabled run)",
                 "rule 1: no static `night: mir exit` line", "rule 1: no static `night: mir block` line",
                 "rule 3: no block holds publish_layout"]
        self.assert_fails("", *empty)
        self.assert_fails("42\nnight: tier 3 mir\n", *empty)
        # The counts without their static lines (a run joined with nothing).
        counts = "".join(l + "\n" for l in GREEN.splitlines() if l.startswith("night: census "))
        self.assert_fails(counts, empty[1], empty[2],
                          *[f"rule 1: kind 98 id {i} n 500 has no static line" for i in (0, 2, 3, 4, 5, 7, 9)],
                          empty[3])
        # Only one of the two options was on.
        self.assert_fails("".join(l + "\n" for l in GREEN.splitlines() if " mir exit " not in l), empty[1])

    def test_rule_2_an_exit_was_taken(self):
        self.assert_fails(EXIT_TAKEN, "rule 2: exit 1 sid#11 pc 13 taken 500 times")
        status, lines = check(EXIT_TAKEN, "--op", "publish_layout", "--count", "500",
                              "--allow-exit", "11:13")
        self.assertEqual((status, lines), (0, [
            "census: ok: 3 exit sites, 1 taken (1 allowed); 1 blocks with publish_layout, entered 500 times"]))
        # An allowance for another pc does not cover it, and is itself stale.
        self.assert_fails(EXIT_TAKEN, "rule 2: exit 1 sid#11 pc 13 taken 500 times",
                          "rule 2: --allow-exit 11:24 matched no taken exit",
                          options=("--op", "publish_layout", "--count", "500", "--allow-exit", "11:24"))

    def test_rule_3_the_named_op_ran_the_expected_number_of_times(self):
        self.assert_fails(GREEN.replace("id 9 n 500", "id 9 n 499"),
                          "rule 3: blocks with publish_layout ran 499 times, expected 500")
        self.assert_fails(GREEN.replace("id 9 n 500", "id 9 n 501"),
                          "rule 3: blocks with publish_layout ran 501 times, expected 500")
        self.assert_fails(GREEN.replace("night: census kind 98 id 9 n 500\n", ""),
                          "rule 3: blocks with publish_layout ran 0 times, expected 500")
        self.assert_fails(GREEN, "rule 3: no block holds ctor.stamp",
                          options=("--op", "ctor.stamp", "--count", "500"))
        # A mnemonic is matched whole: `init_field` is not `init_field.x`.
        self.assert_fails(GREEN.replace("box init_field\n", "box init_field.x\n"),
                          "rule 3: blocks with init_field ran 500 times, expected 1000",
                          options=("--op", "init_field", "--count", "1000"))

    def test_usage(self):
        cases = ((("--op", "publish_layout"), "the following arguments are required: --count"),
                 (("--count", "500"), "the following arguments are required: --op"),
                 (("--op", "publish_layout", "--count", "0"), "expected a count above 0, found '0'"),
                 (("--op", "publish_layout", "--count", "500", "--allow-exit", "11"), "expected SID:PC, found '11'"))
        for options, message in cases:
            with self.subTest(options=options):
                status, lines = check(GREEN, *options)
                self.assertEqual(status, 2)
                self.assertIn(message, lines[-1])


@unittest.skipUnless(BUILD, "NIGHT_TEST_BUILD is not set (a built CMake build directory)")
class LiveCensusTests(unittest.TestCase):
    def census(self, program, *options):
        env = {**os.environ, "NIGHT_INPROC_STRICT": "1", "NIGHT_INPROCESS_OFF": "0",
               "NIGHT_OPTIONS": "--mir-exit-census --block-census"}
        run = subprocess.run(
            [Path(BUILD).resolve() / "bin/inproc-shell.sh", REPO / "tests/fixtures/census" / program],
            env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False, timeout=600)
        self.assertEqual(run.returncode, 0, run.stdout[-2000:])
        return check(run.stdout, *options)

    def test_a_constructor_that_never_exits(self):
        status, lines = self.census("ctor.js")
        self.assertEqual(status, 0, lines)
        self.assertRegex(lines[-1], r"^census: ok: [1-9]\d* exit sites, 0 taken \(0 allowed\); "
                                    r"1 blocks with publish_layout, entered 500 times$")
        self.assertEqual(self.census("ctor.js", "--op", "publish_layout", "--count", "499")[0], 1)

    def test_an_exit_that_is_taken(self):
        status, lines = self.census("exits.js", "--op", "publish_layout", "--count", "2000")
        self.assertEqual(status, 1, lines)
        failures = [l for l in lines if l.startswith("census: FAIL ")]
        self.assertEqual(len(failures), 1, lines)
        self.assertRegex(failures[0], r"^census: FAIL rule 2: exit \d+ sid#\d+ pc 40 taken 64 times$")


if __name__ == "__main__":
    unittest.main()
````

Red, feature absent (derived; the tool does not exist): every test fails because
`python3 tools/census-check.py` exits 2 with `can't open file`; without `NIGHT_TEST_BUILD`,
`Ran 10 tests ... FAILED (failures=8, skipped=2)`. `test_usage` fails there too, on its
message, not on the status: Python's own status for a missing script is also 2, so the test
asserts the argparse diagnostic (round 1, M5). This red shows nothing about the rules; the
controls below do.

**Green commit** (`feat: tools/census-check.py`):

````python
#!/usr/bin/env python3
"""Check a MIR exit and block census: no exit was taken, and a named op ran.

Usage: census-check.py --op MNEMONIC --count N [--allow-exit SID:PC]... OUTPUT

OUTPUT is the combined stdout and stderr of ONE js-inproc invocation with
NIGHT_OPTIONS="--mir-exit-census --block-census": its static lines
(`night: mir exit <id> sid#<s> pc <p> <what>`, `night: mir block <id>
sid#<s> <block> <ops...>`) and its counts (`night: census kind <k> id <id>
n <n>`, kind 90 exits, kind 98 blocks) come from the same compilation. Ids
are per compiler process, so the lines of another invocation (a separate
--dump-mir run, say) must not be mixed in.

Fails closed. Rules:
  1. Complete join. One `night: census sites N` line, with N the number of
     count lines of every kind but 98 (the runtime's primary map; block
     counts are printed apart from it); every (kind, id) counted once, of
     any kind; static lines of both kinds; every static id once; every
     exit or block count with n > 0 names exactly one static line.
  2. No exit. No exit count with n > 0, but for the (script, pc) pairs given
     with --allow-exit; an allowance nothing used fails too.
  3. The path ran. The counts of the blocks whose ops include MNEMONIC sum
     to N. A block count says the block was entered, not that it finished,
     so this means something only together with rule 2.
Exit status: 0 pass, 1 a rule failed (one `census: FAIL rule <n>: ...` line
each), 2 usage.
"""

import argparse
import re
import sys

EXIT, BLOCK = 90, 98
STATIC_EXIT = re.compile(r"night: mir exit (\d+) sid#(\d+) pc (\d+) (.+)")
STATIC_BLOCK = re.compile(r"night: mir block (\d+) sid#(\d+) (b\d+)((?: \S+)*)")
COUNT = re.compile(r"night: census kind (\d+) id (\d+) n (\d+)")
SITES = re.compile(r"night: census sites (\d+)")
CLAIMED = ("night: mir exit ", "night: mir block ", "night: census ")


def check(text, op, want, allowed):
    failures = []
    static = {EXIT: {}, BLOCK: {}}
    counts = {EXIT: {}, BLOCK: {}}
    sites = []  # the header's record count, per `night: census sites` line
    primary = 0  # the records the header counts: every kind but the blocks'
    counted = set()  # (kind, id) of every count line, of any kind
    for line in text.splitlines():
        if not line.startswith(CLAIMED):
            continue
        if m := STATIC_EXIT.fullmatch(line):
            kind, ident, record = EXIT, int(m[1]), (int(m[2]), int(m[3]))
        elif m := STATIC_BLOCK.fullmatch(line):
            kind, ident, record = BLOCK, int(m[1]), m[4].split()
        elif m := COUNT.fullmatch(line):
            kind, ident = int(m[1]), int(m[2])
            primary += kind != BLOCK
            if (kind, ident) in counted:
                failures.append(f"rule 1: two counts for kind {kind} id {ident}")
            counted.add((kind, ident))
            if kind in counts:
                counts[kind][ident] = int(m[3])
            continue
        elif m := SITES.fullmatch(line):
            sites.append(int(m[1]))
            continue
        else:
            failures.append(f"rule 1: unreadable census line: {line}")
            continue
        if ident in static[kind]:
            failures.append(f"rule 1: two static lines for kind {kind} id {ident}")
        static[kind][ident] = record
    if len(sites) != 1:
        failures.append(f"rule 1: {len(sites)} `night: census sites` lines, expected 1 (one census-enabled run)")
    elif sites[0] != primary:
        failures.append(f"rule 1: `night: census sites {sites[0]}`, but {primary} records other than block counts")
    for kind, name in ((EXIT, "exit"), (BLOCK, "block")):
        if not static[kind]:
            failures.append(f"rule 1: no static `night: mir {name}` line")
        for ident, n in sorted(counts[kind].items()):
            if n > 0 and ident not in static[kind]:
                failures.append(f"rule 1: kind {kind} id {ident} n {n} has no static line")
    used = set()
    for ident, n in sorted(counts[EXIT].items()):
        where = static[EXIT].get(ident)
        if n == 0 or where is None:
            continue
        if where in allowed:
            used.add(where)
        else:
            failures.append(f"rule 2: exit {ident} sid#{where[0]} pc {where[1]} taken {n} times")
    for sid, pc in sorted(allowed - used):
        failures.append(f"rule 2: --allow-exit {sid}:{pc} matched no taken exit")
    holders = [i for i, ops in static[BLOCK].items() if op in ops]
    got = sum(counts[BLOCK].get(i, 0) for i in holders)
    if not holders:
        failures.append(f"rule 3: no block holds {op}")
    elif got != want:
        failures.append(f"rule 3: blocks with {op} ran {got} times, expected {want}")
    taken = sum(1 for n in counts[EXIT].values() if n > 0)
    summary = (f"{len(static[EXIT])} exit sites, {taken} taken ({len(used)} allowed); "
               f"{len(holders)} blocks with {op}, entered {got} times")
    return failures, summary


def site(text):
    m = re.fullmatch(r"(\d+):(\d+)", text)
    if not m:
        raise argparse.ArgumentTypeError(f"expected SID:PC, found {text!r}")
    return int(m[1]), int(m[2])


def positive(text):
    if not text.isdigit() or int(text) == 0:
        raise argparse.ArgumentTypeError(f"expected a count above 0, found {text!r}")
    return int(text)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("output")
    ap.add_argument("--op", required=True, help="the mnemonic rule 3 counts")
    ap.add_argument("--count", required=True, type=positive, help="how often its blocks must have run")
    ap.add_argument("--allow-exit", action="append", default=[], type=site, metavar="SID:PC")
    args = ap.parse_args()
    with open(args.output) as f:
        failures, summary = check(f.read(), args.op, args.count, set(args.allow_exit))
    for failure in failures:
        print(f"census: FAIL {failure}")
    print(f"census: {'FAILED' if failures else 'ok'}: {summary}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
````

Measured green: `Ran 10 ... OK (skipped=2)` without a build; `Ran 10 ... OK` with
`NIGHT_TEST_BUILD` on the ON build. Live output (both satisfy the header rule): `ctor.js`
gives `census: ok: 663 exit sites, 0 taken (0 allowed); 1 blocks with publish_layout,
entered 500 times` and its header is `night: census sites 0` with nonzero block counts;
`exits.js` gives exactly one finding, `census: FAIL rule 2: exit 5 sid#17 pc 40 taken 64
times`. (`exits.js` reads a top-level `class` binding from a function: each call pays 16
exits at the binding check at pc 40. That is the live rule-2 control, and the reason 1b's
fixtures keep the driver loop at top level or use `var P = class`, delta 6.)

**Controls** (measured; `python3 -m unittest scripts/tests/test_census_check.py` against the
mutated tool; test names without their `test_` prefix):

| # | Mutant | Failed | First diagnostic |
|---|---|---|---|
| C1 | unmapped ids accepted | `rule_1_no_census`, `rule_1_unmapped_ids` | the `has no static line` findings are missing |
| C2 | taken exits not reported | `rule_2_an_exit_was_taken` | `0 != 1 : ['census: ok: 3 exit sites, 1 taken (0 allowed); ...']` |
| C3 | block sum compared with `<` | `rule_3_...` | `0 != 1 : [... entered 501 times']` |
| C4 | block sum not compared | `rule_1_ambiguous_or_unreadable`, `rule_3_...` | the `rule 3: blocks with publish_layout ran 1 times` finding is missing |
| C5 | duplicate static ids accepted | `rule_1_ambiguous_or_unreadable` | `0 != 1 : ['census: ok: ...']` |
| C6 | duplicate count lines accepted | the same, and `rule_1_the_header_counts_the_records` | the `two counts for kind 98 id 9` finding is missing |
| C16 | repeats detected for exit and block counts only (revision 2's code) | `rule_1_the_header_counts_the_records` | `0 != 1 : ['census: ok: ...']` (an exit record replaced by a second `kind 65 id 7`, header unchanged) |
| C7 | two `census sites` lines accepted | the same | `'... 2 night: census sites lines, expected 1 ...' not found` |
| C8 | a stale allowance accepted | `rule_2_an_exit_was_taken` | the `--allow-exit 11:24 matched no taken exit` finding is missing |
| C9 | missing static lines accepted | `rule_1_no_census` | the `no static night: mir exit line` finding is missing |
| C10 | exit status always 0 | six tests | `0 != 1` with a `census: FAILED:` line printed |
| C11 | an allowance covers every exit of its script | `rule_2_an_exit_was_taken` | the `exit 1 sid#11 pc 13 taken 500 times` finding is missing |
| C12 | unreadable lines skipped | `rule_1_ambiguous_or_unreadable` | `0 != 1 : ['census: ok: ...']` |
| C13 | the header's count ignored (revision 1's code) | `rule_1_the_header_counts_the_records` | `0 != 1 : ['census: ok: 3 exit sites, 0 taken ...']` (the taken exit's record deleted) |
| C14 | block counts counted against the header | seven tests, `green_census_passes` first | `(1, ['census: FAIL rule 1: night: census sites ...']) != (0, ['census: ok: ...'])` |
| C15 | `--count 0` accepted | `usage` | `1 != 2` |

**CI commit** (`ci: run the hook scope tests and the census checker on the hosted build`):
new `scripts/test-build-level.py` (the pattern of `scripts/test-guest-tier-options.py build`,
which the workflow already calls):

````python
#!/usr/bin/env python3
"""Run the tests that need a real build, all of them, on one build.

usage: test-build-level.py BUILD_DIR

scripts/tests/test_no_test_hooks.py and test_census_check.py skip what they
cannot run (no NIGHT_TEST_BUILD; a build without NIGHT_TEST_HOOKS). On the
build hosted CI makes nothing may be skipped, so this fails unless exactly
EXPECTED tests ran, none was skipped and all passed (an expected failure
is not a pass either): a suite that did not load, ran nothing or skipped is
not a pass. EXPECTED is a written number on purpose: adding a test without
changing it fails here.
"""

import os
import sys
import unittest
from pathlib import Path

MODULES = ["scripts.tests.test_no_test_hooks", "scripts.tests.test_census_check"]
EXPECTED = 16


def main():
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    os.environ["NIGHT_TEST_BUILD"] = sys.argv[1]
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromNames(MODULES))
    # An expected failure is a test that did not pass: not a pass here.
    failed = len(result.failures) + len(result.errors) + len(result.expectedFailures) + len(result.unexpectedSuccesses)
    ok = failed == 0 and result.testsRun == EXPECTED and not result.skipped
    print(f"build-level tests: {'ok' if ok else 'FAILED'}: ran {result.testsRun} of {EXPECTED}, "
          f"{len(result.skipped)} skipped, {failed} failed")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
````

and a new step in `engine-release.yml`, before "Local regressions" (it may not mention
`cmake`, `check-engine-release.sh:194-198`; it does not):

```yaml
      # The test-only shell globals: absent from js and from every snapshot
      # image, present in the test lane's shell; and the census checker on
      # live output. All of them must run: a skip here is a failure.
      - name: Test hooks scope and census checker
        if: ${{ !cancelled() && steps.build.outcome == 'success' }}
        run: python3 scripts/test-build-level.py build
```

The step's verdict is the script's, taken from the test result object, not from the log
(round 2, M6; revision 2's `! grep skipped` is gone, and with it the nit about a
description line that contains "skipped"). Measured, each on its last line:

| Run | Last line | Exit |
|---|---|---|
| ON build | `build-level tests: ok: ran 16 of 16, 0 skipped, 0 failed` | 0 |
| OFF build (the skip control; run again with revision 5's script) | `build-level tests: FAILED: ran 16 of 16, 2 skipped, 0 failed` | 1 |
| ON build, `EXPECTED` set to 17 (the count control: one test fewer than expected) | `build-level tests: FAILED: ran 16 of 17, 0 skipped, 0 failed` | 1 |
| ON build, one module name misspelt (a suite that does not load) | `build-level tests: FAILED: ran 11 of 16, 0 skipped, 1 failed` | 1 |
| ON build, one test marked `@unittest.expectedFailure` and made to fail (round 3: `wasSuccessful()` counts that as success) | `build-level tests: FAILED: ran 16 of 16, 0 skipped, 1 failed` | 1 |
| no argument | the usage text | 2 |

`EXPECTED = 16` is a written number on purpose: when a test is added to either file it
changes in the same commit, and forgetting it fails the step (it fails closed). In the PR, quote the hosted log's last line of this step. The step runs once
per engine-workflow run: in `ci.yml`'s call (`lane: both`) and in the `jstests.yml` and
`jstests-aot.yml` calls.

---

### Task 5: `tools/diff-facts.py --fail-on-diff`

**Design.** With the flag: exit 1 when either input has no fact rows (an empty file, or
comments and `meta` lines only), when either input gives a `table key` twice (the tool keeps
the last value, so a repeated row could hide a difference; round 1, low 1), or when any
table has a site only in the old dump, only in the new one, or in both with different
values; one `diff-facts: FAIL: ...` line per reason. Otherwise `diff-facts: ok: <tables>
tables, <rows> rows agree` and exit 0. `--table` and `--script` with the flag are a usage
error (exit 2), also with an empty argument (`is not None`). Without the flag nothing
changes: exit 0 whatever is found. `meta` lines are printed, as today, and not compared
(delta 12).

**Red commit** (`test: diff-facts.py --fail-on-diff on identical, differing, repeated and empty dumps`):
fixtures `tests/fixtures/diff-facts/ctor.dump` (the facts dump of `tests/fixtures/census/ctor.js`,
22 lines: header, 2 `meta` lines, 19 rows in 16 tables), `ctor-one-row.dump` (the same with
`ctor_nslots 11 = 3`), `empty.dump` (0 bytes), and `scripts/tests/test_diff_facts.py`:

````python
"""tools/diff-facts.py --fail-on-diff: a facts comparison that can fail.

tests/fixtures/diff-facts/ctor.dump is the --dump-facts output of
tests/fixtures/census/ctor.js at 0172c25; ctor-one-row.dump is it with one
row changed (`ctor_nslots 11 = 3`); empty.dump has no bytes.
"""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
TOOL = REPO / "tools/diff-facts.py"
FIXTURES = REPO / "tests/fixtures/diff-facts"
CTOR, ONE_ROW, EMPTY = (FIXTURES / n for n in ("ctor.dump", "ctor-one-row.dump", "empty.dump"))


def diff(old, new, *options):
    result = subprocess.run([sys.executable, TOOL, old, new, *options],
                            capture_output=True, text=True, check=False)
    return result.returncode, [l for l in result.stdout.splitlines() if l.startswith("diff-facts: ")], result.stderr


class DiffFactsTests(unittest.TestCase):
    def edited(self, edit):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        path = Path(directory.name) / "edited.dump"
        path.write_text(edit(CTOR.read_text()))
        return path

    def test_identical_dumps_pass(self):
        self.assertEqual(diff(CTOR, CTOR, "--fail-on-diff")[:2],
                         (0, ["diff-facts: ok: 16 tables, 19 rows agree"]))

    def test_one_differing_row_fails(self):
        for old, new in ((CTOR, ONE_ROW), (ONE_ROW, CTOR)):
            with self.subTest(old=old.name):
                self.assertEqual(diff(old, new, "--fail-on-diff")[:2],
                                 (1, ["diff-facts: FAIL: ctor_nslots: only-old 0, only-new 0, conflict 1"]))

    def test_a_row_or_a_table_on_one_side_fails(self):
        without_row = self.edited(lambda t: t.replace("arg_types 11:1 = 0x1\n", ""))
        without_table = self.edited(lambda t: t.replace("ctor_publish 11 = 11\n", ""))
        self.assertEqual(diff(CTOR, without_row, "--fail-on-diff")[:2],
                         (1, ["diff-facts: FAIL: arg_types: only-old 1, only-new 0, conflict 0"]))
        self.assertEqual(diff(without_row, CTOR, "--fail-on-diff")[:2],
                         (1, ["diff-facts: FAIL: arg_types: only-old 0, only-new 1, conflict 0"]))
        self.assertEqual(diff(without_table, CTOR, "--fail-on-diff")[:2],
                         (1, ["diff-facts: FAIL: ctor_publish: only-old 0, only-new 1, conflict 0"]))

    def test_an_input_without_rows_fails(self):
        header_only = self.edited(lambda t: "".join(l + "\n" for l in t.splitlines()[:3]))
        for name, path in (("empty.dump", EMPTY), ("edited.dump", header_only)):
            with self.subTest(input=name):
                for old, new in ((path, CTOR), (CTOR, path), (path, path)):
                    status, lines, _ = diff(old, new, "--fail-on-diff")
                    self.assertEqual(status, 1, lines)
                    self.assertIn(f"diff-facts: FAIL: {path} has no fact rows", lines)

    def test_a_row_given_twice_fails(self):
        # The same value twice, and two values (the tool keeps the last, so
        # without this the second pair would compare equal).
        same = self.edited(lambda t: t + "ctor_nslots 11 = 2\n")
        other = self.edited(lambda t: t.replace("ctor_nslots 11 = 2\n", "ctor_nslots 11 = 3\nctor_nslots 11 = 2\n"))
        for path in (same, other):
            for old, new in ((path, CTOR), (CTOR, path)):
                self.assertEqual(diff(old, new, "--fail-on-diff")[:2],
                                 (1, [f"diff-facts: FAIL: {path} gives ctor_nslots 11 twice"]))
        self.assertEqual(diff(CTOR, other)[:2], (0, []))

    def test_filters_are_rejected_in_the_mode(self):
        for option in (("--table", "ctor_nslots"), ("--script", "11"), ("--table", ""), ("--script", "")):
            with self.subTest(option=option):
                status, _, stderr = diff(CTOR, CTOR, "--fail-on-diff", *option)
                self.assertEqual(status, 2)
                self.assertIn("--fail-on-diff compares every table and script", stderr)

    def test_without_the_mode_a_difference_still_only_reports(self):
        self.assertEqual(diff(CTOR, ONE_ROW)[:2], (0, []))
        self.assertEqual(diff(CTOR, ONE_ROW, "--table", "ctor_nslots")[:2], (0, []))


if __name__ == "__main__":
    unittest.main()
````

Red, feature absent (measured on the unchanged tool in revision 1 with six tests:
`failures=8`; with the seventh test more, derived): every subtest that passes
`--fail-on-diff` gets status 2 from argparse (`unrecognized arguments`);
`test_without_the_mode_a_difference_still_only_reports` passes. This shows nothing about the
verdicts; the controls below do.

**Green commit** (`feat: diff-facts.py --fail-on-diff`):

````diff
--- a/tools/diff-facts.py
+++ b/tools/diff-facts.py
@@ -2,9 +2,17 @@
 """Parity diff for --dump-facts output (see likelier/dump.rs).
 
 Usage: diff-facts.py OLD.dump NEW.dump [--table T] [--script SID] [--show N]
+       diff-facts.py OLD.dump NEW.dump --fail-on-diff [--show N]
 
 Reports, per table: sites only-old, only-new, agreeing, conflicting.
 Quality is compared PER SITE, never by aggregate census.
+
+Without --fail-on-diff the exit status is 0 whatever is found. With it the
+status is 1 when an input has no fact rows or gives a row twice, or a table
+has a site only-old, only-new or conflicting (one `diff-facts: FAIL: ...` line each), and 0 with
+a `diff-facts: ok: ...` line otherwise. --table and --script are refused in
+that mode, so a filter cannot empty the comparison. `meta` lines are shown,
+not compared.
 """
 
 import argparse
@@ -15,6 +23,7 @@ from collections import defaultdict
 def parse(path):
     tables = defaultdict(dict)
     meta = {}
+    twice = []  # "table key" given more than once: the last value is used
     with open(path) as f:
         for raw in f:
             line = raw.rstrip("\n")
@@ -28,8 +37,10 @@ def parse(path):
             if table == "meta":
                 meta[key] = val
             else:
+                if key in tables[table]:
+                    twice.append(f"{table} {key}")
                 tables[table][key] = val
-    return meta, tables
+    return meta, tables, twice
 
 
 def site_script(key):
@@ -45,10 +56,16 @@ def main():
     ap.add_argument(
         "--show", type=int, default=0, help="print up to N example keys per bucket"
     )
+    ap.add_argument(
+        "--fail-on-diff", action="store_true",
+        help="exit 1 on any difference, or on an input without fact rows",
+    )
     args = ap.parse_args()
+    if args.fail_on_diff and (args.table is not None or args.script is not None):
+        ap.error("--fail-on-diff compares every table and script: no --table or --script")
 
-    meta_a, a = parse(args.old)
-    meta_b, b = parse(args.new)
+    meta_a, a, twice_a = parse(args.old)
+    meta_b, b, twice_b = parse(args.new)
     print(
         f"old: {args.old} (classes {meta_a.get('n_classes')}, "
         f"cons {meta_a.get('n_cons')})"
@@ -65,6 +82,9 @@ def main():
     hdr = f"{'table':<20} {'only-old':>9} {'only-new':>9} {'agree':>9} {'conflict':>9}"
     print(hdr)
     print("-" * len(hdr))
+    failures = [f"{p} has no fact rows" for p, t in ((args.old, a), (args.new, b)) if not t]
+    failures += [f"{p} gives {row} twice" for p, rows in ((args.old, twice_a), (args.new, twice_b)) for row in rows]
+    agreeing = 0
     for t in names:
         ta, tb = a.get(t, {}), b.get(t, {})
         keys_a, keys_b = set(ta), set(tb)
@@ -80,6 +100,11 @@ def main():
             f"{t:<20} {len(only_a):>9} {len(only_b):>9} "
             f"{len(agree):>9} {len(conflict):>9}"
         )
+        agreeing += len(agree)
+        if only_a or only_b or conflict:
+            failures.append(
+                f"{t}: only-old {len(only_a)}, only-new {len(only_b)}, conflict {len(conflict)}"
+            )
         if args.show:
             for label, keys in (
                 ("only-old", only_a),
@@ -92,7 +117,13 @@ def main():
                     else:
                         src = ta if label == "only-old" else tb
                         print(f"    {label} {t} {k}: [{src[k]}]")
-    return 0
+    if not args.fail_on_diff:
+        return 0
+    for failure in failures:
+        print(f"diff-facts: FAIL: {failure}")
+    if not failures:
+        print(f"diff-facts: ok: {len(names)} tables, {agreeing} rows agree")
+    return 1 if failures else 0
 
 
 if __name__ == "__main__":
````

Measured green: `Ran 7 ... OK`.

**Controls** (measured from the green suite, after the table count in the "identical" test
was corrected to 16; test names without `test_`):

| # | Mutant | Failed | First diagnostic |
|---|---|---|---|
| D1 | always exit 0 | `a_row_given_twice_fails`, `a_row_or_a_table_on_one_side_fails`, `an_input_without_rows_fails`, `one_differing_row_fails` | `(0, ['diff-facts: FAIL: ... twice']) != (1, [...])` |
| D2 | empty inputs accepted | `an_input_without_rows_fails` | `'diff-facts: FAIL: .../empty.dump has no fact rows' not found` |
| D3 | only the old input checked for rows | the same | the same line, for the new input |
| D4 | conflicts ignored | `one_differing_row_fails` | `(0, ['diff-facts: ok: 16 tables, 18 rows agree']) != (1, ['diff-facts: FAIL: ctor_nslots: only-old 0, only-new 0, conflict 1'])` |
| D5 | only-new ignored | `a_row_or_a_table_on_one_side_fails` | `(0, ['diff-facts: ok: ...']) != (1, ['... arg_types: only-old 0, only-new 1, conflict 0'])` |
| D6 | only-old ignored | the same | `... != (1, ['... arg_types: only-old 1, only-new 0, conflict 0'])` |
| D7 | filters accepted with the flag | `filters_are_rejected_in_the_mode` | `0 != 2` |
| D8 | `--script` accepted with the flag | the same | `0 != 2` |
| D9 | the mode is on without the flag | `a_row_given_twice_fails`, `without_the_mode_a_difference_still_only_reports` | `(1, [...]) != (0, [])` |
| D10 | an empty filter argument accepted (revision 1's truthiness test) | `filters_are_rejected_in_the_mode` | `0 != 2` |
| D11 | a row given twice accepted | `a_row_given_twice_fails` | `(0, ['diff-facts: ok: 16 tables, 19 rows agree']) != (1, ['diff-facts: FAIL: ... gives ctor_nslots 11 twice'])` |
| D12 | only the old input checked for repeats | the same | the same |

---

## Verification (maps to AGENTS.md "Verification")

Machine: 4 cores, 15 GB RAM; one heavy job at a time. Every command prints its own exit
status; with a pipe, `set -o pipefail` or `${PIPESTATUS[0]}`.

**Disk.** Check `df -h /home/user` before each build. A full CMake build directory is about
1.9 GB plus its cargo directory; a debug `cargo test` target is about 1.6 GB.

```sh
cd /home/user/nightmonkey/.worktrees/pr-t
R=/home/user/nm-engine/rel161-5
BASE=/home/user/nm-engine/build-prk        # the matched base, see delta 11: confirm it, or build 0172c25
B=/home/user/nm-engine/build-prt           # this branch, NIGHT_TEST_HOOKS=ON
BOFF=/home/user/nm-engine/build-prt-off    # this branch, option off
L=/home/user/nm-logs/pr-t; mkdir -p "$L"
```

**Rust** (all four):

```sh
cargo fmt --all -- --check                                     > "$L/fmt.log" 2>&1;    echo "exit $?"
cargo check --workspace --locked                               > "$L/check.log" 2>&1;  echo "exit $?"
cargo test --workspace --locked                                > "$L/test.log" 2>&1;   echo "exit $?"
cargo clippy --workspace --all-targets --locked -- -D warnings > "$L/clippy.log" 2>&1; echo "exit $?"
grep -E '^test result' "$L/test.log"
```

`night-compiler`'s lib line is `139 passed; 0 failed` (base 137); every other line keeps the
base's counts. On the prototype `cargo fmt --check` and clippy exit 0.

**Builds** (two: the option on, and off; both with this branch's own Rust):

```sh
cmake -S . -B "$B" -DSPIDERMONKEY_DIST="$R/spidermonkey" -DNIGHT_TOOLCHAIN_ROOT="$R/toolchain/clang" \
  -DNIGHT_SYSROOT="$R/toolchain/sysroot-wasm32-wasi" -DNIGHT_TEST_HOOKS=ON > "$L/configure.log" 2>&1; echo "exit $?"
cmake --build "$B" -j4 > "$L/build.log" 2>&1; echo "exit $?"; test -x "$B/bin/inproc-shell.sh"; echo "exit $?"
# the same into "$BOFF" without -DNIGHT_TEST_HOOKS=ON, sharing the cargo directory:
#   add -DNIGHT_CARGO_TARGET_DIR="$B/cargo"
cmp "$B/bin/js" "$BASE/bin/js"; echo "exit $?"        # 0: the acceptance check, js before = js after
cmp "$B/bin/js" "$BOFF/bin/js"; echo "exit $?"        # 0: the option's scope
```

**The real dump** (Task 1; record the count, the build path and the exit status in the PR):

```sh
NIGHT_TEST_LANE=aot NIGHT_OPTIONS=--dump-mir "$B/bin/inproc-shell.sh" "$PWD/tests/jit-test/night/mir-stamps.js" > "$L/dump.log" 2>&1; echo "exit $?"
grep -c 'restamp v[0-9]* [0-9]*, L[0-9]*, [0-9]*, 0x[0-9a-f]*, \[' "$L/dump.log"; grep -c 'restamp v' "$L/dump.log"
```

The two counts are equal and above 0 (0, or a smaller first count, means a real restamp was
printed without its entry: stop).

**Script tests** (the hosted `scripts` job runs the first line):

```sh
python3 -m unittest discover -s scripts/tests -v > "$L/scripts.log" 2>&1; echo "exit $?"; tail -4 "$L/scripts.log"
python3 scripts/test-build-level.py "$B" > "$L/hooks-on.log" 2>&1; echo "exit $?"          # 0
python3 scripts/test-build-level.py "$BOFF" > "$L/hooks-off.log" 2>&1; echo "exit $?"      # 1: two skips
tail -n1 "$L/hooks-on.log" "$L/hooks-off.log"; grep 'skipped' "$L/hooks-off.log"
scripts/check-engine-release.sh; echo "exit $?"
# one file per call: `bash -n a b` checks only `a`, the rest are its arguments
st=0; for f in scripts/run-night-tests.sh scripts/run-aot-differential.sh scripts/night-test-directives.sh; do bash -n "$f" || st=1; done; echo "exit $st"
```

Totals to read, not exit codes alone: discovery at base is `Ran 199` (here `failures=22,
skipped=2`, the `rm` guard); T adds 3 + 6 + 3 + 2 + 10 + 7 = 31 tests, so `Ran 230`, with the
same 22 failures here and 6 + 2 more skipped without `NIGHT_TEST_BUILD` (`skipped=10`); on a
machine with `rm`, 0 failures (measured on the prototype: `Ran 230 tests`, `FAILED (failures=22, skipped=10)`, all 22 in `test_snapshot_roundtrip.py`). `hooks-on.log` ends `build-level tests: ok:
ran 16 of 16, 0 skipped, 0 failed`. `hooks-off.log` ends `build-level tests: FAILED: ran 16
of 16, 2 skipped, 0 failed`, and its two skip lines name the OFF option: on the OFF build
that is the expected result, and the 14 tests that ran passed. (These are the counts at the
approved plan. Since review round 1, below, the expected counts are `Ran 234` for
discovery and 18 of 18 for the ON build; the OFF build reads `ran 18 of 18, 2 skipped`,
16 run and passed.) (the OFF half, local only,
recorded in the PR; spec `:810-812`).

**Night tests** (both lanes, then the two tiers hosted CI runs; all against `$B`):

```sh
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage scripts/run-night-tests.sh "$B" > "$L/night-aot.log" 2>&1; echo "exit $?"
NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B" > "$L/night-interp.log" 2>&1; echo "exit $?"
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline baseline --strict-coverage" scripts/run-night-tests.sh "$B" > "$L/night-baseline.log" 2>&1; echo "exit $?"
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="--pipeline mir --mir-stress 3 --strict-coverage" scripts/run-night-tests.sh "$B" > "$L/night-stress.log" 2>&1; echo "exit $?"
tail -n1 "$L"/night-*.log                                  # each: night tests: 148 passed, 0 failed
grep -c 'night/test-hooks.js' tests/night-tests-excludes-*.txt   # 0 in each list: the fixture is in every run
scripts/run-night-tests.sh "$BOFF"; echo "exit $?"         # 2, with the -DNIGHT_TEST_HOOKS=ON message
```

**Differential smoke and jit-tests.** `scripts/ci-suite.sh` always uses `<repo>/build` and
needs `RUNNER_TEMP`, so call the harnesses it calls, with `$B` (round 1, low 3):

```sh
NIGHT_DIFF_OUT="$L/diff" scripts/run-aot-differential.sh smoke "$B" > "$L/diff.log" 2>&1; echo "exit $?"
grep -c 'not compared, it needs the night-test lane marker: night/test-hooks.js' "$L/diff.log"   # 1
grep -c 'not compared' "$L/diff.log"                                                              # 1: nothing else is left out
tail -n3 "$L/diff.log"
scripts/run-jit-tests.sh "$R/testsrc" "$B" -- warp/ baseline/ sunspider/ > "$L/jit-aot.log" 2>&1; echo "exit $?"
NIGHT_INPROCESS_OFF=1 scripts/run-jit-tests.sh "$R/testsrc" "$B" -- warp/ baseline/ sunspider/ > "$L/jit-interp.log" 2>&1; echo "exit $?"
```

(`warp/ baseline/ sunspider/` is `JIT_SUBSET`, `engine-release.yml:66`; `$L/diff` must not
exist before the run.) Record for each: the build path, the executed and passed totals from
the log, and the exit status. T changes no runtime or compiler behaviour; the jit-tests show
that three more globals in `js-inproc` disturb nothing.

**Snapshot flow** (AGENTS.md asks for it on shell changes): covered by
`test_snapshot_image_and_aot_module_have_no_hooks`, which makes an image with `nightmonkey
--shell` for both shells and runs the snapshot and the AOT module.

**Where each check runs**

| Check | Local | Hosted |
|---|---|---|
| Rust tests (Task 1) | `cargo test --workspace` | `ci.yml` Rust jobs (`:82-92`) |
| a real restamp in a real dump | the `grep` counts above, and `mir-stamps.js` in the AOT-lane night tests | the `mir-has` directive of `mir-stamps.js`, in `ci-suite.sh local` (AOT lane): a smoke check, see Task 1 |
| `test_cmake_dist.py` scope tests | discovery | `ci.yml:156` (`scripts` job; needs `cmake`, as its existing tests do) |
| `test_no_test_hooks.py`, option ON | `test-build-level.py "$B"` | the new step of `engine-release.yml`, once per engine-workflow run; fewer than 16 tests, a skip or a failure fails it |
| `test_no_test_hooks.py`, option OFF | `test-build-level.py "$BOFF"` (exit 1 for its two skips) | **not in CI** (needs a second build); recorded in the PR |
| runner and smoke-corpus unit tests | discovery | `ci.yml:156` |
| `test-hooks.js` | the four runner invocations above | `ci-suite.sh local` (both lanes) and the two tier steps; **not** the differential smoke, which names it as not compared |
| census unit tests | discovery | `ci.yml:156` |
| census live tests | the same script | the same new step |
| `test_diff_facts.py` | discovery | `ci.yml:156` |
| pinned configure line | `check-engine-release.sh` | `ci.yml:154` |

In the `scripts` job the build-level tests print `skipped 'NIGHT_TEST_BUILD is not set ...'`;
that skip is expected there and only there.

## Estimates

Prototype, `git diff --numstat` against `0172c25` (lines added):

| | Added | Without comments and blank lines |
|---|---|---|
| `shell/nightshell.cpp` | 125 | 84 |
| `compiler/src/mir/parse.rs`, `print.rs` | 52 + 15 (2 removed) | 42 + 11 |
| `CMakeLists.txt` | 9 | 7 |
| `runtime/Night.h`, `runtime/NightRuntime.cpp` | 7 + 11 | 2 + 10 |
| **Production total** | **219** | **156** |

Against the spec's 60-85:

| | vs 60 | vs 85 |
|---|---|---|
| 156 (code lines) | 2.6x | 1.8x |
| 219 (all added lines) | 3.7x | 2.6x |

**This is past the 2x line of org.md "Proportion" on three of the four readings.** The user
has seen revision 2's size and accepted it, asking that round 2's fixes add little. Planned
(spec): 60-85. Revision 1: 153 added, about 120 code. Revision 2: 201 added, 152 code.
Revision 3: 211 added, 154 code; round 2 cost 10 added lines, 2 of them code (M1: the
relation checks replace the existence checks nearly line for line, and the accessor returns
the row; the rest is the comment that names the residual). Revision 4: 217 added, 156 code; round 3
cost 6 added lines, 2 of them code (the strict prefix rule; the rest is the residual's
comment and a split string). Revision 5: 219 added, 156 code; round 4 cost 2 comment lines
and no code. Where the growth over the spec
is, in code lines:

| Part | Code lines | Why |
|---|---|---|
| `nightTestStamp` with its argument validation, and the runtime accessor | about 47 | round 1, H1 and round 2, M1: the hook is a trust boundary |
| `nightTestLane` | about 20 | the spec has the shell "pass the marker through"; here it validates once for all tests |
| the parser's entry reader, limit and presence set | 43 | the spec counted "read back by the parser" as a few lines; round 1, H2 added the limit and the set |
| the snapshot guard, the configure-time refusal | about 6 | round 1, M4; delta 9 |

The round-1 reviewers accept a size over the estimate where security earns it and asked to
keep the argument checks, the refusal and the duplicate detection. What could still be cut,
if the user wants it smaller: `nightTestLane`'s cross-check could move into a JS prelude
(about 12 lines out of C++, at the price of a second owner of the lane rule).

Not counted by the spec (`:1266-1267`):

| | Lines added |
|---|---|
| Tooling: `census-check.py` 135, `diff-facts.py` 35, `test-build-level.py` 40, `run-night-tests.sh` 33, `run-aot-differential.sh` 19, `night-test-directives.sh` 8, workflow and pinned line 9 | 279 |
| Tests: Rust 129; Python 193 + 159 + 87 + 89 + 71 + 34 = 633; `test-hooks.js` 108; one directive line | 871 |
| Fixtures: census 7, facts dumps 44 | 51 |

Round 2 added 52 tooling lines (the hosted step's script, the directive and its check, the
repeat rule) and 40 test lines; round 3 added 16 tooling lines (the directive reader) and 19
test lines; round 4 added 13 tooling lines (the reader's status in both consumers) and 17
test lines.

Five tasks (spec: six). Test lines are about four times the production lines: six
independent instruments, each with its own negative controls (dump: 2 tests; scope: 3
configure and 6 build tests; runner and smoke: 3 and 2; census: 8 recorded and 2 live;
facts: 7; the fixture). Revision 2 removed one transcript assertion and the variable-length prefix
cases; the tests added since revision 1 each kill a mutant listed in the tables (R6, R10,
A3, H8 to H12, N2, X1 to X3, C13 to C15, D10 to D12), and round 2's likewise (H10, H14, H15,
N7 to N9, X2, X4, C16), and round 3's (H16, H17, H19, N10, X4 to X8) and round 4's (N11 to N13, X9, X10).

## Spec deltas (found by reading `0172c25` and by the prototype; none is silently adopted)

1. **Line references.** The spec's are from `330ea26`. At `0172c25`: the census print is
   `NightRuntime.cpp:4963-4980` (spec `5005-5015`); `nightTierEnabled` and `DefineGlobals`
   are `nightshell.cpp:110-119`; the `js` / `js-inproc` block is `CMakeLists.txt:362-375`.
2. **Where the absence test runs.** The spec puts it in `scripts/tests/` and in hosted CI
   "from that same build". `scripts/tests/` is discovered by the `scripts` job, which has no
   build. Plan: the test is gated on `NIGHT_TEST_BUILD` (the existing pattern of
   `test_debug_env.py`) and a new step in `engine-release.yml` runs it on the build and
   fails on any skip. The image is run under `wasm-jit-runner`, so no `wasmtime` is needed.
3. **Three hook names, and the test lists globals instead of asking `typeof`.** The spec
   says "`typeof` of both names". There are three globals (`nightTestLane`, delta 4), and
   the test lists the own globals whose names start with `night`, because a program that
   spells a name puts it in the snapshot image.
4. **Lane marker.** The spec: the runner sets it, "the shell passes it through", a test throws
   when it is missing or unknown or "the lane is compiled and the tier is not active". Plan:
   the marker is the environment variable `NIGHT_TEST_LANE` (`wasm-jit-runner` passes the
   environment on, `wasm-jit-runner/src/main.rs:156`); `nightTestLane()` does the three
   checks in the shell, once, instead of in every test, and also refuses "interpreter" with
   the tier active. `scripts/aot-differential.py` runs every file of `tests/jit-test` in
   both lanes with no marker and no directive (`:123-132`), so a probe test would throw the
   same error in both lanes and compare `same`. **T excludes such tests from the smoke and
   says so in its output** (Task 3; round 1, M3), by a directive the test carries, which the
   runner requires of every file that names `nightTestLane` (round 2, M3). The smoke still ignores `setpref`
   directives for the tests it does run; that is as before and not changed here.
5. **Words depend on the tier.** Measured on one class: MIR and baseline/`--mir-stress 3`
   give different mid-construction words (`0x800b0003` and `0x800a0003`). Hosted CI runs the
   night tests in four configurations and the marker has two values. 1b's probe assertions
   must hold in all four or be written per pipeline; T's fixture asserts relations only.
6. **"One class and its driver loop" needs a top-level loop.** A function that reads a
   top-level `class` binding pays 16 exits per call at the binding check, so rule 2 fails on
   such a fixture for a reason unrelated to the constructor. A run without any taken exit
   prints `night: census sites 0`. 1b's census fixtures use a top-level loop or `var P =
   class`.
7. **The `class R { #x ... }` demonstration of rule 2 is 1b's.** It needs the private define
   to advance the hint, which is 1b's behaviour. T shows rule 2 failing on recorded output
   and live on `exits.js`; the unmapped-id, empty-output and wrong-count cases are unit
   tests as the spec says.
8. **Restamp text details the spec leaves open:** the entry is optional in the text (index
   alone when the table has none); always four prefix slots, `*` for none; an entry that no
   instruction names is not printed and so does not round-trip; one entry given twice with
   different words is a parse error; the text describes at most 65,536 entries, which is a
   limit of the dump's round trip and not of the compiler (Task 1).
9. **Configure-time refusal (not in the spec).** `NIGHT_TEST_HOOKS=ON` with
   `NIGHT_INPROCESS=OFF` or `NIGHT_INPROC_HOST=yurt` is a `FATAL_ERROR`.
10. **The presence check changes who can run the night tests.** A default build can no longer
    run `scripts/run-night-tests.sh` (it stops with the message), so the `AGENTS.md` and
    `README.md` build examples get the option, and the unit-test fakes of the runner answer
    the probe. `yurt-firefox` runs `ci-suite.sh jit` and the snapshot round trip, not the
    local suite (checked at its `8d1d951`); its `baseline/qualification.md` mentions a manual
    `ci-suite.sh local both`, which will need the option. **Follow-up:** an issue on
    YurtOS/yurt-firefox to add `-DNIGHT_TEST_HOOKS=ON` to that manual recipe, filed when T
    merges (search for an existing one first).
11. **Base reference build.** `/home/user/nm-engine/build-prh` is at `bf5cae7`.
    `/home/user/nm-engine/build-prk` was built from `pr-k`'s head, whose tree outside `docs/`
    equals `0172c25`'s, against the same engine release with default options. A byte
    comparison proves something only between builds of the same source, engine pin and
    flags. The acceptance check for "`js` is unchanged" is the comparison with that matched
    base; the executor confirms the three preconditions (tree, release, flags) or builds
    `0172c25` afresh. ON against OFF at one commit shows the option's scope only.
12. **`--fail-on-diff` ignores `meta` lines** (`n_classes`, `n_cons`): the spec names tables
    only. "No tables or no rows" is implemented as "no fact rows". A row given twice fails
    (not in the spec). The `private_inits` allowance is 1b's.
13. **Hook hardening the spec does not ask for** (rounds 1 and 2): `nightTestStamp` accepts
    only what compiled code passes (an installed row with its field count, real prefixes),
    and of the keep bits only `SLOTS` and `CLOSED` (`TYPES` and `RANGES` are claims only
    the compiler can establish; Task 2), which needs one read-only runtime accessor; the hooks are not defined in
    a shell that is making a snapshot; the census checker reconciles the header's record
    count and refuses a repeated record. **Residual, not validated** (Task 2 has it in
    full): neither the hook nor the helpers look at the receiver's property names, and the
    helpers accept a receiver whose slots cover the row, not only one of the row's size. So
    an object under the sentinel with no early key takes any installed row its slots cover,
    and an object stamped with a prefix row can take a listed row extending it although
    the property it added has another name, in the one case the runtime's add check leaves
    open: some other installed extension predicts that name at that slot, and the slot is
    below `nfixed` (the add check's `slot >= extLen` early return adds no case;
    Task 2 says why)
    (YurtOS/nightmonkey#83, a property of the helper for compiled code too), with no type
    or range claim attached. That is covered by containment (the test lane's shell only; the
    spec's round-7 decision, `:786-794`), not by a check.

Process note (not a delta): this plan follows the checked-in `AGENTS.md` and
`docs/agents/org.md`. Whether that copy matches the organisation's current rules is the
spec's open question 5 and belongs to yurtos-rules.

## Open choices for the user

Each with the round-1 reviewers' recommendation (three reviewers; the user decides):

1. **Production size** over the estimate (see Estimates). The user has accepted the size of
   revision 2; revisions 3 to 5 add little (see Estimates).
2. **Lane marker** owned by the runner and validated by the shell, as planned, or derived by
   the shell from its own flags. Recommendation: keep the runner-owned marker.
3. **Configure-time refusal** (delta 9). Recommendation: keep.
4. **Differential smoke and probe tests.** Recommendation (two of three): exclude them in T.
   Done in revision 2 (Task 3). The remaining gap, the smoke ignoring `setpref`, is not
   addressed.
5. **Tier-dependent words** (delta 5). Recommendation: 1a/1b assert relations, with
   per-pipeline values only where unavoidable.
6. **The hooks reach the scheduled jstests builds** (one engine workflow). Recommendation:
   accept the shared test build.
7. **An image made with the hooked `js-inproc` has no hook globals but still holds their
   code and names.** All three round-2 reviewers accept this as planned: such images are
   test artifacts, and `nightmonkey` gets no refusal. The `AGENTS.md` sentence records it
   (Task 3).

## Review log

### Round 1 — plan at `65824e3` — Claude, Codex, Astra: CHANGES REQUIRED

Every finding was checked against `0172c25` before it was acted on. None was rebutted; two
were adopted in a different form than suggested (H2's bound, low 5), stated below.

High:

- **H1 `nightTestStamp` must validate its arguments.** Confirmed: `NightClosedIfExact`
  (`NightRuntime.cpp:5625-5634`) builds `(layoutId + 1) | (w0 & keepBits & ~CLOSED)` with no
  mask, and `ToUint32` wraps. Fixed in the hook (Task 2 table): exact integers, installed
  target and prefixes, `nFields` within the row, keepable bits only. The installed-row
  question needs the runtime's table, which is file-static, so one read-only accessor is
  added (`NightInstalledLayoutFields`); `js` stays byte-identical. The fixture uses real
  rows only and asserts exception and unchanged word for 27 refused calls (`-1`, `NaN`,
  `1.5`, `2**32 + id`, an id that is not installed, and the same for the other arguments).
  Mutants H8 to H13.
- **H2 parser: unbounded allocation, ambiguous all-zero entry.** Confirmed. Fixed: presence
  is tracked in the parser; an entry's index is limited (65,536 entries, a parse error
  beyond). A fixed limit was chosen over "bounded by the input" because the printer may
  print only the instructions that survive, so the largest index is not bounded by the
  number of entries in the text. The fixed four-slot prefix format was adopted (it removed
  the hole logic and the prefix-count check). Mutants R6, R10.
- **H3 the census checker discarded N.** Confirmed against `:4963-4980`. Fixed: N must equal
  the number of count lines of kinds other than 98. The deletion control, the valid `sites
  0` case with block counts, and a record of another kind are in
  `test_rule_1_the_header_counts_the_records`; the synthetic taken-exit sample carries
  `sites 1`. Mutants C13, C14.

Medium:

- **M1** probe exit status: fixed (`if ! answer=$(...) || [ "$answer" != ... ]`), with the
  "prints the line, exits 3" fake, the real question run with each hook deleted, and mutants
  N1 to N3.
- **M2** the round trip parses the printer's output: fixed; mutants R3, R4, R5.
- **M3** exclude the probe fixture from the smoke: done in T (Task 3), observable in the
  output and unit-tested (X1 to X3); delta 4 and open choice 4 revised.
- **M4** snapshot with a hooked shell: confirmed that `nightmonkey --shell js-inproc` works
  today. Fixed with the `!enableNightSnapshot` guard and tests on both shells (mutant A3);
  the shard and jstests tarballs are documented in Task 2. Open choice 7 records what the
  guard does not remove.
- **M5** reds that do not establish the failure: each task now separates "feature absent"
  from "controls"; the census usage test asserts the argparse message; mutant A2 is exact
  and mandatory; behaviour and byte scan are separate subtests (on mutant A the byte scan
  fails alone on the images, because the snapshot guard already hides the globals); D1 to
  D12 were re-run from the green suite; the R, A/H, C, D, N and X tables carry per-mutant
  diagnostics.

Low: (1) repeated row and empty filter arguments fail in the mode, with tests (D10 to D12).
(2) the hosted step fails on any skip; the OFF-build tests use `skipTest`; totals corrected.
(3) local commands call the harnesses with `$B`. (4) `README.md` updated in Task 3. (5) a
Rust test that compiles a module with a delegate restamp is not possible in the crate's unit
tests (they have no bytecode source); instead `mir-stamps.js` gets a `mir-has` directive,
which checks the real dump in hosted CI and was shown failing on the old printer (Task 1). (6) delta 11 reworded; ON against OFF at one commit is the primary comparison. (7)
delta 13 removed; a process note replaces it.

Nits: `--count` must be above 0 (C15); the `NIGHT_WARMUP` note is in the hook comment and the
`AGENTS.md` sentence; C12 added; the test's description says it lists names; "both lanes'
jobs" corrected; the `cmp` note corrected (`js` links no guest library); the yurt-firefox
follow-up is in delta 10.

Size: see Estimates. Trimmed: the forty-line transcript assertion of the doubled census
output (now two `assertIn`), the variable-length prefix list and its count check in the
parser, the prefix-count mutant. Added by the findings: the hook's validation and the
accessor, the snapshot guard, the parser's limit and presence set, the header rule, the
smoke exclusion and their tests.

### Round 2 — plan at `5974277` — Claude, Codex, Astra: CHANGES REQUIRED

Every finding was checked against `0172c25` before it was acted on. None was rebutted. Two
were adopted in a narrower form, stated at M1 and low 3. All three reviewers accept open
choice 7 as planned.

Medium:

- **M1 `nightTestStamp` checked existence, not relations.** Confirmed: with an installed
  target it accepted any `nFields` up to the row's and any installed row as a prefix, and
  the fixture stamped `A`'s row onto a `P` and restamped with a row that is no prefix.
  Compiled code passes the row's own field count (`build/ctors.rs:18-22`) and real prefixes
  (`wasm/mod.rs:1307-1316`, `stamp.rs:175-190`). Fixed: `nFields` must equal the row's field count; a prefix must
  pass `LayoutRowIsPrefix` against the target (`NightLayoutTable.h:74-77`; not strict, as
  Task 2 says); the accessor now
  returns the row (`NightInstalledLayoutRow`, still one, still read-only). The fixture
  stamps `P`'s own row after `this.z = a` and restamps a real pair (`A` to `B`). Narrower
  than suggested in one place: under MIR the row is already published at the last field, so
  "the own row is stamped" is observable only under the baseline pipeline; the fixture
  asserts each tier's case. Refusals for a short and a long `nFields` and for an installed
  non-prefix, each with unchanged word. Mutants H10, H14, H15. The residual (an object
  under the sentinel with no early key takes any installed row of its size) is named in
  the hook's comment, Task 2 and delta 13.
- **M2 Task 2 could not go green in order.** Confirmed: its sixth test read a line of
  `run-night-tests.sh` that Task 3 adds. Fixed: that test is in Task 3's red commit; Task 2
  commits five tests and its totals are restated (`Ran 5`, derived from the measured
  six-test runs).
- **M3 the smoke excluded by spelling.** Confirmed: `nightTestLane ()` or an alias escaped
  the `grep`, and prose that spelled the call was excluded. Fixed: a test declares
  `// |night-test| lane-marker=required`; the smoke excludes by that line; the runner fails
  any file that names `nightTestLane` without it. Tests for corpus membership, the printed
  line, the fixture's directive and the runner's check. Mutants N7 to N9, X1 to X4.
- **M4 the census count could be kept right by a repeated record.** Confirmed: revision 2
  rejected repeats only for exit and block kinds. Fixed: every `(kind, id)` is counted once.
  The control removes an exit record and repeats another record of the primary map with
  `sites N` unchanged. Mutant C16.
- **M5 the parser's 65,536 limit is not a producer limit.** Confirmed
  (`build/ctors.rs:113-114` numbers from `restamps.len()`). The simpler of the two options
  was taken: the allocation bound stays and the round-trip guarantee is narrowed to modules
  with at most 65,536 entries, stated in Task 1 and delta 8; both sides of the boundary are
  tested. No producer limit is added: it would be a compiler behaviour change for a module
  no test can build.
- **M6 the hosted step could pass with a suite missing.** Confirmed: the step checked that
  no line said `skipped`, not how many tests ran. Fixed:
  `scripts/test-build-level.py` loads the two files, and fails unless exactly 16 tests ran,
  none skipped, all passed. Controls: the OFF build (2 skips), an expected count of 17, a
  module that does not load.

Low: (1) the interpreter-lane claim is dropped: nothing is installed there and the fixture
says so. (2) H13 is called equivalent by construction (the table parser refuses a table of
`0x7FFF` rows or more, `NightLayoutTable.h:258`, `:308-310`); the bounds stay as the word's
width; the summary sentence is corrected; H6 is listed under the lane-marker test. (3) the
`mir-has` line is described as a smoke check, with the reason for its bits; checking every
restamp would need a new runner directive and was not added. (4) the acceptance check for
"`js` is unchanged" is the matched-base `cmp`; ON against OFF is kept as the option's scope.

Nit: the `! grep skipped` line is gone with M6.


### Round 3 — plan at `d446cc5` — Claude, Codex, Astra: CHANGES REQUIRED

Every finding was checked against `0172c25` before it was acted on. None was rebutted.

Medium:

- **1 the prefix check must be strict.** Confirmed: `LayoutRowIsPrefix` passes the row
  itself and an empty row (`NightLayoutTable.h:72-77`), the table parser accepts
  `nfields = 0` (`:327-330`), and the compiler lists only nonempty shorter rows
  (`wasm/mod.rs:1307-1316`). Fixed: the hook requires `!p->empty() && p->size() <
  row->size()` before `LayoutRowIsPrefix` (two more code lines). Fixture refusals: `B`'s own
  id as its prefix (mutant H16), and `A2`'s row, equal to `A`'s under another id, as a
  prefix of `A`'s (H17); revision 3's rule as a whole is H19. The empty-row case is absent,
  for a measured reason: a class without fields gets no layout (its instances' word is 0
  in both pipelines; the fixture asserts it), so no script can name an installed empty row.
  Its mutant, H18, survives and is listed as such.
- **2 the residual, stated exactly.** Confirmed against `NightRuntime.cpp:5638-5699` and
  `:7699-7702`: the helpers test the word and slot coverage (a span at least the row's),
  never the receiver's property names. Both consequences are now in the hook's comment,
  Task 2 and delta 13, as covered by containment. Receiver validation is not added: it is
  not a few lines (an estimated 25 to 30, with a second accessor into the runtime's atom
  table). The `A` to `B` fixture is unchanged.
- **3 one reading of the directive.** Confirmed: the runner read the leading block and
  stripped the CR, the smoke grepped the whole file. Fixed: new
  `scripts/night-test-directives.sh` is the one reader and both call it. Corpus controls: a
  CRLF probe (left out of the smoke, accepted by the runner) and a directive after code
  (compared by the smoke, not a directive for the runner). Mutants X4 to X8 and N10.

Low: (Codex) the old X4 did survive; the corpus now has a `setpref` directive whose value
contains the whole directive string, and the mutant, now X5, is killed. (Codex) the
65,535 case is called a parse-boundary test, in the plan and in the test's comment; it is
not printed and read back. (Astra) `test-build-level.py` counts expected failures and
unexpected successes as failures; control in Task 4. (Claude) H9 in the AOT lane reads
through a null row, which is undefined behaviour in the mutant, not a refusal; the table
says so, and the mutant is killed in the interpreter lane.

Nits: the smoke also leaves out a file that declares the directive without calling
`nightTestLane`, and prints its line (noted in Task 3); `EXPECTED = 16` is a written
number on purpose and fails closed (noted in Task 4 and in the script).


### Round 4 — plan at `3f0c6b7` — Claude: APPROVED with nits; Codex, Astra: CHANGES REQUIRED

Every item was checked against `0172c25` (and against revision 4's prototype for the
scripts) before it was acted on. None was rebutted.

Medium (all three):

- **A failure of the directive reader meant "no directives".** Confirmed in revision 4's
  code: the runner read the reader through `< <(...)`, which drops its status, and the
  smoke piped it into `grep -Fxq`. Fixed in both consumers: `bash` the reader, capture its
  output once per file, exit 2 with `cannot read the directives of <file>` on a nonzero
  status, then parse (runner, here-string) or match (smoke, `case`) the captured text.
  Control in each test file: a reader that prints the directive and exits 1; the runner
  and the smoke each exit 2 and name the file. Mutants N11, N12, X9, X10; N13 covers the
  here-string's empty line for a test without directives. The earlier N and X mutants were
  run again on the new code.

Low: the OFF-build skip control was run again with the current script (Task 4's table).
The mutant accounting is a table of which rows ran on which revision, H6 with revision
3's, and the execution instruction lists H18 and H13 apart from the fixture kills. The
`bash -n` line runs once per file and carries a failure.

Nits: H18's row and the fixture text cite the producer gates that never mint an empty row
and the one serializer; the fixture assertion stays as the run-time check and the
`!p->empty()` clause stays. The receiver-name residual is stated with its gates: the
advance-ineligible bit set by `NightAddPropCheck`, leaving the existential-extension case
of YurtOS/nightmonkey#83, linked in Task 2, delta 13 and the hook's comment.


### PR review round 1 — PR at `a78d14d` — Claude, Codex, Astra

The code listings above are the plan as executed before this round; the branch is the
reference for the code after it. What changed:

- **F1 (high).** `nightTestStamp` kept `TYPES` and `RANGES` on request. Now only `SLOTS`
  and `CLOSED` (Task 2's table and its paragraph on `TYPES` and `RANGES`, delta 13, the
  hook's comment). The fixture refuses `TYPES`, `RANGES` and each with `SLOTS`, and its
  accepted restamp asks for `SLOTS | CLOSED` and checks that `CLOSED` is set, so a hook
  narrowed to `SLOTS` fails too (H11T, H11R, H11N). Rebutted in the same finding: an epoch
  bump on the hook's restamp (Task 2, the same paragraph).
- **F2.** `census-check.py` reads a block line with no ops (`b<n> `, the emitter's
  `ops.join(" ")` of nothing), and only that shape.
- **F3.** `diff-facts.py --fail-on-diff` fails on a line that is not a `table key = value`
  row (`likelier/dump.rs`), so a diagnostic-only dump or a keyless row no longer agrees
  with itself; the reporting mode reads as before.
- **F4.** An interpreter-lane case with a valid unsigned tuple whose only fault is the
  missing row (H9b).
- **F5.** `census-check.py` exits 2 with one line on an OUTPUT it cannot read.
- **F6, F7.** The `Module::restamps` comment; `check-engine-release.sh` pins the
  layout-table and build-level test steps.

The two census tests raise `test-build-level.py`'s `EXPECTED` from 16 to 18 (it reported
`ran 18 of 16` until then), so the build-level counts in Verification now read 18 of 18; with
the four tests added (two census, one diff-facts, one engine-release), discovery runs
`Ran 234`. New controls: C17 to C21 (the block pattern and the unreadable output)
and D13 to D17 (the row syntax, either input, the reporting mode), each killed; logs
`/home/user/nm-logs/t-r1-mut-*.log`.
