"""The AOT differential runner (scripts/aot-differential.py) against a fake
shell: what it compares, what it reports, and what it passes on to jstests.py.
The end-to-end proof with a real build and an injected AOT divergence is
`aot-differential.py selftest` (engine-release.yml)."""

import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SCRIPT = REPO / "scripts/aot-differential.py"
spec = importlib.util.spec_from_file_location("aot_differential", SCRIPT)
diff = importlib.util.module_from_spec(spec)
spec.loader.exec_module(diff)

# The fake shell: the test file is JSON naming each lane's stdout, stderr and
# status ("interp"/"aot"); "sleep" delays the AOT lane; "counter" makes the
# interpreter print a fresh number each run. It reports whether the
# observation hook came before the test.
FAKE_SHELL = r'''#!/usr/bin/env python3
import json, os, sys, time
args = sys.argv[1:]
test = json.load(open(args[-1]))
lane = "interp" if os.environ.get("NIGHT_INPROCESS_OFF") == "1" else "aot"
spec = test.get(lane, test.get("both", {}))
if lane == "aot" and test.get("sleep"):
    time.sleep(test["sleep"])
hooked = any(a.endswith("observe.js") for a in args[:-1])
out = spec.get("out", "")
if test.get("show_hook"):
    out += "hook=%s\n" % hooked
if lane == "interp" and test.get("counter"):
    c = os.path.join(os.path.dirname(args[-1]), "counter")
    n = int(open(c).read()) + 1 if os.path.exists(c) else 0
    open(c, "w").write(str(n))
    out += "run %d\n" % n
sys.stdout.write(out)
sys.stderr.write(spec.get("err", ""))
sys.exit(spec.get("rc", 0))
'''


class Base(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.dir = Path(t.name)
        shell = self.dir / "shell"
        shell.write_text(FAKE_SHELL)
        shell.chmod(0o755)
        self.env = dict(os.environ, NIGHT_DIFF_SHELL=str(shell), NIGHT_DIFF_OUT=str(self.dir / "out"),
                        NIGHT_DIFF_TIMEOUT="5")

    def make_test(self, name, spec):
        p = self.dir / name
        p.write_text(json.dumps(spec))
        return p

    def shell(self, *args, **env):
        return subprocess.run([sys.executable, str(SCRIPT), "shell", *map(str, args)],
                              env={**self.env, **env}, capture_output=True)

    def report(self, *args):
        return subprocess.run([sys.executable, str(SCRIPT), "report", str(self.dir / "out"), *args],
                              env=self.env, capture_output=True, text=True)

    def results(self):
        return [l.split("\t") for l in (self.dir / "out/results.tsv").read_text().splitlines()]

    def record(self, name):
        return json.loads((self.dir / "out" / f"{name}.json").read_text())


class ShellModeTests(Base):
    def test_equal_lanes_pass_the_aot_lane_on(self):
        t = self.make_test("same.js", {"both": {"out": "a\nNIGHT-DIFF print[0] 8000000000000000\nb\n",
                                                "err": "e\n", "rc": 3}})
        r = self.shell("-f", "harness.js", "-f", t)
        self.assertEqual(r.returncode, 3)
        self.assertEqual(r.stdout, b"a\nb\n")  # the records are stripped
        self.assertEqual(r.stderr, b"e\n")
        self.assertEqual(self.results(), [[str(t), "same"]])

    def test_a_hidden_negative_zero_is_a_mismatch(self):
        # Same text, different bits: only the observation records differ.
        t = self.make_test("negzero.js", {
            "interp": {"out": "NIGHT-DIFF print[0] 0000000000000000\n0\n"},
            "aot": {"out": "NIGHT-DIFF print[0] 8000000000000000\n0\n"}})
        r = self.shell("-f", t)
        self.assertEqual(r.returncode, 0)
        self.assertEqual(r.stdout, b"0\n")
        rec = json.loads(diff.record_path(self.dir / "out", str(t)).read_text())
        self.assertEqual(rec["kind"], "mismatch")
        self.assertIn("-NIGHT-DIFF print[0] 0000000000000000", rec["stdout"])
        self.assertIn("+NIGHT-DIFF print[0] 8000000000000000", rec["stdout"])

    def test_status_and_exception_differences_are_reported(self):
        t = self.make_test("exc.js", {
            "interp": {"err": "t.js:1:1 TypeError: o is null\n", "rc": 3},
            "aot": {"err": "t.js:1:1 RangeError: too big\n", "rc": 3}})
        self.shell("-f", t)
        out = self.report()
        self.assertEqual(out.returncode, 1)
        self.assertIn("NIGHT-DIFF-MISMATCH", out.stdout)
        self.assertIn("'TypeError: o is null'", out.stdout)
        self.assertIn("'RangeError: too big'", out.stdout)

        t2 = self.make_test("rc.js", {"interp": {"rc": 0}, "aot": {"rc": 3}})
        self.shell("-f", t2)
        self.assertIn("status: interpreter 0, aot 3", self.report().stdout)

    def test_an_interpreter_that_disagrees_with_itself_is_nondeterministic(self):
        t = self.make_test("clock.js", {"counter": True})
        self.shell("-f", t)
        self.assertEqual(self.results()[0][1], "nondeterministic")
        out = self.report()
        self.assertEqual(out.returncode, 1)  # nothing was compared
        self.assertIn("NIGHT-DIFF-NONDETERMINISTIC", out.stdout)

    def test_a_lane_timeout_is_incomparable_and_fails_the_harness_verdict(self):
        t = self.make_test("slow.js", {"sleep": 30})
        r = self.shell("-f", t, NIGHT_DIFF_TIMEOUT="1")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn(b"AOT lane timed out", r.stderr)
        self.assertEqual(self.results()[0][1], "timeout")

    def test_records_are_stripped_after_unterminated_output(self):
        t = self.make_test("putstr.js", {"both": {"out": "xNIGHT-DIFF putstr[0] 0000000000000000\n0\n"}})
        self.assertEqual(self.shell("-f", t).stdout, b"x0\n")

    def test_a_reflect_stringify_check_is_not_instrumented(self):
        self.assertIsNone(diff.instrument(["script.js", "--check", "t.js"]))

    def test_the_hook_comes_right_before_the_test(self):
        t = self.make_test("hook.js", {"show_hook": True})
        r = self.shell("-f", "h.js", "--selfhosted-xdr-mode", "encode", "-f", t)
        self.assertEqual(r.stdout, b"hook=True\n")
        self.assertEqual(self.results()[0][1], "same")


class InstrumentTests(unittest.TestCase):
    def test_placement(self):
        hook = ["-f", str(diff.OBSERVE)]
        self.assertEqual(diff.instrument(["-f", "a", "-f", "t.js"]), ["-f", "a", *hook, "-f", "t.js"])
        self.assertEqual(diff.instrument(["-f", "a", "--module", "m.js"]), ["-f", "a", *hook, "--module", "m.js"])
        # A positional script becomes -f: the wrapper compiles the last -f.
        self.assertEqual(diff.instrument(["t.js"]), [*hook, "-f", "t.js"])
        self.assertIsNone(diff.instrument(["-e", "print(1)"]))
        self.assertIsNone(diff.instrument(["--selfhosted-xdr-mode", "encode"]))
        self.assertIsNone(diff.instrument([]))


class ReportTests(Base):
    def setUp(self):
        super().setUp()
        t = self.make_test("bad.js", {"interp": {"out": "1\n"}, "aot": {"out": "2\n"}})
        self.shell("-f", t)
        self.name = str(t)

    def test_a_mismatch_fails(self):
        out = self.report()
        self.assertEqual(out.returncode, 1)
        self.assertIn("failing=1", out.stdout)
        self.assertIn("-1", out.stdout)
        self.assertIn("+2", out.stdout)

    def test_the_allow_list_allows_it_with_a_reason(self):
        allow = self.dir / "allow.txt"
        allow.write_text(f"# comment\n\n{self.name}  # issue 1: known\n")
        out = self.report("--allow", str(allow))
        self.assertEqual(out.returncode, 0, out.stdout + out.stderr)
        self.assertIn("NIGHT-DIFF-ALLOWED", out.stdout)

    def test_an_entry_without_a_reason_is_refused(self):
        allow = self.dir / "allow.txt"
        allow.write_text(f"{self.name}\n")
        out = self.report("--allow", str(allow))
        self.assertNotEqual(out.returncode, 0)
        self.assertIn("want `<test path>  # <reason>`", out.stderr)

    def test_a_stale_entry_is_noted(self):
        t = self.make_test("fine.js", {"both": {"out": "x\n"}})
        self.shell("-f", t)
        allow = self.dir / "allow.txt"
        allow.write_text(f"{self.name}  # known\n{t}  # was broken\n")
        out = self.report("--allow", str(allow))
        self.assertEqual(out.returncode, 0)
        self.assertIn(f"no longer differs: {t}", out.stdout)

    def test_a_jstests_run_needs_a_compared_jstest(self):
        # Only the seed corpus (named under tests/) was compared.
        out = self.dir / "only-corpus"
        diff.save(out, {"test": "tests/differential/corpus/a.js", "kind": "same"})
        r = subprocess.run([sys.executable, str(SCRIPT), "report", str(out), "--require-jstests"],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 1)
        self.assertIn("no jstest was compared", r.stderr)
        diff.save(out, {"test": "non262/x.js", "kind": "same"})
        r = subprocess.run([sys.executable, str(SCRIPT), "report", str(out), "--require-jstests"],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_allow_without_a_file_is_a_usage_error(self):
        self.assertEqual(self.report("--allow").returncode, 2)

    def test_nothing_compared_fails(self):
        out = subprocess.run([sys.executable, str(SCRIPT), "report", str(self.dir / "empty")],
                             capture_output=True, text=True)
        self.assertEqual(out.returncode, 1)


class AllowListTests(unittest.TestCase):
    def test_the_checked_in_list_parses_and_every_entry_cites_its_evidence(self):
        # An issue, or the comment line of an exclude list that documents
        # the designed-out class; and the difference itself (-... +...).
        allow = diff.read_allow(REPO / "tests/aot-differential-allow.txt")
        self.assertTrue(allow)
        for test, reason in allow.items():
            with self.subTest(test=test):
                m = re.match(r"(#\d+|(tests/[\w.-]+-excludes[\w.-]*\.txt):(\d+)): ", reason)
                self.assertIsNotNone(m, reason)
                self.assertRegex(reason, r' -".*".* \+')
                if m.group(2):
                    lines = (REPO / m.group(2)).read_text().splitlines()
                    line = int(m.group(3))
                    self.assertTrue(0 < line <= len(lines) and lines[line - 1].startswith("#"),
                                    f"{m.group(1)} is not a comment line")


class ManifestRandomTests(Base):
    """A mismatch in a test its upstream manifest line marks `random` is not
    a failure, as jstests.py does not fail it either."""

    def test_reftest_random_mismatch_is_nondeterministic(self):
        t = self.dir / "random.js"
        t.write_text('// |reftest| random -- based on GC timing\n')
        # A shell whose lanes always differ (the test file is not JSON).
        shell = self.dir / "shell"
        shell.write_text("#!/usr/bin/env python3\nimport os,sys\n"
                         "print('interp' if os.environ.get('NIGHT_INPROCESS_OFF') == '1' else 'aot')\n")
        shell.chmod(0o755)
        self.shell("-f", t)
        self.assertEqual(self.results(), [[str(t), "nondeterministic"]])
        self.assertEqual(self.report().returncode, 1)  # nothing compared, nothing failing
        self.assertNotIn("NIGHT-DIFF-MISMATCH", self.report().stdout)

    def test_only_plain_random_counts(self):
        for first, want in (("// |reftest| random\n", True),
                            ("// |reftest| skip-if(!xulRuntime.shell) random -- x\n", True),
                            ("// |reftest| random-if(winWidget)\n", False),
                            ("// |reftest| skip -- mentions random later\n", False),
                            ("// not a manifest line random\n", False)):
            with self.subTest(first=first):
                p = self.dir / "t.js"
                p.write_text(first + "print(1);\n")
                self.assertEqual(diff.manifest_random(str(p)), want)


if __name__ == "__main__":
    unittest.main()
