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
"""


def run(*args):
    r = subprocess.run([str(a) for a in args], capture_output=True, text=True)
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
        d.mkdir()
        (d / "inproc-shell.sh").write_text(STUB)
        (d / "ns").write_text("".join(f"{p} {x}\n" for p, x in ns.items()))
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
            "a cell line removed": text.replace(cell, ""),
            "a cell line duplicated": text.replace(cell, cell + cell),
            "rc 1": text.replace(cell, cell.replace(" rc 0 ", " rc 1 ")),
            "no DONE line": re.sub(r"^DONE .*\n", "", text, flags=re.M),
            "an end identity changed": text.replace(end_a, end_a.replace(shell["a"], "0" * 16)),
            "two variants with one shell": text.replace(shell["b"], shell["a"]),
        }
        for name, damaged in cases.items():
            with self.subTest(name):
                self.assertNotEqual(damaged, text)
                log = self.tmp / "damaged.log"
                log.write_text(damaged)
                rc, out = run("python3", ANALYZE, log)
                self.assertEqual(rc, 1, out)
                self.assertIn("REJECT", out)

    def test_5_times_usage_errors_exit_2(self):
        exists = self.tmp / "exists.log"
        exists.write_text("")
        bare = self.tmp / "bare"
        bare.mkdir()
        for f in ("inproc-shell.sh", "wasm-jit-runner"):
            (bare / f).write_text("")
            (bare / f).chmod(0o755)
        log = self.tmp / "new.log"
        cases = {
            "LOG exists": [exists, 1, f"a={self.a}", "Priv"],
            "unknown program": [log, 1, f"a={self.a}", "NoSuchProgram"],
            "variant not NAME=DIR": [log, 1, str(self.a), "Priv"],
            "DIR without js-inproc": [log, 1, f"bare={bare}", "Priv"],
            "3 arguments": [log, 1, f"a={self.a}"],
        }
        for name, args in cases.items():
            with self.subTest(name):
                rc, out = run("bash", TIMES, *args)
                self.assertEqual(rc, 2, out)
                self.assertFalse(log.exists())
                self.assertEqual(exists.read_text(), "")

    def test_6_program_and_variant_order_rotate_per_pass(self):
        text = self.matrix().read_text()
        order = re.findall(r"^pass (\d+) build (\S+) prog (\S+) rc", text, re.M)
        self.assertEqual(order, [
            ("1", "a", "Priv"), ("1", "b", "Priv"), ("1", "a", "Pub"), ("1", "b", "Pub"),
            ("2", "b", "Pub"), ("2", "a", "Pub"), ("2", "b", "Priv"), ("2", "a", "Priv"),
        ])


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
