"""tools/timing: timeS.sh writes the log analyzeS.py reads, and each check fails alone.

The hermetic class times stub variants: a directory whose inproc-shell.sh
prints the recorded result line (`NAME ms ... best_ns X median_ns X`) with X
from a table, a js-inproc whose bytes differ per variant and a
wasm-jit-runner. With NIGHT_TEST_BUILD (a built CMake build directory) the
live class times one pass of two programs on that build, a format check and
not a measurement.
"""

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
TIMES = REPO / "tools/timing/timeS.sh"
ANALYZE = REPO / "tools/timing/analyzeS.py"
BUILD = os.environ.get("NIGHT_TEST_BUILD")

STUB = """\
#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd); name=$(basename "$1" .js)
ns=$(grep "^$name " "$here/ns" | cut -d' ' -f2); [ -n "$ns" ] || exit 4
echo "$name ms 1.00 best_ns $ns median_ns $ns"
exit "$(grep "^$name " "$here/ns" | cut -d' ' -f3 | grep . || echo 0)"
"""


# The harness's inputs from the environment, cleared so a caller's do not leak into a case.
CLEARED = ("S2_CPU", "NIGHT_WASM_SHELL", "NIGHT_RUNNER", "NIGHT_CACHE_DIR", "NIGHT_OPTIONS")


def run(*args, env=None, cwd=None):
    e = {k: v for k, v in os.environ.items() if k not in CLEARED}
    e.update(env or {})
    r = subprocess.run([str(a) for a in args], capture_output=True, text=True, env=e, cwd=cwd)
    return r.returncode, r.stdout + r.stderr


class TimingTests(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.tmp = Path(d.name)
        # a: Priv/Pub 1.000; b: Priv/Pub 1.300.
        self.a = self.variant("a", {"Priv": 100.0, "Pub": 100.0, "E": 50.0})
        self.b = self.variant("b", {"Priv": 130.0, "Pub": 100.0, "E": 50.0})

    def variant(self, name, ns):
        d = self.tmp / name
        d.mkdir(parents=True)
        (d / "inproc-shell.sh").write_text(STUB)
        (d / "ns").write_text("".join(f"{p} {x}\n" for p, x in ns.items()))  # x: "NS" or "NS STATUS"
        (d / "js-inproc").write_text(f"shell of {name}\n")
        (d / "wasm-jit-runner").write_text("runner\n")
        for f in ("inproc-shell.sh", "js-inproc", "wasm-jit-runner"):
            (d / f).chmod(0o755)
        return d

    def matrix(self, name="m.log", passes=2, variants=("a", "b"), progs=("Priv", "Pub")):
        log = self.tmp / name
        spec = ",".join(f"{v}={self.tmp / v}" for v in variants)
        rc, out = run("bash", TIMES, log, passes, spec, *progs)
        self.assertEqual(rc, 0, out)
        return log

    def test_1_a_matrix_round_trips(self):
        rc, out = run("python3", ANALYZE, self.matrix())
        self.assertEqual(rc, 0, out)
        self.assertIn("OK: 8 cells", out)
        self.assertIn("ratio Priv/Pub b: per pass 1.300 1.300 | median 1.300", out)

    def test_2_the_verdict_stops_above_the_threshold(self):
        log = self.matrix()
        rc, out = run("python3", ANALYZE, log, "b", "1.25")
        self.assertEqual(rc, 1, out)
        self.assertIn("median Priv/Pub 1.300 is ABOVE the threshold 1.25: STOP", out)
        rc, out = run("python3", ANALYZE, log, "a", "1.25")
        self.assertEqual(rc, 0, out)
        self.assertIn("median Priv/Pub 1.000 is not above the threshold 1.25: pass", out)

    def test_3_no_priv_pub_ratio_is_status_3(self):
        rc, out = run("python3", ANALYZE, self.matrix(progs=("E",)), "a", "1.25")
        self.assertEqual(rc, 3, out)
        self.assertIn("VERDICT: no Priv/Pub ratio for variant a", out)

    def test_4_the_analyzer_rejects_a_damaged_log(self):
        text = self.matrix().read_text()
        cell = re.search(r"^pass 1 build \S+ prog \S+ rc 0 .*\n", text, re.M).group(0)
        shell = dict(re.findall(r"^build (\S+) shell (\S+)", text, re.M))
        end_a = re.search(r"^end a shell .*\n", text, re.M).group(0)
        cases = {
            "a cell line removed": (text.replace(cell, ""), "REJECT cells differ: missing [("),
            "a cell line duplicated": (text.replace(cell, cell + cell), "REJECT duplicate cell ("),
            "rc 1": (text.replace(cell, cell.replace(" rc 0 ", " rc 1 ")), ": rc 1 line "),
            "no DONE line": (re.sub(r"^DONE .*\n", "", text, flags=re.M), "REJECT no MATRIX or DONE line"),
            "an end identity changed": (text.replace(end_a, end_a.replace(shell["a"], "0" * 16)), "REJECT identity of a"),
            "two variants with one shell": (text.replace(shell["b"], shell["a"]), "REJECT equal shells among variants"),
            # A one-pass MATRIX, its cells, and a DONE line that says two passes ran.
            "DONE says more passes than MATRIX": (
                re.sub(r"^pass 2 .*\n", "", text, flags=re.M).replace("MATRIX passes 2 ", "MATRIX passes 1 "),
                "REJECT DONE line does not repeat the MATRIX line"),
        }
        for name, (damaged, reason) in cases.items():
            with self.subTest(name):
                self.assertNotEqual(damaged, text)
                log = self.tmp / f"damaged-{name.replace(' ', '-')}.log"
                log.write_text(damaged)
                rc, out = run("python3", ANALYZE, log)
                self.assertEqual(rc, 1, out)
                self.assertIn(reason, out)
                self.assertTrue(out.startswith("REJECT "), out)

    def test_5_times_usage_errors_exit_2(self):
        # Each case in a fresh directory; none may create or touch a log.
        a = f"a={self.a}"
        cases = {
            "LOG exists": ([1, a, "Priv"], {}, "exists"),
            "unknown program": ([1, a, "NoSuchProgram"], {}, "no program NoSuchProgram in"),
            "variant not NAME=DIR": ([1, str(self.a), "Priv"], {}, "is not NAME=DIR"),
            "DIR without js-inproc": ([1, "bare=BARE", "Priv"], {}, "/js-inproc is missing"),
            "3 arguments": ([1, a], {}, "usage: timeS.sh LOG PASSES VARIANTS PROG..."),
            "PASSES not a positive integer": ([0, a, "Priv"], {}, "PASSES is a positive integer"),
            "no variants": ([1, "", "Priv"], {}, "VARIANTS is empty"),
            "an empty entry": ([1, a + ",", "Priv"], {}, "VARIANTS has an empty entry"),
            "a newline in VARIANTS": ([1, f"{a}\nb={self.b}", "Priv"], {}, "timeS: VARIANTS contains a newline"),
            "a name given twice": ([1, f"{a},a={self.b}", "Priv"], {}, "variant name 'a' given twice"),
            "a name with a space": ([1, f"a b={self.a}", "Priv"], {},
                                    "variant name 'a b' has a character outside [A-Za-z0-9._-]"),
            "a name with NBSP": ([1, f"a\u00a0b={self.a}", "Priv"], {},
                                 "variant name 'a\u00a0b' has a character outside [A-Za-z0-9._-]"),
            "S2_CPU not a CPU number": ([1, a, "Priv"], {"S2_CPU": "0,1"}, "S2_CPU is a CPU number"),
        }
        for name, (args, env, message) in cases.items():
            with self.subTest(name):
                d = self.tmp / f"usage-{len(list(self.tmp.glob('usage-*')))}"
                bare = self.variant(f"{d.name}/bare", {})
                (bare / "js-inproc").unlink()
                log = d / "new.log"
                if name == "LOG exists":
                    log.write_text("sentinel\n")
                args = [str(x).replace("BARE", str(bare)) for x in args]
                rc, out = run("bash", TIMES, log, *args, env=env)
                self.assertEqual(rc, 2, out)
                self.assertIn(message, out)
                if name == "LOG exists":
                    self.assertEqual(log.read_text(), "sentinel\n")
                self.assertEqual(sorted(d.iterdir()), sorted([bare] + [log] * (name == "LOG exists")))

    def test_6_program_and_variant_order_rotate_per_pass(self):
        text = self.matrix().read_text()
        order = re.findall(r"^pass (\d+) build (\S+) prog (\S+) rc", text, re.M)
        self.assertEqual(order, [
            ("1", "a", "Priv"), ("1", "b", "Priv"), ("1", "a", "Pub"), ("1", "b", "Pub"),
            ("2", "b", "Pub"), ("2", "a", "Pub"), ("2", "b", "Priv"), ("2", "a", "Priv"),
        ])

    def test_8_a_failing_run_is_a_cell_the_analyzer_rejects(self):
        # c prints a valid result line for Pub and exits 3: the matrix still runs to its end.
        self.variant("c", {"Priv": 100.0, "Pub": "100.0 3"})
        log = self.matrix(variants=("a", "c"))
        text = log.read_text()
        self.assertEqual(len(re.findall(r"^pass \d+ build c prog Pub rc 3 load \S+ :: Pub ms ", text, re.M)), 2, text)
        self.assertEqual(len(re.findall(r"^pass \d+ build \S+ prog \S+ rc 0 ", text, re.M)), 6, text)
        self.assertRegex(text, r"\nDONE passes 2 vars a c progs Priv Pub\n$")
        rc, out = run("python3", ANALYZE, log)
        self.assertEqual(rc, 1, out)
        self.assertRegex(out, r"^REJECT cell \('Pub', 'c', \d\): rc 3 line ")

    def test_9_a_threshold_that_is_not_a_finite_number_is_a_usage_error(self):
        log = self.matrix()
        for thr in ("nan", "inf", "-inf", "abc"):
            with self.subTest(thr):
                rc, out = run("python3", ANALYZE, log, "b", thr)
                self.assertEqual(rc, 2, out)
                self.assertIn(f"analyzeS: THRESHOLD {thr} is not a decimal number such as 1.25", out)
                self.assertNotIn("VERDICT", out)
                self.assertNotIn("OK:", out)

    def test_10_the_verdict_compares_the_recorded_decimals_exactly(self):
        # 150.9 / 100.6 is 1.5 exactly; in binary floating point it is 1.5000000000000002.
        self.variant("e", {"Priv": "150.9", "Pub": "100.6"})
        log = self.matrix(variants=("a", "e"))
        rc, out = run("python3", ANALYZE, log, "e", "1.50")
        self.assertEqual(rc, 0, out)
        self.assertIn("VERDICT: variant e median Priv/Pub 1.500 is not above the threshold 1.50: pass", out)
        rc, out = run("python3", ANALYZE, log, "e", "1.4999999")
        self.assertEqual(rc, 1, out)
        self.assertIn("VERDICT: variant e median Priv/Pub 1.500 is ABOVE the threshold 1.4999999: STOP", out)

    def test_11_a_variant_without_a_threshold_is_a_usage_error(self):
        rc, out = run("python3", ANALYZE, self.matrix(), "b")
        self.assertEqual(rc, 2, out)
        self.assertIn("usage: analyzeS.py LOG [VARIANT THRESHOLD]", out)
        self.assertNotIn("Traceback", out)
        self.assertNotIn("OK:", out)

    def test_12_relative_paths_with_an_exported_cdpath(self):
        # cd prints the directory when CDPATH=. finds it: the script's and a variant's.
        (self.tmp / "tools").symlink_to(REPO / "tools")
        rc, out = run("bash", "tools/timing/timeS.sh", "cd.log", 1, "a=a,b=b", "Priv", "Pub", env={"CDPATH": "."},
                      cwd=self.tmp)
        self.assertEqual(rc, 0, out)
        rc, out = run("python3", ANALYZE, self.tmp / "cd.log")
        self.assertEqual(rc, 0, out)
        self.assertIn("OK: 4 cells", out)

    def test_13_a_variant_dir_with_a_dotdot_component_is_a_usage_error(self):
        # With link -> x/a, link/../b is x/b to the checks but b to cd: b would run, labelled as checked.
        self.variant("x/b", {"Priv": 100.0, "Pub": 100.0})
        (self.tmp / "x/a").mkdir()
        (self.tmp / "link").symlink_to("x/a")
        rc, out = run("bash", TIMES, self.tmp / "dd.log", 1, f"a={self.a},b={self.tmp}/link/../b", "Priv", "Pub")
        self.assertEqual(rc, 2, out)
        self.assertIn(f"timeS: variant b DIR {self.tmp}/link/../b contains a .. component", out)
        self.assertEqual(sorted(p.name for p in self.tmp.iterdir()), ["a", "b", "link", "x"])


@unittest.skipUnless(BUILD, "NIGHT_TEST_BUILD is not set")
class LiveTimingTests(unittest.TestCase):
    def test_7_one_pass_on_the_build_is_accepted(self):
        with tempfile.TemporaryDirectory() as t:
            log = Path(t) / "live.log"
            rc, out = run("bash", TIMES, log, 1, f"head={BUILD}/bin", "Priv", "Pub")
            self.assertEqual(rc, 0, out)
            rc, out = run("python3", ANALYZE, log)
            self.assertEqual(rc, 0, out + log.read_text())
            self.assertIn("OK: 2 cells", out)


if __name__ == "__main__":
    unittest.main()
