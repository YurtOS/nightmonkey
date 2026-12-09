# PR T: test infrastructure for private-name constructor layouts — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-t` (branch `pr-t`).

Revision 1 (not yet reviewed; the review log at the end is empty).

**Goal:** The instruments PR 1a and 1b need to prove their claims, each shown able to fail,
and no change of behaviour for any program:

1. a `restamp` in the MIR dump prints its table entry, and the parser reads it back;
2. three test-only shell globals (`nightClassWord`, `nightTestStamp`, `nightTestLane`) that
   exist **only** in the test lane's shell (`js-inproc`) of a build configured with
   `-DNIGHT_TEST_HOOKS=ON`, never in `js` or in anything made from it;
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

**Tech stack:** Rust (`compiler/src/mir/{print,parse}.rs`), C++ (`shell/nightshell.cpp`),
CMake, bash and Python tooling, one workflow file. No ABI change, no wire change, no change
to `runtime/` or to the compiler's output.

**Everything below was prototyped** in a scratch copy of `0172c25` (never in this worktree)
and the numbers quoted are measured there unless a line says "derived" or "not measured".
The code blocks are that prototype; the executing agent re-creates them test-first and
re-measures every predicted output.

## Scope

- The five pieces above, their tests and fixtures.
- The `AGENTS.md` build line, the hosted configure line and its pinned copy, one hosted step.

## Non-goals (do not plan or build any of this here)

- No private-name behaviour: no scanner, layout, wire or runtime change (1a, 1b).
- No fixture that asserts 1b's behaviour: no `class R { #x ... }` demonstration (delta 7), no
  probe assertion about private rows, no pref-off facts gate or manifest (1b).
- No new census counter, no change to what the census prints (spec `:828-829`).
- No validation added to `night_runtime_ctor_stamp` / `_restamp`: they stay as they are; the
  hooks are kept out of production builds instead (spec `:786-794`, user decision, round 7).
- No hook in `js`, under any option; no in-process shell is shipped.

## Global constraints

- **The hooks never land without their gate.** `nightTestStamp` gives any object any layout
  id with SLOTS. The `#ifdef`, the target-scoped definition and the scope tests are one task
  (Task 2) and land in consecutive commits; no commit has the functions outside the `#ifdef`.
- **Red test first.** Each task commits its failing tests, runs them, records the output,
  then commits the change. The predicted output is quoted in each task; where the measured
  output differs, stop and find out why before continuing.
- **Every check is shown able to fail.** The mutant tables give, per mutant, the tests that
  failed in the prototype. Re-run each mutant at execution and report **per sample** (which
  test, which message), not "all killed".
- **Scratch edits never reach a commit.** A mutant or control is applied to one file, built,
  run, and undone with `git checkout -- <file>` before anything else is done. Before every
  commit, `git status --porcelain` and `git diff --stat` are read and show only the task's
  files.
- **One owner each** (table below). No second place decides the lane, the hook scope or the
  presence of hooks.
- **No behaviour change.** `js` is byte-identical before and after (measured, Task 2); the
  compiler's output is untouched (the dump is text for humans and tests).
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
| 1 | restamp entry in the dump | `compiler/src/mir/print.rs:674` (`Restamp(i) => i.to_string()`), `compiler/src/mir/parse.rs:1319` (`Restamp(_) => Restamp(self.int()?)`) | only the index is printed and read; the entry lives in `Module::restamps: Vec<[u32; 7]>` (`mir/module.rs:148-151`), built by `restamp_args` (`wasm/mir/stamp.rs:175-190`): `[target unbiased, n fields, kept bits, four prefixes as id + 1, 0 for none]` |
| 2 | option | `CMakeLists.txt:27-34` (options), `:362` (`night_shell(js)`), `:364-375` (the `js-inproc` block, `night_shell(js-inproc ...)` at `:371`) | two shells from one source; no per-target definition |
| 3 | hooks | `shell/nightshell.cpp:110-119` (`NightTierEnabled`, `DefineGlobals`), registered at `:169` | `DefineGlobals` is unconditional and defines one global |
| 4 | stamp helpers the hook calls | `runtime/NightRuntimeLeaf.h:55-68`, `runtime/NightRuntime.cpp:5638`, `:5663` | exported leaf helpers; they do not check the id against the table |
| 5 | lane marker, presence check | `scripts/run-night-tests.sh:38` (before `fail=0`); the two shell runs at `:64` and `:67`; the lane test at `:66`; `scripts/inproc-shell.sh.in:52-54` picks `--night-inprocess` from the same variable | the runner passes nothing about the lane |
| 6 | census lines | static `night: mir exit <id> sid#<s> pc <p> <what>` (`compiler/src/wasm/mir/lower/exits.rs:104-115`), `night: mir block <id> sid#<s> <block> <ops>` (`lower/flow.rs:66-85`); run time `night: census sites N`, `night: census kind K id I n N` (`runtime/NightRuntime.cpp:4963-4986`); kinds 90 and 98 (`compiler/src/options.rs:140`, `:163`) | no checker |
| 7 | facts diff | `tools/diff-facts.py` (99 lines; `parse` `:15-32`, `main` ends `return 0` at `:95`) | cannot fail |
| 8 | hosted configure | `.github/workflows/engine-release.yml:120-125`; pinned verbatim in `scripts/check-engine-release.sh:48-55`; no other step may mention `cmake` (`:194-198`) | no option |
| 9 | where tests run | `ci.yml:156` runs `python3 -m unittest discover -s scripts/tests -v` in the `scripts` job, **with no build**; `ci.yml:82-92` runs `cargo test --workspace`; `engine-release.yml:139-166` runs the night tests from the one build (`ci-suite.sh local`, then `--pipeline baseline` and `--pipeline mir --mir-stress 3`, then the differential smoke) | |

## Owners (org.md "Single owner for every invariant")

| Invariant | Owner | Everyone else |
|---|---|---|
| Which target has the hooks | the `if(NIGHT_TEST_HOOKS)` block in the `js-inproc` section of `CMakeLists.txt`, plus the configure-time refusal next to the option | `nightshell.cpp` only tests the macro; no other file defines it |
| What the hooks are | the `#ifdef NIGHT_TEST_HOOKS` block of `shell/nightshell.cpp` | tests call them; the runner only asks whether they exist |
| Which lane a night-test run is in | `scripts/run-night-tests.sh` (it already owns the lane: `NIGHT_INPROCESS_OFF`), which exports `NIGHT_TEST_LANE` once | `nightTestLane()` validates and cross-checks; a test asks `nightTestLane()` and nothing else. No test reads `nightTierEnabled()` to decide whether to assert |
| "The shell has hooks" before the suite | the one probe in `scripts/run-night-tests.sh` | `ci-suite.sh` and the tier steps call the runner and inherit it |
| The text of a restamp entry | `print.rs` (writer) and `parse.rs::restamp_entry` (reader), tied by the round-trip test | |
| Census verdict | `tools/census-check.py` | tests pass it one output and options |
| Facts-diff verdict | `tools/diff-facts.py --fail-on-diff` | 1b's gate script calls it |

Trust boundary: the hooks are reachable only from script run by `js-inproc` of an opted-in
build. The boundary is the build, so the check is at the build: the scope tests (Task 2).

## File structure

| File | Task | Kind |
|---|---|---|
| `compiler/src/mir/print.rs`, `parse.rs` | 1 | production |
| `compiler/src/mir/tests/mod.rs` | 1 | test |
| `CMakeLists.txt`, `shell/nightshell.cpp` | 2 | production |
| `scripts/tests/test_cmake_dist.py` (extended), `scripts/tests/test_no_test_hooks.py` (new) | 2 | test |
| `scripts/run-night-tests.sh` | 3 | tooling |
| `scripts/tests/test_run_night_tests.py` (extended), `tests/jit-test/night/test-hooks.js` (new) | 3 | test |
| `AGENTS.md`, `.github/workflows/engine-release.yml`, `scripts/check-engine-release.sh` | 3 | docs, CI |
| `tools/census-check.py` (new) | 4 | tooling |
| `scripts/tests/test_census_check.py`, `tests/fixtures/census/{ctor,exits}.js` (new) | 4 | test |
| `tools/diff-facts.py` | 5 | tooling |
| `scripts/tests/test_diff_facts.py`, `tests/fixtures/diff-facts/{ctor,ctor-one-row,empty}.dump` (new) | 5 | test |

Five tasks (the spec's six: its "probe and stamp function" and "option, absence test" are one
task here, because the functions must not exist without the gate; its "presence check and
AGENTS.md line" go with the lane marker, because both edit the same ten lines of the runner
and the same fakes).

---

### Task 1: the MIR dump prints a `restamp`'s table entry; the parser reads it back

**Text.** `restamp v1 <index>, L<target>, <n fields>, <kept bits, hex>, [<prefix>, ...]`,
for example `restamp v1 0, L7, 3, 0x30000, [L4, L0]`. Both the target and the prefixes are
printed as layout ids; the table keeps a prefix as id + 1. A prefix slot that is 0 before a
used one prints `*`; trailing empty slots are not printed. When the module's table has no
entry at that index the printer prints the index alone, as today (the printer must be total:
`one_op_mir("restamp v1 0")` in `wasm/translate.rs:6485`, `:6525` builds such modules), and the
parser accepts the index alone. Two instructions may name one entry; they must give the same
seven words, otherwise the parse fails.

**Red commit** (`test: a restamp's table entry round-trips through the MIR text`): add to
`compiler/src/mir/tests/mod.rs`:

````diff
--- a/compiler/src/mir/tests/mod.rs
+++ b/compiler/src/mir/tests/mod.rs
@@ -102,6 +102,103 @@ fn parse_errors() {
     }
 }
 
+/// A `restamp` prints its table entry (the module's restamp descriptor:
+/// target layout id unbiased, field count, kept bits, prefixes as id + 1
+/// with 0 for none) and the parser reads it back to the same seven words.
+#[test]
+fn restamp_entry_roundtrips() {
+    let src = |imm: &str| {
+        format!(
+            "func @s1 (formals=0, locals=0, depths={{0:0}}) {{\n  root entry b0\nb0(v0: obj{{Function(s1)}}, v1: val):\n  restamp v1 {imm}\n  return v1\n}}\n"
+        )
+    };
+    // (entry, its index, the immediates the printer must give)
+    let cases: [([u32; 7], usize, &str); 4] = [
+        (
+            [7, 3, 0x0003_0000, 5, 1, 0, 0],
+            0,
+            "0, L7, 3, 0x30000, [L4, L0]",
+        ),
+        ([0, 1, 0x0002_0000, 0, 0, 0, 0], 0, "0, L0, 1, 0x20000, []"),
+        (
+            [7, 3, 0x0003_0000, 5, 0, 1, 0],
+            0,
+            "0, L7, 3, 0x30000, [L4, *, L0]",
+        ),
+        (
+            [9, 2, 0x4003_0000, 1, 2, 3, 4],
+            2,
+            "2, L9, 2, 0x40030000, [L0, L1, L2, L3]",
+        ),
+    ];
+    let mut failures = vec![];
+    for (entry, index, imm) in cases {
+        let mut m = parse_ok(&src(&index.to_string()));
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
+        match parse(&src(imm)) {
+            Ok(m2) if m2.restamps == m.restamps => {}
+            Ok(m2) => failures.push(format!(
+                "parse `{imm}`: got {:?}, want {:?}",
+                m2.restamps, m.restamps
+            )),
+            Err(e) => failures.push(format!("parse `{imm}`: {e}")),
+        }
+    }
+    assert!(failures.is_empty(), "{}", failures.join("\n"));
+}
+
+/// What the parser refuses in a `restamp` entry, and that one entry given
+/// by two instructions must be the same both times.
+#[test]
+fn restamp_entry_parse_errors() {
+    let src = |body: &str| {
+        format!(
+            "func @s1 (formals=0, locals=0, depths={{0:0}}) {{\n  root entry b0\nb0(v0: obj{{Function(s1)}}, v1: val):\n{body}  return v1\n}}\n"
+        )
+    };
+    let same = "  restamp v1 0, L7, 3, 0x30000, [L4]\n  restamp v1 0, L7, 3, 0x30000, [L4]\n";
+    assert_eq!(
+        parse_ok(&src(same)).restamps,
+        vec![[7, 3, 0x0003_0000, 5, 0, 0, 0]]
+    );
+    let cases = [
+        (
+            "  restamp v1 0, L7, 3, 0x30000, [L4]\n  restamp v1 0, L7, 3, 0x30000, [L5]\n",
+            "restamp entry 0 is given twice, differently",
+        ),
+        (
+            "  restamp v1 0, L7, 3, 0x30000, [L0, L1, L2, L3, L4]\n",
+            "a restamp entry has at most four prefixes",
+        ),
+        (
+            "  restamp v1 0, L7, 3, 0x30000, [L4294967295]\n",
+            "restamp prefix out of range",
+        ),
+        ("  restamp v1 0, L7, 3\n", "expected `,`"),
+    ];
+    let mut failures = vec![];
+    for (body, needle) in cases {
+        match parse(&src(body)) {
+            Ok(m) => failures.push(format!("{needle:?}: parsed, restamps {:?}", m.restamps)),
+            Err(e) if !e.msg.contains(needle) => failures.push(format!("{needle:?} not in {e}")),
+            Err(_) => {}
+        }
+    }
+    assert!(failures.is_empty(), "{}", failures.join("\n"));
+}
+
 // A minimal function frame for the validator tests: no formals, no
 // locals, stack depth 0 at pc 0 and 1 at pc 4.
 const HEAD: &str = "func @s1 (formals=0, locals=0, depths={0:0, 4:1}) {\n  root entry b0\n";
````

Run: `cargo test --locked -p night-compiler --lib restamp_entry`. Predicted (measured at
base): both tests `FAILED`; `test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured;
137 filtered out`. `restamp_entry_roundtrips` prints eight lines, two per case, of the form

```
print [7, 3, 196608, 5, 1, 0, 0]: got `restamp v1 0`, want `restamp v1 0, L7, 3, 0x30000, [L4, L0]`
parse `0, L7, 3, 0x30000, [L4, L0]`: line 4: expected a word, found `,`
```

and `restamp_entry_parse_errors` panics in `parse_ok` with `parse error: line 4: expected a
word, found `,``.

**Green commit** (`feat: print and parse a restamp's table entry in the MIR dump`):

````diff
--- a/compiler/src/mir/print.rs
+++ b/compiler/src/mir/print.rs
@@ -671,7 +671,27 @@ fn immediates(m: &Module, op: &Opcode) -> Option<String> {
                 if *types { " types" } else { "" }
             )
         }
-        Restamp(i) => i.to_string(),
+        // With its table entry (`Module::restamps`), when the module has
+        // one: target layout, field count, kept bits, prefix layouts (`*`:
+        // an unused slot before a used one). The table holds a prefix as
+        // id + 1; the text gives layout ids.
+        Restamp(i) => match m.restamps.get(*i as usize) {
+            None => i.to_string(),
+            Some(r) => {
+                let used = r[3..].iter().rposition(|&p| p != 0).map_or(0, |k| k + 1);
+                let prefixes: Vec<String> = r[3..3 + used]
+                    .iter()
+                    .map(|&p| p.checked_sub(1).map_or("*".into(), |id| format!("L{id}")))
+                    .collect();
+                format!(
+                    "{i}, L{}, {}, {:#x}, [{}]",
+                    r[0],
+                    r[1],
+                    r[2],
+                    prefixes.join(", ")
+                )
+            }
+        },
         StampFresh(w) => format!("{w:#x}"),
         CtorStamp(l, n, k) | CtorPublish(l, n, k) => format!("{l}, {n}, {k}"),
         _ => return None,
--- a/compiler/src/mir/parse.rs
+++ b/compiler/src/mir/parse.rs
@@ -1316,7 +1316,13 @@ impl Parser {
                 JsRt(RtOp::CheckPrivateField(c, self.int()?))
             }
             JsRt(RtOp::Symbol(_)) => JsRt(RtOp::Symbol(self.int()?)),
-            Restamp(_) => Restamp(self.int()?),
+            Restamp(_) => {
+                let i: u32 = self.int()?;
+                if self.eat_punct(",") {
+                    self.restamp_entry(i as usize)?;
+                }
+                Restamp(i)
+            }
             StampFresh(_) => StampFresh(self.int()?),
             JsRt(RtOp::BuiltinObject(_)) => JsRt(RtOp::BuiltinObject(self.int()?)),
             JsRt(RtOp::NewArray(_)) => JsRt(RtOp::NewArray(self.int()?)),
@@ -1447,6 +1453,41 @@ impl Parser {
         })
     }
 
+    /// The table entry printed after a `restamp`'s index (`print.rs`), into
+    /// `Module::restamps[i]`: prefixes are stored as id + 1, 0 for none.
+    fn restamp_entry(&mut self, i: usize) -> PResult<()> {
+        let mut r = [self.layout_key()?.get(), 0, 0, 0, 0, 0, 0];
+        self.expect_punct(",")?;
+        r[1] = self.int()?;
+        self.expect_punct(",")?;
+        r[2] = self.int()?;
+        self.expect_punct(",")?;
+        self.expect_punct("[")?;
+        let mut n = 3;
+        while !self.eat_punct("]") {
+            if n == r.len() {
+                return self.err("a restamp entry has at most four prefixes");
+            }
+            if n > 3 {
+                self.expect_punct(",")?;
+            }
+            if !self.eat_punct("*") {
+                let Some(p) = self.layout_key()?.get().checked_add(1) else {
+                    return self.err("restamp prefix out of range");
+                };
+                r[n] = p;
+            }
+            n += 1;
+        }
+        if self.m.restamps.len() <= i {
+            self.m.restamps.resize(i + 1, [0; 7]);
+        } else if self.m.restamps[i] != [0; 7] && self.m.restamps[i] != r {
+            return self.err(format!("restamp entry {i} is given twice, differently"));
+        }
+        self.m.restamps[i] = r;
+        Ok(())
+    }
+
     fn attachment(&mut self) -> PResult<Attachment> {
         self.expect_punct("{")?;
         let mut a = Attachment::default();
````

Run the same command: `2 passed`; then the whole crate: the lib line reads `139 passed; 0
failed` (base 137).

**Mutants** (each applied alone, `cargo test --locked -p night-compiler --lib mir::tests`;
measured: each run `FAILED` with exactly the tests named, 39 tests selected):

| # | Mutant | Failed |
|---|---|---|
| R1 | printer prints a prefix as stored (id + 1) | `restamp_entry_roundtrips` |
| R2 | parser stores a prefix unbiased | `restamp_entry_roundtrips`, `restamp_entry_parse_errors` |
| R3 | printer stops at the first empty prefix slot | `restamp_entry_roundtrips` |
| R4 | parser drops a `*` hole | `restamp_entry_roundtrips` |
| R5 | parser accepts a second, different entry for one index | `restamp_entry_parse_errors` |
| R6 | parser has no four-prefix limit | `restamp_entry_parse_errors` |
| R7 | parser stores every entry at index 0 | `restamp_entry_roundtrips` |
| R8 | printer prints the target as id + 1 | `restamp_entry_roundtrips` |
| R9 | printer swaps field count and kept bits | `restamp_entry_roundtrips` |

**End to end (not measured in the prototype, whose CMake builds reused K's Rust
artifacts).** After the CMake build of Task 2:
`NIGHT_OPTIONS=--dump-mir "$B/bin/inproc-shell.sh" "$PWD/tests/jit-test/night/mir-stamps.js" 2>&1 | grep -c 'restamp v[0-9]* [0-9]*, L'`
prints a number above 0 (0 means the dump of a real restamp has no entry: stop). No
`mir-has` / `mir-lacks` directive in `tests/jit-test/night` mentions `restamp` (checked), so
no existing test depends on the old text.

---

### Task 2: `NIGHT_TEST_HOOKS`, the three hooks, and the tests that they stay in `js-inproc`

**Design.**

- `option(NIGHT_TEST_HOOKS ... OFF)`. The definition goes on the `js-inproc` target only
  (`target_compile_definitions(js-inproc PRIVATE NIGHT_TEST_HOOKS=1)`), inside the existing
  `if(NIGHT_INPROCESS)` block. `night_shell(js)` is untouched.
- Configure fails when the option is ON without the runner-hosted test lane
  (`NIGHT_INPROCESS=OFF`, or `NIGHT_INPROC_HOST=yurt`): an ON that would silently give no
  hooks, or hooks in a shell meant for Yurt, is refused (delta 9).
- `nightClassWord(obj)`: the raw class word as a number. `nightTestStamp(obj, layoutId,
  nFields, keepBits)` calls `night_runtime_ctor_stamp`; with four more numbers (prefix ids +
  1, 0 for none) it calls `night_runtime_ctor_restamp`. Arguments must be an object and 3 or
  7 numbers; anything else throws. `nightTestLane()`: Task 3 uses it; it is defined here so
  that all hook code lands under the gate in one commit.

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

2. new `scripts/tests/test_no_test_hooks.py` (needs a build; skipped, saying so, without
   `NIGHT_TEST_BUILD`; with it nothing is skipped):

````python
"""The test-only shell globals exist only in the test lane's shell.

nightTestStamp gives any object any layout id, so the snapshot flow's shell
(`js`), a snapshot image made from it and the AOT module made from that must
never have the globals of shell/nightshell.cpp's NIGHT_TEST_HOOKS block:
whatever NIGHT_TEST_HOOKS is, `typeof` of each is "undefined" there and no
binary holds a name. The test lane's shell (`js-inproc`) has all of them when
the build's NIGHT_TEST_HOOKS is ON and none when it is OFF.

Needs a real build: NIGHT_TEST_BUILD names a configured and built CMake build
directory. Without the variable the tests are skipped, saying so; with it
nothing is skipped and a missing prerequisite is a failure. Hosted CI runs
this on its one build (NIGHT_TEST_HOOKS=ON); the OFF half of js-inproc needs
a second build and runs locally.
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
            result = subprocess.run(
                [BIN / "wasm-jit-runner", "--dir", "/", "--cache-dir", cache, module, "--", *args],
                capture_output=True, text=True, check=False, timeout=600, env=env)
        return result

    def run_module(self, module, *args):
        result = self.run_raw(module, *args)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout.strip()

    def names_in(self, module):
        data = Path(module).read_bytes()
        return [n for n in GLOBALS + NATIVES + CONTROL if n.encode() in data]

    def test_snapshot_shell_has_no_hooks(self):
        self.assertEqual(self.names_in(BIN / "js"), list(CONTROL))
        self.assertEqual(self.run_module(BIN / "js", "-e", PROBE), ABSENT)

    def test_snapshot_image_and_aot_module_have_no_hooks(self):
        with tempfile.TemporaryDirectory() as tmp:
            program, snapshot, module = (Path(tmp) / n for n in ("main.js", "snapshot.wasm", "aot.wasm"))
            # While wizening (the top level) and after the restore (main).
            program.write_text(f"var top = {NAMES};\nfunction main() {{ print(top); {PROBE}; }}\n")
            made = subprocess.run(
                [BIN / "nightmonkey", "--shell", BIN / "js", program, "--keep-snapshot", snapshot,
                 "-o", module], capture_output=True, text=True, check=False, timeout=600)
            self.assertEqual(made.returncode, 0, made.stderr)
            for image in (snapshot, module):
                with self.subTest(image=image.name):
                    self.assertEqual(self.run_module(image), ABSENT + "\n" + ABSENT)
                    # (The AOT module has no name section: no native's name.)
                    self.assertEqual([n for n in self.names_in(image) if n != CONTROL[1]],
                                     list(CONTROL[:1]))

    def test_test_lane_shell_follows_the_option(self):
        on = hooks_on()
        names = self.names_in(BIN / "js-inproc")
        self.assertEqual(names, list(GLOBALS + NATIVES + CONTROL) if on else list(CONTROL))
        for lane_args in (["--night-inprocess", "--night-warmup", "0"], []):
            with self.subTest(lane=lane_args[:1]):
                self.assertEqual(self.run_module(BIN / "js-inproc", *lane_args, "-e", PROBE),
                                 PRESENT if on else ABSENT)

    def test_lane_hook_checks_the_marker(self):
        """nightTestLane() returns the runner's marker only when it is one of
        the two legal values and agrees with what the shell did."""
        if not hooks_on():
            return  # no hook to check: the test above showed it is absent
        aot, interp = ["--night-inprocess", "--night-warmup", "0"], []
        cases = [
            (aot, "aot", "aot"),
            (interp, "interpreter", "interpreter"),
            (aot, "interpreter", "nightTestLane: lane interpreter, but the compiled tier is active"),
            (interp, "aot", "nightTestLane: lane aot, but the compiled tier is not active"),
            (interp, None, "nightTestLane: NIGHT_TEST_LANE is not aot or interpreter"),
            (aot, "", "nightTestLane: NIGHT_TEST_LANE is not aot or interpreter"),
            (aot, "AOT", "nightTestLane: NIGHT_TEST_LANE is not aot or interpreter"),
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

Why the probe enumerates `night*` globals instead of `typeof` per name (delta 3): a snapshot
image holds its program's source and the strings its top level made, so a test program that
spells a hook's name would itself put the name in the image and fail the byte scan.

Predicted red:

- `python3 -m unittest scripts/tests/test_cmake_dist.py`: `Ran 12 tests`, `FAILED
  (failures=4)` (measured): `test_test_hooks_are_off_by_default` `AssertionError: 0 != 1 :
  []`; `test_test_hooks_reach_only_the_test_lane_shell` `'NIGHT_TEST_HOOKS:UNINITIALIZED=ON'
  != 'NIGHT_TEST_HOOKS:BOOL=ON'`; the two subtests of
  `test_test_hooks_need_the_runner_hosted_test_lane` (yurt host: the message is not in the
  configure error; `NIGHT_INPROCESS=OFF`: `0 == 0`).
- `NIGHT_TEST_BUILD=$BASE python3 -m unittest scripts/tests/test_no_test_hooks.py` on the base
  build: `test_test_lane_shell_follows_the_option` and `test_lane_hook_checks_the_marker`
  fail with `.../CMakeCache.txt: expected NIGHT_TEST_HOOKS:BOOL=ON or =OFF, found []`; the
  two `js` tests pass (the base has no hooks). Measured with the first three tests:
  `failures=1`; with the fourth, `failures=2` is derived.

**Green commit** (`feat: NIGHT_TEST_HOOKS: class-word probe, stamp helpers and lane for js-inproc only`):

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
--- a/shell/nightshell.cpp
+++ b/shell/nightshell.cpp
@@ -31,6 +31,10 @@
 #include "runtime/Night.h"
 #include "runtime/NightHooks.h"
 #include "runtime/NightRegistration.h"
+#ifdef NIGHT_TEST_HOOKS
+#  include "js/Conversions.h"  // JS::ToUint32
+#  include "runtime/NightRuntime.h"  // the stamp helpers
+#endif
 #include "shell/jsoptparse.h"
 #include "shell/jsshell.h"
 #include "vm/JSContext.h"
@@ -113,7 +117,84 @@ static bool NightTierEnabled(JSContext* cx, unsigned argc, JS::Value* vp) {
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
+// nightTestStamp(obj, layoutId, nFields, keepBits): the ctor-exit stamp
+// helper on `obj`; with four more arguments (prefix layout ids + 1, 0 for
+// none), the restamp helper. The helpers decide; read the word to see.
+static bool NightTestStamp(JSContext* cx, unsigned argc, JS::Value* vp) {
+  JS::CallArgs args = JS::CallArgsFromVp(argc, vp);
+  if ((args.length() != 4 && args.length() != 8) || !args[0].isObject()) {
+    JS_ReportErrorASCII(cx, "nightTestStamp: (obj, 3 or 7 numbers)");
+    return false;
+  }
+  uint32_t a[7] = {};
+  for (unsigned i = 1; i < args.length(); i++) {
+    if (!args[i].isNumber() || !JS::ToUint32(cx, args[i], &a[i - 1])) {
+      JS_ReportErrorASCII(cx, "nightTestStamp: (obj, 3 or 7 numbers)");
+      return false;
+    }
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
+// or unknown, and when it disagrees with nightTierEnabled().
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
+  if (!JS_DefineFunction(cx, global, "nightClassWord", NightClassWord, 1, 0) ||
+      !JS_DefineFunction(cx, global, "nightTestStamp", NightTestStamp, 4, 0) ||
+      !JS_DefineFunction(cx, global, "nightTestLane", NightTestLane, 0, 0)) {
+    return false;
+  }
+#endif
   return JS_DefineFunction(cx, global, "nightTierEnabled", NightTierEnabled, 0,
                            0) != nullptr;
 }
````

Measured green: `test_cmake_dist.py` `Ran 12 ... OK`; `test_no_test_hooks.py` `Ran 4 ... OK`
on a build with the option ON (53 s) and on one with it OFF (20 s).

**Measured scope facts** (re-measure and put in the PR description):

- `cmp "$B/bin/js" "$BASE/bin/js"` is 0 for the ON build and for the OFF build: `js` is
  byte-identical to the base's. The OFF build's `js-inproc` is byte-identical to the base's.
- The ON build's `js-inproc` holds the six names; `js` holds only `nightTierEnabled` and
  `NightTierEnabled` (the control that shows the scan can find a name).

**Mutants** (measured):

| # | Mutant | Failed |
|---|---|---|
| A | `target_compile_definitions(js PRIVATE NIGHT_TEST_HOOKS=1)` after `night_shell(js)`, built | `test_cmake_dist`: `failures=2` (`off_by_default` gets `['CMakeFiles/js.dir/shell/nightshell.cpp.obj']`; `reach_only` has the extra `js` entry). `test_no_test_hooks`: `test_snapshot_shell_has_no_hooks` (all eight names found, want the two controls), `test_snapshot_image_and_aot_module_have_no_hooks` both subtests (`nightClassWord nightTestLane nightTestStamp nightTierEnabled` twice, want `nightTierEnabled` twice); the `js-inproc` test passes |
| H1 | `nightTestLane` does not compare with the tier | `test_lane_hook_checks_the_marker` |
| H2 | a missing marker means "interpreter" | `test_lane_hook_checks_the_marker` |
| H6 | only "compiled but not active" is checked | `test_lane_hook_checks_the_marker` |
| H3 | `nightClassWord` returns 0 | Task 3 fixture, AOT lane, `test-hooks.js:39` |
| H4 | the eight-argument form calls the stamp helper | fixture, AOT, `:57` (`got 720897, expected 131084`) |
| H5 | the four-argument form calls nothing | fixture, AOT, `:48` (`got 2148204547, expected 131074`) |
| H7 | non-number arguments accepted | fixture, both lanes, `:68` |

H3, H4, H5 and H7 are killed by Task 3's fixture, so run them after Task 3. One more control
at execution (not measured): remove the `#ifdef` pair around the hook block (hooks in both
shells); expected the same failures as mutant A in `test_no_test_hooks.py`, and
`test_cmake_dist.py` green (it sees definitions, not source), which is why both tests exist.

---

### Task 3: the lane marker, the presence check, the fixture, the build line, hosted CI

**Design.**

- `scripts/run-night-tests.sh` exports `NIGHT_TEST_LANE=aot` or `interpreter` once, from the
  variable that already decides the lane, so the normal run (`:64`) and the `--dump-mir` run
  (`:67`) both carry it. A value in the caller's environment is overwritten.
- `nightTestLane()` (Task 2) returns the marker, and throws when it is missing, not one of
  the two values, or disagrees with whether the compiled tier is active, in either direction
  (delta 4). A test that asserts on class words starts with `const lane = nightTestLane()`.
- Before the first test the runner runs the shell once (`-e`, interpreter, about 0.1 s) and
  requires the exact line `night-test-hooks: present`; otherwise it prints
  `the shell of <build> has no test hooks: configure it with -DNIGHT_TEST_HOOKS=ON` and exits
  2. Any other answer, including no output or a crash, is "absent".

**Red commit** (`test: the night-test runner marks the lane and needs the test hooks`):

1. `scripts/tests/test_run_night_tests.py`. The fakes answer the probe (`HOOKS_PROBE`); without
   that line 8 of the 10 existing tests fail under the presence check (measured), which is
   the reason the fakes change in the red commit:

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
@@ -22,7 +27,7 @@ class NightTestHarnessTests(unittest.TestCase):
     def shell(self):
         wrapper = self.root / "build/bin/inproc-shell.sh"
         wrapper.parent.mkdir(parents=True, exist_ok=True)
-        wrapper.write_text('#!/usr/bin/env bash\nexec bash "$@"\n')
+        wrapper.write_text('#!/usr/bin/env bash\n' + HOOKS_PROBE + 'exec bash "$@"\n')
         wrapper.chmod(0o755)
 
     def run_harness(self):
@@ -86,7 +91,7 @@ class NightTestHarnessTests(unittest.TestCase):
         wrapper = self.root / "build/bin/inproc-shell.sh"
         wrapper.parent.mkdir(parents=True, exist_ok=True)
         wrapper.write_text(
-            "#!/usr/bin/env bash\n"
+            "#!/usr/bin/env bash\n" + HOOKS_PROBE +
             '[ "${NIGHT_OPTIONS:-}" = --dump-mir ] && printf \'%s\\n\' "$NIGHT_DUMP"\n'
             'exit 0\n')
         wrapper.chmod(0o755)
@@ -135,13 +140,62 @@ class NightTestHarnessTests(unittest.TestCase):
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
+    def test_shell_without_test_hooks_stops_before_the_first_test(self):
+        # Each answer is a shell that cannot be shown to have the hooks: it
+        # says it has none, says nothing, fails, or says more than the line.
+        for answer in ('echo "night-test-hooks: absent"; exit 0', "exit 0", "exit 3",
+                       'echo "night-test-hooks: present"; echo ReferenceError; exit 0'):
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

2. new `tests/jit-test/night/test-hooks.js`:

````js
// |night-test| setpref=experimental.inline_simple_field_initializers=true
//
// The test-only shell globals of a -DNIGHT_TEST_HOOKS=ON build (shell/nightshell.cpp):
// nightTestLane, nightClassWord, nightTestStamp.
const SENTINEL = 0x80000000, SLOTS = 0x20000, ADV_INELIGIBLE = 0x40000;
const key = w => (w >>> 18) & 0xfff, id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;

const lane = nightTestLane();
assertEq(lane === "aot" || lane === "interpreter", true);
const aot = lane === "aot";

var mid = 0, foreign = 0, own = 0;
class P {
  x = 0;
  y = -1;
  constructor(a, probe) {
    if (probe) {
      mid = nightClassWord(this);
      // A layout id that is not this allocation's key: the stamp helper refuses.
      nightTestStamp(this, key(mid) + 6, 2, SLOTS);
      foreign = nightClassWord(this);
      // Its own: the helper stamps it.
      nightTestStamp(this, key(mid) - 1, 2, SLOTS);
      own = nightClassWord(this);
    }
    this.z = a;
  }
}
class A { constructor(a) { this.a = a; } }
var p, q;
for (var i = 0; i < 300; i++) { p = new P(i, false); q = new A(i); }
var wp = nightClassWord(p), wq = nightClassWord(q);
var early = new P(1, true);
print(lane, [mid, foreign, own, wp, wq, nightClassWord(early)].map(w => (w >>> 0).toString(16)).join(" "));
if (aot) {
  // A finished instance: a stamped id, SLOTS, and not the other class's id.
  assertEq(constructing(wp), false);
  assertEq(id(wp) !== 0 && (wp & SLOTS) !== 0, true);
  assertEq(id(wq) !== 0 && id(wq) !== id(wp), true);
  // Inside the constructor after the two field defines: under construction
  // for P's layout, both fields in the set, SLOTS.
  assertEq(constructing(mid), true);
  assertEq(key(mid), id(wp));
  assertEq(id(mid), 0b11);
  assertEq((mid & SLOTS) !== 0, true);
  assertEq(foreign, mid);
  assertEq(own >>> 0, (id(wp) | SLOTS) >>> 0);
  // The restamp helper: through a prefix id it advances, keeping the kept
  // bits; not without the prefix, and not past the object's slots.
  var w = nightClassWord(q);
  nightTestStamp(q, id(w) + 10, 1, SLOTS, 0, 0, 0, 0);
  assertEq(nightClassWord(q), w);
  nightTestStamp(q, id(w) + 10, 99, SLOTS, id(w), 0, 0, 0);
  assertEq(nightClassWord(q), w);
  nightTestStamp(q, id(w) + 10, 1, SLOTS, 0, 0, 0, id(w));
  assertEq(nightClassWord(q), (id(w) + 11) | SLOTS);
} else {
  // The interpreter never stamps, and the helpers have nothing to advance.
  for (var v of [mid, foreign, own, wp, wq]) assertEq(v, 0);
  nightTestStamp(q, 3, 1, SLOTS, 1, 0, 0, 0);
  assertEq(nightClassWord(q), 0);
}
// Arguments are checked.
for (var bad of [() => nightClassWord(1), () => nightTestStamp(q, 1), () => nightTestStamp(1, 1, 1, 1), () => nightTestStamp(q, 1, "1", 1)]) {
  var threw = false;
  try { bad(); } catch (e) { threw = true; }
  assertEq(threw, true);
}
````

Predicted red:

- `python3 -m unittest scripts/tests/test_run_night_tests.py`: `Ran 12 tests`, `FAILED
  (failures=7)` (measured): three subtests of `test_lane_marker_reaches_every_shell_run`
  (for example `['test lane=unset off=unset', 'dump lane=unset off=unset'] != ['probe
  lane=aot off=1', 'test lane=aot off=unset', 'dump lane=aot off=unset']`) and four of
  `test_shell_without_test_hooks_stops_before_the_first_test` (`0 != 2 : night tests: 1
  passed, 0 failed`).
- `scripts/run-night-tests.sh "$B"` on Task 2's ON build: `FAIL
  tests/jit-test/night/test-hooks.js` in both lanes, `147 passed, 1 failed`. The direct run
  without a marker prints `Error: nightTestLane: NIGHT_TEST_LANE is not aot or interpreter`
  and exits 3 (measured); the runner's summary line is derived.

**Green commit** (`feat: run-night-tests.sh marks the lane and requires the test hooks`):

````diff
--- a/scripts/run-night-tests.sh
+++ b/scripts/run-night-tests.sh
@@ -35,6 +35,19 @@ if [ ! -s "$tests" ]; then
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
+# The tests use the shell's test-only globals; ask the shell once.
+hooks='print(["nightClassWord", "nightTestStamp", "nightTestLane"].every(n => typeof this[n] === "function") ? "night-test-hooks: present" : "night-test-hooks: absent")'
+if [ "$(NIGHT_INPROCESS_OFF=1 "$build/bin/inproc-shell.sh" -e "$hooks" 2>&1)" != "night-test-hooks: present" ]; then
+  echo "the shell of $build has no test hooks: configure it with -DNIGHT_TEST_HOOKS=ON" >&2
+  exit 2
+fi
 fail=0
 pass=0
 skipped=0
````

Measured green: `test_run_night_tests.py` `Ran 12 ... OK`. `scripts/run-night-tests.sh` on the
ON build: `148 passed, 0 failed` in the AOT lane (strict, 1 m 49 s) and in the interpreter
lane (base: 147). On the base build it exits 2 after 0.1 s with the message.
`test-hooks.js` also passes under `--pipeline baseline --strict-coverage` and `--pipeline mir
--mir-stress 3 --strict-coverage` and in the `--dump-mir` run.

What the fixture pins (measured words; AOT, default pipeline: mid-construction `0x800b0003`,
after the refused foreign stamp `0x800b0003`, after the own stamp `0x20002`, finished
instances `0xb0002` and `0xb0001`; under `--pipeline baseline` and `--mir-stress 3` the first
two are `0x800a0003`; interpreter: all 0). The fixture asserts relations, not these numbers,
so it holds in all four configurations hosted CI runs (delta 5).

**Docs and CI commit** (`ci: build the hosted test lane with NIGHT_TEST_HOOKS; docs: name the option`):

- `AGENTS.md` Build (`:43-45`): add `-DNIGHT_TEST_HOOKS=ON` to the `cmake -S` example, and
  after the block one sentence: "`-DNIGHT_TEST_HOOKS=ON` gives the test lane's shell
  (`js-inproc`) the test-only globals that `scripts/run-night-tests.sh` requires; `js`, the
  snapshot flow's shell, never has them (`scripts/tests/test_no_test_hooks.py`)."
- `.github/workflows/engine-release.yml:123` and `scripts/check-engine-release.sh:52`: append
  ` -DNIGHT_TEST_HOOKS=ON` to the configure line, the same text in both.
- A new step in `engine-release.yml`, before "Local regressions" (it may not mention `cmake`,
  `check-engine-release.sh:194-198`; it does not):

```yaml
      # The test-only shell globals: absent from js and from a snapshot image
      # made with it, present in the test lane's shell.
      - name: Test hooks scope
        if: ${{ !cancelled() && steps.build.outcome == 'success' }}
        run: NIGHT_TEST_BUILD=build python3 -m unittest -v scripts/tests/test_no_test_hooks.py
```

Checks (measured): with both lines changed `scripts/check-engine-release.sh` prints
`check-engine-release: ok`, and `test_check_engine_release.py` is `Ran 29 ... OK`. Control:
with only one of the two lines changed it exits 1 with `step 'Build NightMonkey against the
release' must be exactly:`. Run `actionlint` on the workflow when available.

`jstests.yml` and `jstests-aot.yml` call the same engine workflow, so their `js-inproc` gets
the hooks too. They add three own properties to the global that already has
`nightTierEnabled`; no jstest is expected to notice. If one does, that is a finding to
report, not something to hide by building twice.

---

### Task 4: `tools/census-check.py`

**Use.** `census-check.py --op MNEMONIC --count N [--allow-exit SID:PC]... OUTPUT`, where
`OUTPUT` is the combined stdout and stderr of **one** shell run with
`NIGHT_OPTIONS="--mir-exit-census --block-census"` (spec `:845-852`).

- Rule 1 (complete join): exactly one `night: census sites` line; static lines of both kinds;
  each id has one static line and one count line; every count with `n > 0` resolves. A line
  that starts `night: mir exit`, `night: mir block` or `night: census` and cannot be read is
  a failure, not skipped.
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
EXIT_TAKEN = "night: census kind 90 id 1 n 500\nnight: census kind 98 id 6 n 500\n"


def check(text, *options):
    with tempfile.TemporaryDirectory() as tmp:
        output = Path(tmp) / "census.txt"
        output.write_text(text)
        result = subprocess.run(
            [sys.executable, CHECKER, *(options or ("--op", "publish_layout", "--count", "500")), output],
            capture_output=True, text=True, check=False)
    return result.returncode, result.stdout.splitlines()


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
        self.assert_fails((GREEN + EXIT_TAKEN).replace("night: mir exit 1 sid#11 pc 13 Continue\n", ""),
                          "rule 1: kind 90 id 1 n 500 has no static line")

    def test_rule_1_ambiguous_or_unreadable(self):
        self.assert_fails(GREEN + "night: mir block 9 sid#12 b0 publish_layout return\n",
                          "rule 1: two static lines for kind 98 id 9")
        self.assert_fails(GREEN + "night: census kind 98 id 9 n 1\n",
                          "rule 1: two counts for kind 98 id 9",
                          "rule 3: blocks with publish_layout ran 1 times, expected 500")
        self.assert_fails(GREEN + "night: mir exit 3 sid#11 at 30 Continue\n",
                          "rule 1: unreadable census line: night: mir exit 3 sid#11 at 30 Continue")
        self.assert_fails(GREEN + GREEN,
                          *[f"rule 1: two static lines for kind 98 id {i}" for i in (0, 1)],
                          "rule 1: two static lines for kind 90 id 0",
                          *[f"rule 1: two static lines for kind 98 id {i}" for i in (2, 3, 4, 5, 6)],
                          "rule 1: two static lines for kind 90 id 1",
                          *[f"rule 1: two static lines for kind 98 id {i}" for i in (7, 8)],
                          "rule 1: two static lines for kind 90 id 2",
                          "rule 1: two static lines for kind 98 id 9",
                          *[f"rule 1: two counts for kind 98 id {i}" for i in (0, 2, 3, 4, 5, 7, 9)],
                          "rule 1: 2 `night: census sites` lines, expected 1 (one census-enabled run)")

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
        self.assert_fails(GREEN + EXIT_TAKEN, "rule 2: exit 1 sid#11 pc 13 taken 500 times")
        status, lines = check(GREEN + EXIT_TAKEN, "--op", "publish_layout", "--count", "500",
                              "--allow-exit", "11:13")
        self.assertEqual((status, lines), (0, [
            "census: ok: 3 exit sites, 1 taken (1 allowed); 1 blocks with publish_layout, entered 500 times"]))
        # An allowance for another pc does not cover it, and is itself stale.
        self.assert_fails(GREEN + EXIT_TAKEN, "rule 2: exit 1 sid#11 pc 13 taken 500 times",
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
        for options in (("--op", "publish_layout"), ("--count", "500"),
                        ("--op", "publish_layout", "--count", "500", "--allow-exit", "11")):
            with self.subTest(options=options):
                self.assertEqual(check(GREEN, *options)[0], 2)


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

Predicted red (derived; the tool does not exist): every test that runs the tool fails,
because `python3 tools/census-check.py` exits 2 with `can't open file`; without
`NIGHT_TEST_BUILD`, `Ran 9 tests ... FAILED (failures=7, skipped=2)`. Record the real line.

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
  1. Complete join. One `night: census sites` line; static lines of both
     kinds; every static id once; every exit or block count once, and each
     with n > 0 names exactly one static line.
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
SITES = re.compile(r"night: census sites \d+")
CLAIMED = ("night: mir exit ", "night: mir block ", "night: census ")


def check(text, op, want, allowed):
    failures = []
    static = {EXIT: {}, BLOCK: {}}
    counts = {EXIT: {}, BLOCK: {}}
    sites = 0
    for line in text.splitlines():
        if not line.startswith(CLAIMED):
            continue
        if m := STATIC_EXIT.fullmatch(line):
            kind, ident, record = EXIT, int(m[1]), (int(m[2]), int(m[3]))
        elif m := STATIC_BLOCK.fullmatch(line):
            kind, ident, record = BLOCK, int(m[1]), m[4].split()
        elif m := COUNT.fullmatch(line):
            kind, ident = int(m[1]), int(m[2])
            if kind in counts:
                if ident in counts[kind]:
                    failures.append(f"rule 1: two counts for kind {kind} id {ident}")
                counts[kind][ident] = int(m[3])
            continue
        elif SITES.fullmatch(line):
            sites += 1
            continue
        else:
            failures.append(f"rule 1: unreadable census line: {line}")
            continue
        if ident in static[kind]:
            failures.append(f"rule 1: two static lines for kind {kind} id {ident}")
        static[kind][ident] = record
    if sites != 1:
        failures.append(f"rule 1: {sites} `night: census sites` lines, expected 1 (one census-enabled run)")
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


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("output")
    ap.add_argument("--op", required=True, help="the mnemonic rule 3 counts")
    ap.add_argument("--count", required=True, type=int, help="how often its blocks must have run")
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

Measured green: `Ran 9 ... OK (skipped=2)` without a build; `Ran 9 ... OK` with
`NIGHT_TEST_BUILD` on the ON build. Live output: `ctor.js` gives `census: ok: 663 exit sites,
0 taken (0 allowed); 1 blocks with publish_layout, entered 500 times`; `exits.js` gives
`census: FAIL rule 2: exit 5 sid#17 pc 40 taken 64 times`. (`exits.js` reads a top-level
`class` binding from a function: each call pays 16 exits at the binding check at pc 40. That
is the live rule-2 control, and the reason 1b's fixtures keep the driver loop at top level or
use `var P = class`, delta 6.)

Then extend the hosted step of Task 3: rename it "Test hooks scope and census checker" and
append ` scripts/tests/test_census_check.py` to its command (measured: the two files in one
`unittest` invocation with `NIGHT_TEST_BUILD`, `Ran 13 ... OK` once Task 2's fourth test is
in; `Ran 12` was measured before it).

**Mutants** (measured; one case, `n 501`, was added because C3 first survived):

| # | Mutant (summary; the exact edit is recorded at execution) | Failed tests |
|---|---|---|
| C1 | unmapped ids accepted | `no_census`, `unmapped_ids` |
| C2 | taken exits not reported | `rule_2` |
| C3 | block sum compared with `>=` | `rule_3` |
| C4 | block sum not compared | `rule_3` |
| C5 | duplicate static ids accepted | `ambiguous`, `no_census` |
| C6 | duplicate count lines accepted | `ambiguous` |
| C7 | two `census sites` lines accepted | `ambiguous` |
| C8 | a stale allowance accepted | `rule_2` |
| C9 | an output without census lines passes | `no_census` |
| C10 | the exit status is always 0 | five tests |
| C11 | an allowance matches any exit of the script | `rule_2` |

The prototype's mutant list named the tests by these short names; at execution give the full
test names and the first failing message per mutant.

---

### Task 5: `tools/diff-facts.py --fail-on-diff`

**Design.** With the flag: exit 1 when either input has no fact rows (an empty file, or
comments and `meta` lines only), or when any table has a site only in the old dump, only in
the new one, or in both with different values; one `diff-facts: FAIL: ...` line per reason.
Otherwise `diff-facts: ok: <tables> tables, <rows> rows agree` and exit 0. `--table` and
`--script` with the flag are a usage error (exit 2). Without the flag nothing changes: exit
0 whatever is found. `meta` lines are printed, as today, and not compared (delta 12).

**Red commit** (`test: diff-facts.py --fail-on-diff on identical, differing and empty dumps`):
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

    def test_filters_are_rejected_in_the_mode(self):
        for option in (("--table", "ctor_nslots"), ("--script", "11")):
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

Predicted red (measured on the unchanged tool): `Ran 6 tests ... FAILED (failures=8)`: every
subtest that passes `--fail-on-diff` gets status 2 from argparse (`unrecognized arguments`),
the filter test also misses its message; `test_without_the_mode_a_difference_still_only_reports`
passes.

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
+status is 1 when an input has no fact rows, or a table has a site only-old,
+only-new or conflicting (one `diff-facts: FAIL: ...` line each), and 0 with
+a `diff-facts: ok: ...` line otherwise. --table and --script are refused in
+that mode, so a filter cannot empty the comparison. `meta` lines are shown,
+not compared.
 """
 
 import argparse
@@ -45,7 +53,13 @@ def main():
     ap.add_argument(
         "--show", type=int, default=0, help="print up to N example keys per bucket"
     )
+    ap.add_argument(
+        "--fail-on-diff", action="store_true",
+        help="exit 1 on any difference, or on an input without fact rows",
+    )
     args = ap.parse_args()
+    if args.fail_on_diff and (args.table or args.script):
+        ap.error("--fail-on-diff compares every table and script: no --table or --script")
 
     meta_a, a = parse(args.old)
     meta_b, b = parse(args.new)
@@ -65,6 +79,8 @@ def main():
     hdr = f"{'table':<20} {'only-old':>9} {'only-new':>9} {'agree':>9} {'conflict':>9}"
     print(hdr)
     print("-" * len(hdr))
+    failures = [f"{p} has no fact rows" for p, t in ((args.old, a), (args.new, b)) if not t]
+    agreeing = 0
     for t in names:
         ta, tb = a.get(t, {}), b.get(t, {})
         keys_a, keys_b = set(ta), set(tb)
@@ -80,6 +96,11 @@ def main():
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
@@ -92,7 +113,13 @@ def main():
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

Measured green: `Ran 6 ... OK`.

**Mutants** (measured):

| # | Mutant | Failed |
|---|---|---|
| D1 | always exit 0 | `a_row_or_a_table_on_one_side_fails`, `an_input_without_rows_fails`, `one_differing_row_fails` |
| D2 | empty inputs accepted | `an_input_without_rows_fails` |
| D3 | only the old input checked for rows | `an_input_without_rows_fails` |
| D4 | conflicts ignored | `one_differing_row_fails` |
| D5 | only-new ignored | `a_row_or_a_table_on_one_side_fails` |
| D6 | only-old ignored | `a_row_or_a_table_on_one_side_fails` |
| D7 | filters accepted with the flag | `filters_are_rejected_in_the_mode` |
| D8 | `--script` accepted with the flag | `filters_are_rejected_in_the_mode` |
| D9 | the mode is on without the flag | `without_the_mode_a_difference_still_only_reports` |

(The mutant runs were made while the "identical" test still expected a wrong table count, so
that test failed in every run and is left out of the table; re-run them against the
corrected test.)

---

## Verification (maps to AGENTS.md "Verification")

Machine: 4 cores, 15 GB RAM; one heavy job at a time. Every command prints its own exit
status; with a pipe, `set -o pipefail` or `${PIPESTATUS[0]}`.

**Disk.** About 6 GB is free. A CMake build directory configured with
`-DNIGHT_CARGO_TARGET_DIR` pointing at an existing cargo directory is about 90 MB; a full one
is 1.9 GB; a debug `cargo test` target is about 1.6 GB. Check `df -h /home/user` before each
build. The prototype's scratch directories are still on disk (the `rm` guard): ask the
coordinator to remove
`/tmp/claude-0/-home-user/8ff1d07d-7613-59f2-8974-8d4676fbe28e/scratchpad` if space is short.

```sh
cd /home/user/nightmonkey/.worktrees/pr-t
R=/home/user/nm-engine/rel161-5
BASE=/home/user/nm-engine/build-prk        # base reference: pr-k's head has 0172c25's non-doc tree
B=/home/user/nm-engine/build-prt           # this branch, NIGHT_TEST_HOOKS=ON
BOFF=/home/user/nm-engine/build-prt-off    # this branch, option off
L=/home/user/nm-logs/pr-t; mkdir -p "$L"
```

Confirm the base reference before relying on it (`build-prh` is at `bf5cae7` and is not the
base for T):

```sh
git -C /home/user/nightmonkey/.worktrees/pr-k diff --quiet 0172c25 HEAD -- . ':!docs'; echo "exit $?"   # 0
grep -c "SPIDERMONKEY_DIST:PATH=$R/spidermonkey" "$BASE/CMakeCache.txt"                                # 1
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
base's counts. Clippy was not run on the prototype.

**Builds** (two: the option on, and off):

```sh
cmake -S . -B "$B" -DSPIDERMONKEY_DIST="$R/spidermonkey" -DNIGHT_TOOLCHAIN_ROOT="$R/toolchain/clang" \
  -DNIGHT_SYSROOT="$R/toolchain/sysroot-wasm32-wasi" -DNIGHT_TEST_HOOKS=ON > "$L/configure.log" 2>&1; echo "exit $?"
cmake --build "$B" -j4 > "$L/build.log" 2>&1; echo "exit $?"; test -x "$B/bin/inproc-shell.sh"; echo "exit $?"
# the same into "$BOFF" without -DNIGHT_TEST_HOOKS=ON
cmp "$B/bin/js" "$BASE/bin/js"; echo "exit $?"            # 0: js unchanged   (only if Task 1 leaves js alone: see note)
cmp "$BOFF/bin/js-inproc" "$BASE/bin/js-inproc"; echo "exit $?"
```

Note on the two `cmp` lines: in the prototype the Rust artifacts were K's, so the C++ and
CMake changes alone were compared. If `js` or `js-inproc` links the Rust printer, Task 1
changes their bytes and the comparison must be made on the commit before Task 1's green
commit is included, or between `$B/bin/js` and `$BOFF/bin/js` (always 0) plus the name scan
of `test_no_test_hooks.py`. State in the PR which one was run.

**Script tests** (the hosted `scripts` job runs the first line):

```sh
python3 -m unittest discover -s scripts/tests -v > "$L/scripts.log" 2>&1; echo "exit $?"; tail -4 "$L/scripts.log"
NIGHT_TEST_BUILD="$B"    python3 -m unittest -v scripts/tests/test_no_test_hooks.py scripts/tests/test_census_check.py; echo "exit $?"
NIGHT_TEST_BUILD="$BOFF" python3 -m unittest -v scripts/tests/test_no_test_hooks.py; echo "exit $?"
scripts/check-engine-release.sh; echo "exit $?"
bash -n scripts/run-night-tests.sh; echo "exit $?"
```

Totals to read, not exit codes alone: discovery at base is `Ran 199` (here `failures=22,
skipped=2`, the `rm` guard); T adds 3 + 4 + 2 + 9 + 6 = 24 tests, so `Ran 223`, with the same
22 failures here and 4 + 2 more skipped without `NIGHT_TEST_BUILD` (`skipped=8`); on a
machine with `rm`, 0 failures. With `NIGHT_TEST_BUILD="$B"` the second line is `Ran 13 ...
OK` with no skip; the third `Ran 4 ... OK` (the OFF half, local only, recorded in the PR;
spec `:810-812`).

**Night tests** (both lanes, then the two tiers hosted CI runs):

```sh
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage scripts/run-night-tests.sh "$B" > "$L/night-aot.log" 2>&1; echo "exit $?"
NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B" > "$L/night-interp.log" 2>&1; echo "exit $?"
for o in "--pipeline baseline --strict-coverage" "--pipeline mir --mir-stress 3 --strict-coverage"; do
  NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS="$o" scripts/run-night-tests.sh "$B"; echo "exit $?"; done
scripts/run-night-tests.sh "$BOFF"; echo "exit $?"     # 2, with the -DNIGHT_TEST_HOOKS=ON message
scripts/ci-suite.sh local differential                 # as hosted CI runs it; see delta 4
```

Each summary reads `148 passed, 0 failed`. jit-tests and jstests: T changes no runtime or
compiler behaviour; run the `JIT_SUBSET` that hosted CI runs on a PR in both lanes
(`scripts/ci-suite.sh jit`) to show the extra globals disturb nothing, and state the counts.

**Snapshot flow** (AGENTS.md asks for it on shell changes): covered by
`test_snapshot_image_and_aot_module_have_no_hooks`, which builds an image with `nightmonkey
--shell js` and runs the snapshot and the AOT module.

**Where each check runs**

| Check | Local | Hosted |
|---|---|---|
| Rust tests (Task 1) | `cargo test --workspace` | `ci.yml` Rust jobs (`:82-92`) |
| `test_cmake_dist.py` scope tests | discovery | `ci.yml:156` (`scripts` job; needs `cmake`, as its existing tests do) |
| `test_no_test_hooks.py`, option ON | `NIGHT_TEST_BUILD=$B` | new step in `engine-release.yml`, both lanes' jobs |
| `test_no_test_hooks.py`, option OFF | `NIGHT_TEST_BUILD=$BOFF` | **not in CI** (needs a second build); recorded in the PR |
| runner unit tests | discovery | `ci.yml:156` |
| `test-hooks.js` | the four runner invocations above | `ci-suite.sh local` (both lanes) and the two tier steps; the differential smoke runs it without marker or directives, where it throws identically in both lanes and proves nothing |
| census unit tests | discovery | `ci.yml:156` |
| census live tests | `NIGHT_TEST_BUILD=$B` | the same new step |
| `test_diff_facts.py` | discovery | `ci.yml:156` |
| pinned configure line | `check-engine-release.sh` | `ci.yml:154` |

In the `scripts` job the build-level tests print `skipped 'NIGHT_TEST_BUILD is not set ...'`;
that skip is expected there and only there. The step in `engine-release.yml` sets the
variable, and with it set nothing skips.

## Estimates

| | Lines added (prototype, `git diff --numstat`) |
|---|---|
| Production: `shell/nightshell.cpp` | 81 (about 60 without comments and blank lines) |
| Production: `compiler/src/mir/parse.rs`, `print.rs` | 42 + 21 = 63, 2 removed |
| Production: `CMakeLists.txt` | 9 |
| **Production total** | **153 added; about 120 without comments** |
| Tooling (not counted by the spec): `census-check.py` 121, `diff-facts.py` 28, `run-night-tests.sh` 13, workflow and pinned line 9 | 171 |
| Tests: Rust 97; Python 173 + 76 + about 125 + 34 + 57; `test-hooks.js` 69 | about 630 |
| Fixtures: census 7, facts dumps 44 | 51 |

**The production size is over the spec's estimate (60-85): 1.4x of its upper bound without
comments, 1.8x with them.** It is under the 2x line of org.md "Proportion", and is reported
here so the user can decide. Where it went: the parser's entry reader with its three refusals
(42 lines; the spec counted "read back by the parser" as a few lines), the third hook
(`nightTestLane`, 24 lines; the spec has the shell "pass the marker through"), and argument
checking in `nightTestStamp`. Five tasks (spec: six).

Test lines are about four times the production lines. What that surface is: five independent
instruments, each with its own negative controls (scope: 3 configure tests and 4 build
tests; runner: 2; census: 7 recorded and 2 live; facts: 6; dump: 2).

## Spec deltas (found by reading `0172c25` and by the prototype; none is silently adopted)

1. **Line references.** The spec's are from `330ea26`. At `0172c25`: the census print is
   `NightRuntime.cpp:4963-4986` (spec `5005-5015`); `nightTierEnabled` and `DefineGlobals`
   are `nightshell.cpp:110-119`; the `js` / `js-inproc` block is `CMakeLists.txt:362-375`.
2. **Where the absence test runs.** The spec puts it in `scripts/tests/` and in hosted CI
   "from that same build". `scripts/tests/` is discovered by the `scripts` job, which has no
   build. Plan: the test is gated on `NIGHT_TEST_BUILD` (the existing pattern of
   `test_debug_env.py`) and a new step in `engine-release.yml` runs it on the build. The
   image is run under `wasm-jit-runner`, so no `wasmtime` is needed.
3. **Three hook names, and the probe does not spell them.** The spec says "`typeof` of both
   names". There are three globals (`nightTestLane`, delta 4), and the test enumerates the
   globals whose names start with `night`, because a program that spells a name puts it in
   the snapshot image.
4. **Lane marker.** The spec: the runner sets it, "the shell passes it through", a test throws
   when it is missing or unknown or "the lane is compiled and the tier is not active". Plan:
   the marker is the environment variable `NIGHT_TEST_LANE` (`wasm-jit-runner` passes the
   environment on, `wasm-jit-runner/src/main.rs:156`); `nightTestLane()` does the three
   checks in the shell, once, instead of in every test, and also refuses "interpreter" with
   the tier active. Consequence: `scripts/aot-differential.py` runs every file of
   `tests/jit-test` in both lanes with no marker and no directive (`:123-132`), so a
   probe test throws the same error in both lanes there and compares `same`. The smoke
   proves nothing for such tests and ignores `setpref`; 1b must not count it as coverage.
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
   alone when the table has none); `*` for an empty slot before a used one; an entry that no
   instruction names is not printed and so does not round-trip; one entry given twice with
   different words is a parse error.
9. **Configure-time refusal (not in the spec).** `NIGHT_TEST_HOOKS=ON` with
   `NIGHT_INPROCESS=OFF` or `NIGHT_INPROC_HOST=yurt` is a `FATAL_ERROR`. Three lines; it
   keeps the hooks out of a Yurt-hosted shell and turns a useless ON into an error.
10. **The presence check changes who can run the night tests.** A default build can no longer
    run `scripts/run-night-tests.sh` (it stops with the message), so the `AGENTS.md` build
    example gets the option, and the eight unit-test fakes of the runner answer the probe.
    `yurt-firefox` runs `ci-suite.sh jit` and the snapshot round trip, not the local suite
    (checked at its `8d1d951`); its `baseline/qualification.md` mentions a manual
    `ci-suite.sh local both`, which will need the option.
11. **Base reference build.** `/home/user/nm-engine/build-prh` is at `bf5cae7`. T's base
    reference is `/home/user/nm-engine/build-prk` (`pr-k`'s head has `0172c25`'s tree
    outside `docs/`).
12. **`--fail-on-diff` ignores `meta` lines** (`n_classes`, `n_cons`): the spec names tables
    only. "No tables or no rows" is implemented as "no fact rows". The `private_inits`
    allowance is 1b's.
13. **`docs/agents/org.md` is an older copy** of the organisation rules (it lacks "Review
    before you push"); the spec's open question 5 already records the copy problem. This
    plan follows the stricter text.

## Open choices for the user

1. Production size, 1.4x to 1.8x of the estimate's upper bound (see Estimates): accept, or
   cut (candidates: drop delta 9's refusal, 3 lines; drop the parser's "given twice" check).
2. Lane marker as planned (runner exports, shell validates), or derived by the shell from
   its own flags with no runner part. The plan follows the spec's "the runner sets".
3. Delta 9's configure-time refusal: keep or drop.
4. The differential smoke ignores directives and the marker (delta 4): leave for 1b, fix in
   its own PR, or exclude probe tests from the smoke.
5. Tier-dependent words (delta 5): decide in 1a/1b's plans whether probe tests assert per
   pipeline.
6. The hooks reach the scheduled jstests builds too (one engine workflow): accept, or give
   that workflow an input to leave the option off.

## Review log

(empty)
