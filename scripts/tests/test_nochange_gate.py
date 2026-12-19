"""scripts/nochange-gate.sh: each check passes on equal builds and fails alone.

The hermetic class runs the gate on two stub builds whose inproc-shell.sh
replays canned text in the recorded formats (a facts dump, the --dump-mir
text on stderr, the program output on stdout) and records its arguments.
Each failing case is the green pair with one defect. With NIGHT_TEST_BUILD
(a built CMake build directory) the live class runs the gate on that build
against itself, so a change of the MIR text format is a failure here and not
a gate that silently compares nothing.
"""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
GATE = REPO / "scripts/nochange-gate.sh"
BUILD = os.environ.get("NIGHT_TEST_BUILD")
PROP = "tests/jit-test/night/mir-ctor-init-prop.js"  # sets the pref itself
EQ = "tests/jit-test/night/constant-strict-eq.js"  # sets no pref
# The gate's inputs from the environment, cleared so a caller's do not leak into a case.
CLEARED = ("EXPECT_SHIFT", "NOCHANGE_DOCTOR", "NIGHT_WASM_SHELL", "NIGHT_RUNNER", "NIGHT_OPTIONS")
PREF_OFF = "--setpref=experimental.inline_simple_field_initializers=false"

STUB = """\
#!/usr/bin/env bash
# A stub build: replays canned/NAME.{facts,mir,stdout,status} and records its arguments.
# Like scripts/inproc-shell.sh.in it honours NIGHT_WASM_SHELL and NIGHT_RUNNER: the run
# replayed is that of the build whose shell (or, when it is another build's, runner) ran.
here=$(cd "$(dirname "$0")/.." && pwd)
shell=${NIGHT_WASM_SHELL:-$here/bin/js-inproc} runner=${NIGHT_RUNNER:-$here/bin/wasm-jit-runner}
src=$(cd "$(dirname "$shell")/.." && pwd)
[ "$(cd "$(dirname "$runner")/.." && pwd)" = "$here" ] || src=$(cd "$(dirname "$runner")/.." && pwd)
for a in "$@"; do last=$a; done
name=$(basename "$last" .js)
echo "$name $*" >> "$here/args.log"
set -- $NIGHT_OPTIONS
while [ $# -gt 0 ]; do [ "$1" = --dump-facts ] && { facts=$2; shift; }; shift; done
c=$src/canned/$name
# The real runner writes no dump to a relative --dump-facts path; neither does the stub.
if [ -f "$c.facts" ] && [ "${facts#/}" != "$facts" ]; then cp "$c.facts" "$facts"; echo "likelier: facts dump written to $facts" >&2; fi
[ -f "$c.mir" ] && cat "$c.mir" >&2
[ -f "$c.stdout" ] && cat "$c.stdout"
exit "$(cat "$c.status" 2>/dev/null || echo 0)"
"""

FACTS = "# night-facts-dump v1\nmeta n_classes = 1\nctor_layouts 1 = 0x1\narg_types 43:0 = 0x8000\n"
MIR = """\
func @s43 (formals=0) {
    method.load v54 A_CELL, get, s43 -> ok b1(v55: obj{Function(s43)}), fail b2
    v9 = method.load v54 B_CELL, get, s43 -> ok b1, fail b2
}
"""


def mir(a=1000, b=1016):
    return MIR.replace("A_CELL", str(a)).replace("B_CELL", str(b))


class GateTests(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.tmp = Path(d.name)
        for side in ("old", "new"):
            (self.tmp / side / "bin").mkdir(parents=True)
            (self.tmp / side / "canned").mkdir()
            shell = self.tmp / side / "bin/inproc-shell.sh"
            shell.write_text(STUB)
            shell.chmod(0o755)
            for f in ("js-inproc", "wasm-jit-runner"):
                (self.tmp / side / "bin" / f).write_text(f"{f} of {side}\n")
        # The green pair: equal facts and output, both cells moved by 8.
        self.canned("old", "mir-ctor-init-prop", mir=mir())
        self.canned("new", "mir-ctor-init-prop", mir=mir(1008, 1024))
        self.out = self.tmp / "out"

    def canned(self, side, name, facts=FACTS, mir=None, stdout="ok\n", status=None):
        d = self.tmp / side / "canned"
        for ext, text in (("facts", facts), ("mir", mir), ("stdout", stdout), ("status", status)):
            f = d / f"{name}.{ext}"
            if text is None:
                f.unlink(missing_ok=True)
            else:
                f.write_text(text)

    def write(self, name, text):
        f = self.tmp / name
        f.write_text(text)
        return str(f)

    def gate(self, progs=(PROP,), mode="default", shift="8", nomir=None, tables=None, doctor=None, args=None,
             extra_env=None, stdin=None):
        env = {k: v for k, v in os.environ.items() if k not in CLEARED}
        env.update(extra_env or {})
        if shift is not None:
            env["EXPECT_SHIFT"] = shift
        if doctor is not None:
            env["NOCHANGE_DOCTOR"] = doctor
        if args is None:
            args = [str(self.tmp / "old"), str(self.tmp / "new"), str(self.out), mode,
                    self.write("manifest", "".join(p + "\n" for p in progs))]
            if nomir is not None or tables is not None:
                args.append(self.write("nomir", "".join(p + "\n" for p in nomir or ())))
            if tables is not None:
                args.append(self.write("tables", "".join(t + "\n" for t in tables)))
        r = subprocess.run(["bash", str(GATE), *args], cwd=REPO, env=env, input=stdin, capture_output=True, text=True)
        return r.returncode, r.stdout + r.stderr

    def assert_fails(self, text, **kw):
        rc, out = self.gate(**kw)
        self.assertEqual(rc, 1, out)
        self.assertIn(text, out)
        return out

    def test_01_equal_builds_with_the_expected_shift_pass(self):
        rc, out = self.gate()
        self.assertEqual(rc, 0, out)
        self.assertIn("1 of 1 manifest programs, 1 equal, 0 failed", out)
        self.assertIn("2 method.load cell pairs checked, each moved by 8", out)

    def test_02_refuses_without_a_canonical_expect_shift(self):
        # The shift is compared as text: 00, 08 and -0 would never equal a computed 0 or 8.
        for shift in (None, "00", "08", "-0"):
            with self.subTest(shift=shift):
                shutil.rmtree(self.out, ignore_errors=True)
                rc, out = self.gate(shift=shift)
                self.assertEqual(rc, 2, out)
                self.assertIn("refusing to run", out)
                self.assertFalse(self.out.exists())

    def test_03_a_wrong_expected_shift_fails(self):
        for shift in ("0", "-8"):
            shutil.rmtree(self.out, ignore_errors=True)
            self.assert_fails(f"moved by 8, expected {shift};", shift=shift)

    def test_04_one_cell_moved_by_another_amount_fails(self):
        self.canned("new", "mir-ctor-init-prop", mir=mir(1008, 1032))
        self.assert_fails("method.load cell 1016 -> 1032, moved by 16, expected 8")

    def test_05_a_different_number_of_method_load_lines_fails(self):
        self.canned("new", "mir-ctor-init-prop", mir="".join(mir(1008, 1024).splitlines(True)[:2]) + "}\n")
        self.assert_fails("method.load lines 2 -> 1")

    def test_06_a_method_load_line_that_differs_past_its_address_fails(self):
        self.canned("new", "mir-ctor-init-prop", mir=mir(1008, 1024).replace("ok b1, fail b2", "ok b1, fail b3"))
        out = self.assert_fails("MIR differs")
        self.assertNotIn("moved by", out.split("no-change gate")[0])

    def test_07_another_mir_line_that_differs_fails(self):
        self.canned("new", "mir-ctor-init-prop", mir=mir(1008, 1024).replace("formals=0", "formals=1"))
        self.assert_fails("MIR differs")

    def test_08_a_different_function_count_fails(self):
        self.canned("new", "mir-ctor-init-prop", mir=mir(1008, 1024) + "func @s44 (formals=0) {\n}\n")
        self.assert_fails("MIR function count 1 -> 2")

    def test_09_facts_that_differ_fail(self):
        self.canned("new", "mir-ctor-init-prop", facts=FACTS.replace("0x8000", "0x8001"), mir=mir(1008, 1024))
        self.assert_fails("facts differ (diff-facts status 1)")

    def test_10_program_output_that_differs_fails(self):
        self.canned("new", "mir-ctor-init-prop", mir=mir(1008, 1024), stdout="not ok\n")
        self.assert_fails("program output differs")

    def test_11_a_run_that_exits_nonzero_fails(self):
        self.canned("new", "mir-ctor-init-prop", mir=mir(1008, 1024), status="3")
        out = self.assert_fails("the new run exited 3")
        self.assertNotIn("the old run exited", out)

    def test_12_a_run_that_leaves_no_facts_dump_fails(self):
        self.canned("old", "mir-ctor-init-prop", facts=None, mir=mir())
        self.assert_fails("the old run left no facts dump")

    def test_13_a_program_with_no_mir_must_be_listed(self):
        for side in ("old", "new"):
            self.canned(side, "constant-strict-eq")
        self.assert_fails("no MIR function (0 old, 0 new) and not listed in NOMIR", progs=(EQ,))
        shutil.rmtree(self.out)
        rc, out = self.gate(progs=(EQ, PROP), nomir=("night/constant-strict-eq",))
        self.assertEqual(rc, 0, out)
        self.assertIn("2 of 2 manifest programs, 2 equal, 0 failed", out)

    def test_14_a_listed_program_that_compiles_fails(self):
        self.assert_fails("listed in NOMIR but compiles", nomir=("night/mir-ctor-init-prop",))

    def test_15_a_manifest_with_no_mir_function_at_all_fails(self):
        for side in ("old", "new"):
            self.canned(side, "constant-strict-eq")
        out = self.assert_fails("0 MIR functions compared", progs=(EQ,), nomir=("night/constant-strict-eq",))
        self.assertNotIn("FAIL", out)

    def test_16_a_required_table_with_no_row_fails(self):
        out = self.assert_fails("FAIL table local_restamp: no row in any old dump of the manifest",
                                tables=("ctor_layouts", "local_restamp"))
        self.assertIn("table ctor_layouts: night/mir-ctor-init-prop", out)

    def test_17_a_manifest_program_missing_from_the_tree_fails(self):
        self.assert_fails("FAIL night/no-such-test: not in the working tree",
                          progs=("tests/jit-test/night/no-such-test.js", PROP))

    def test_18_usage_errors_exit_2(self):
        # Each case in a fresh directory, with its own message; none may create OUT_DIR.
        old, new = str(self.tmp / "old"), str(self.tmp / "new")
        cases = {
            "4 arguments": (lambda d: [old, new, d / "out", "default"], "usage: EXPECT_SHIFT=N nochange-gate.sh"),
            "MODE on": (lambda d: [old, new, d / "out", "on", d / "manifest"], "nochange: MODE is off or default"),
            "OUT_DIR exists": (lambda d: [old, new, d / "exists", "default", d / "manifest"], "exists; give a fresh directory"),
            "MANIFEST missing": (lambda d: [old, new, d / "out", "default", d / "no-manifest"], "nochange: MANIFEST missing"),
            "TABLES unreadable": (lambda d: [old, new, d / "out", "default", d / "manifest", "/dev/null",
                                             d / "no-tables"], "nochange: cannot read"),
        }
        for name, (args, message) in cases.items():
            with self.subTest(name):
                d = self.tmp / name.replace(" ", "-")
                d.mkdir()
                (d / "manifest").write_text(PROP + "\n")
                (d / "exists").mkdir()
                (d / "exists" / "sentinel").write_text("kept\n")
                rc, out = self.gate(args=[str(a) for a in args(d)])
                self.assertEqual(rc, 2, out)
                self.assertIn(message, out)
                self.assertFalse((d / "out").exists())
                self.assertEqual([p.name for p in (d / "exists").iterdir()], ["sentinel"])

    def test_19_mode_off_forces_the_pref_only_where_the_test_sets_none(self):
        for side in ("old", "new"):
            self.canned(side, "constant-strict-eq", mir=mir(1000, 1000))
        self.canned("new", "constant-strict-eq", mir=mir(1008, 1008))
        log = self.tmp / "new/args.log"
        for mode, forced in (("off", True), ("default", False)):
            with self.subTest(mode):
                log.unlink(missing_ok=True)
                shutil.rmtree(self.out, ignore_errors=True)
                rc, out = self.gate(progs=(EQ, PROP), mode=mode)
                self.assertEqual(rc, 0, out)
                runs = dict(line.split(" ", 1) for line in log.read_text().splitlines())
                self.assertEqual(PREF_OFF in runs["constant-strict-eq"], forced, runs)
                self.assertNotIn(PREF_OFF, runs["mir-ctor-init-prop"])
                self.assertIn("--setpref=experimental.inline_simple_field_initializers=true",
                              runs["mir-ctor-init-prop"])

    def test_20_the_doctor_turns_a_green_run_red(self):
        out = self.assert_fails("DOCTORED", doctor="night/mir-ctor-init-prop|facts|s/0x8000/0x8001/")
        self.assertIn("facts differ", out)
        shutil.rmtree(self.out)
        rc, out = self.gate(doctor="night/mir-ctor-init-prop|facts|s/0x9999/0x8001/")
        self.assertEqual(rc, 2, out)
        self.assertIn("changed nothing", out)

    def test_22_a_shell_or_runner_from_the_environment_does_not_replace_a_build(self):
        # scripts/inproc-shell.sh.in runs NIGHT_WASM_SHELL and NIGHT_RUNNER over its own
        # build's binaries: exported to the old build's, both sides would run the old build.
        for var, binary in (("NIGHT_WASM_SHELL", "js-inproc"), ("NIGHT_RUNNER", "wasm-jit-runner")):
            with self.subTest(var):
                shutil.rmtree(self.out, ignore_errors=True)
                rc, out = self.gate(extra_env={var: str(self.tmp / "old/bin" / binary)})
                self.assertEqual(rc, 0, out)
                self.assertIn("2 method.load cell pairs checked, each moved by 8", out)

    def test_23_an_unterminated_last_record_is_a_usage_error(self):
        # `read` and `wc -l` both drop a last line with no newline: refused, not ignored.
        # A NUL after the last newline is such a line too (command substitution drops NUL).
        # An empty optional input is no record at all and is accepted.
        old, new = str(self.tmp / "old"), str(self.tmp / "new")
        row = PROP + "\n"
        cases = {
            "MANIFEST": ((PROP, "/dev/null", "/dev/null"), 0),
            "NOMIR": ((row, "night/constant-strict-eq", "/dev/null"), 1),
            "TABLES": ((row, "/dev/null", "ctor_layouts"), 2),
            "MANIFEST ends in NUL": ((row + "\0", "/dev/null", "/dev/null"), 0),
            "NOMIR ends in NUL": ((row, "night/constant-strict-eq\n\0", "/dev/null"), 1),
            "TABLES ends in NUL": ((row, "/dev/null", "ctor_layouts\n\0"), 2),
            "empty NOMIR and TABLES": ((row, "", ""), None),
        }
        for kind, (texts, bad) in cases.items():
            with self.subTest(kind):
                d = self.tmp / kind.replace(" ", "-")
                d.mkdir()
                paths = [t if t == "/dev/null" else str(d / n) for n, t in zip(("manifest", "nomir", "tables"), texts)]
                for path, text in zip(paths, texts):
                    if path != text:
                        Path(path).write_text(text)
                rc, out = self.gate(args=[old, new, str(d / "out"), "default", *paths])
                if bad is None:
                    self.assertEqual(rc, 0, out)
                    continue
                self.assertEqual(rc, 2, out)
                self.assertIn(f"nochange: {paths[bad]} does not end in a newline", out)
                self.assertFalse((d / "out").exists())

    def test_24_a_path_put_into_night_options_must_be_printable_ascii_without_space(self):
        # The compiler splits NIGHT_OPTIONS on whitespace, Unicode whitespace included:
        # --dump-facts OUT_DIR/PROGRAM.facts. A no-break space (U+00A0) is not [[:space:]].
        old, new = str(self.tmp / "old"), str(self.tmp / "new")
        out_msg, line_msg = (f"nochange: {w} has a space or a byte outside printable ASCII (it goes into NIGHT_OPTIONS)"
                             for w in ("OUT_DIR", "a MANIFEST line"))
        cases = {
            "OUT_DIR space": ("out dir", PROP + "\n", out_msg),
            "OUT_DIR NBSP": ("out\u00a0dir", PROP + "\n", out_msg),
            "MANIFEST line space": ("out", "tests/jit-test/night/a b.js\n", line_msg),
            "MANIFEST line NBSP": ("out", "tests/jit-test/night/a\u00a0b.js\n", line_msg),
            # `read` drops the NUL and would run mir-ctor-init-prop; grep without -a ends the line there.
            "MANIFEST line NUL": ("out", "tests/jit-test/night/mir-ctor\0-init-prop.js\n", line_msg),
        }
        for kind, (out_name, manifest, message) in cases.items():
            with self.subTest(kind):
                d = self.tmp / kind.replace(" ", "-")
                d.mkdir()
                (d / "manifest").write_text(manifest, encoding="utf-8")
                rc, out = self.gate(args=[old, new, str(d / out_name), "default", str(d / "manifest")])
                self.assertEqual(rc, 2, out)
                self.assertIn(message, out)
                self.assertFalse((d / out_name).exists())

    def test_25_the_doctor_changes_the_new_mir_text_in_out_mode(self):
        out = self.assert_fails("FAIL night/mir-ctor-init-prop: MIR differs",
                                doctor="night/mir-ctor-init-prop|out|s/formals=0/formals=1/")
        self.assertIn("DOCTORED night/mir-ctor-init-prop (out): s/formals=0/formals=1/", out)
        self.assertNotIn("program output differs", out)
        self.assertNotIn("facts differ", out)

    def test_26_an_input_that_is_not_a_regular_file_is_a_usage_error(self):
        # A pipe is read once: a check that reads it first leaves the TABLES loop nothing,
        # and the gate would pass with no table required.
        d = self.tmp / "stdin"
        d.mkdir()
        (d / "manifest").write_text(PROP + "\n")
        rc, out = self.gate(args=[str(self.tmp / "old"), str(self.tmp / "new"), str(d / "out"), "default",
                                  str(d / "manifest"), "/dev/null", "/dev/stdin"], stdin="local_restamp\n")
        self.assertEqual(rc, 2, out)
        self.assertIn("nochange: cannot read /dev/stdin (a regular file, or /dev/null)", out)
        self.assertFalse((d / "out").exists())

    def test_27_facts_meta_rows_that_differ_fail(self):
        # tools/diff-facts.py shows meta rows but does not compare them: the gate does.
        self.canned("new", "mir-ctor-init-prop", facts=FACTS.replace("n_classes = 1", "n_classes = 2"),
                    mir=mir(1008, 1024))
        self.assert_fails("FAIL night/mir-ctor-init-prop: facts meta differs;")

    def test_28_a_required_table_name_is_matched_literally(self):
        # As a regex, ctor.layouts would be covered by the dump's ctor_layouts row.
        out = self.assert_fails("FAIL table ctor.layouts: no row in any old dump of the manifest",
                                tables=("ctor_layouts", "ctor.layouts"))
        self.assertIn("table ctor_layouts: night/mir-ctor-init-prop", out)
        self.assertIn("1 required tables uncovered", out)

    def test_29_a_failed_pairing_fails_and_counts_only_the_pairs_checked(self):
        # A paste that writes the first pair and fails: the second pair is never checked.
        fake = self.tmp / "fakebin"
        fake.mkdir()
        (fake / "paste").write_text(f'#!/usr/bin/env bash\n{shutil.which("paste")} "$@" | head -1\nexit 1\n')
        (fake / "paste").chmod(0o755)
        out = self.assert_fails("FAIL night/mir-ctor-init-prop: pairing the method.load cells failed (paste status 1);",
                                extra_env={"PATH": f"{fake}:{os.environ['PATH']}"})
        self.assertIn("1 method.load cell pairs checked", out)

    def test_30_a_relative_out_dir_that_looks_like_an_assignment_still_finds_the_tables(self):
        # awk takes an operand `o=1/night/x.old.facts` for an assignment, not a file.
        _, rc, out = self.run_in_root("o=1", ("ctor_layouts",))
        self.assertEqual(rc, 0, out)
        self.assertIn("table ctor_layouts: night/mir-ctor-init-prop\n", out)

    def test_31_only_fact_rows_cover_a_required_table(self):
        # The dump's `# night-facts-dump v1` header and its meta rows are not tables.
        for name in ("#", "meta"):
            with self.subTest(name):
                shutil.rmtree(self.out, ignore_errors=True)
                out = self.assert_fails(f"FAIL table {name}: no row in any old dump of the manifest",
                                        tables=("ctor_layouts", name))
                self.assertIn("1 required tables uncovered", out)

    def run_in_root(self, out_dir, tables, extra_env=None, rel=False, builds=None):
        # The gate in a directory that links the repository's scripts, tools and tests.
        root = self.tmp / "root"
        root.mkdir(exist_ok=True)
        for name, target in [(n, REPO / n) for n in ("scripts", "tools", "tests")] + rel * [("old", self.tmp / "old"),
                                                                                              ("new", self.tmp / "new")]:
            if not (root / name).exists():
                (root / name).symlink_to(target)
        (root / "manifest").write_text(PROP + "\n")
        (root / "tables").write_text("".join(t + "\n" for t in tables))
        env = {k: v for k, v in os.environ.items() if k not in CLEARED + ("CDPATH",)}
        env.update(EXPECT_SHIFT="8", **(extra_env or {}))
        builds = builds or (["old", "new"] if rel else [str(self.tmp / "old"), str(self.tmp / "new")])
        r = subprocess.run(["bash", str(GATE), *builds, out_dir, "default",
                            "manifest", "/dev/null", "tables"], cwd=root, env=env, capture_output=True, text=True)
        return root, r.returncode, r.stdout + r.stderr

    def test_32_an_exported_cdpath_does_not_move_the_table_lookup(self):
        # With CDPATH set, `cd o` goes to CDPATH's o (an empty directory here) and prints its
        # path, which the lookup would take for a contributor of every table.
        elsewhere = self.tmp / "elsewhere"
        (elsewhere / "o").mkdir(parents=True)
        for tables, rc_want in ((("ctor_layouts", "local_restamp"), 1), (("ctor_layouts",), 0)):
            with self.subTest(tables=tables):
                shutil.rmtree(self.tmp / "root", ignore_errors=True)
                _, rc, out = self.run_in_root("o", tables, {"CDPATH": str(elsewhere)})
                self.assertEqual(rc, rc_want, out)
                self.assertIn("table ctor_layouts: night/mir-ctor-init-prop\n", out)
                self.assertIn(f"{rc_want} required tables uncovered", out)
                if rc_want:
                    self.assertIn("FAIL table local_restamp: no row in any old dump of the manifest", out)

    def test_33_an_unsafe_out_dir_or_build_path_is_a_usage_error(self):
        # `cd -` is the previous directory, `mkdir -x` an option; "" and missing/../existing hold stale dumps;
        # with link -> a/b, link/../new is a/new (the old build) to exec but new to the build's own cd.
        dd = "contains a .. component"
        for i, path, why in ((2, "-", "starts with -"), (2, "-x", "starts with -"), (2, "", "is empty"),
                             (2, "missing/../existing", f"missing/../existing {dd}"),
                             (0, "link/../new", f"link/../new {dd}"), (1, "link/../old", f"link/../old {dd}")):
            with self.subTest(path):
                shutil.rmtree(self.tmp / "root", ignore_errors=True)
                (self.tmp / "root/existing/stale").mkdir(parents=True)
                (self.tmp / "root/existing/stale/x.old.facts").write_text("local_restamp 1 = 0x1\n")
                (self.tmp / "root/a/b").mkdir(parents=True)
                for link, target in (("link", "a/b"), ("a/new", self.tmp / "old"), ("a/old", self.tmp / "new")):
                    (self.tmp / "root" / link).symlink_to(target)
                args = [path if j == i else x for j, x in enumerate(("old", "new", "out"))]
                root, rc, out = self.run_in_root(args[2], ("ctor_layouts", "local_restamp"), rel=True, builds=args[:2])
                self.assertEqual(rc, 2, out)
                self.assertIn(f"nochange: {('OLD_BUILD', 'NEW_BUILD', 'OUT_DIR')[i]} {why}", out)
                self.assertEqual(sorted(p.name for p in root.iterdir()), ["a", "existing", "link", "manifest", "new",
                                                                         "old", "scripts", "tables", "tests", "tools"])
                self.assertEqual([p.name for p in (root / "existing").iterdir()], ["stale"])

    def test_34_relative_builds_with_an_exported_cdpath(self):
        # inproc-shell.sh finds its build with cd, which prints the directory when CDPATH=. finds it.
        for cdpath in ("", "."):
            with self.subTest(cdpath=cdpath):
                shutil.rmtree(self.tmp / "root", ignore_errors=True)
                _, rc, out = self.run_in_root("out", ("ctor_layouts",), {"CDPATH": cdpath}, rel=True)
                self.assertEqual(rc, 0, out)
                self.assertIn("1 of 1 manifest programs, 1 equal, 0 failed", out)


@unittest.skipUnless(BUILD, "NIGHT_TEST_BUILD is not set")
class LiveGateTests(unittest.TestCase):
    def test_21_a_build_against_itself_moves_no_cell(self):
        with tempfile.TemporaryDirectory() as t:
            tmp = Path(t)
            manifest = tmp / "manifest"
            manifest.write_text(PROP + "\n")
            for shift, rc_want in (("0", 0), ("8", 1)):
                env = dict(os.environ, EXPECT_SHIFT=shift)
                env.pop("NOCHANGE_DOCTOR", None)
                r = subprocess.run(["bash", str(GATE), BUILD, BUILD, str(tmp / f"out{shift}"), "default",
                                    str(manifest)], cwd=REPO, env=env, capture_output=True, text=True)
                out = r.stdout + r.stderr
                self.assertEqual(r.returncode, rc_want, out)
                if shift == "0":
                    pairs = int(out.split(" method.load cell pairs checked")[0].rsplit(" ", 1)[1])
                    self.assertGreaterEqual(pairs, 1, out)
                else:
                    self.assertIn("moved by 0, expected 8", out)


if __name__ == "__main__":
    unittest.main()
