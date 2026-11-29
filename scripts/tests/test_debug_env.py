"""The NIGHT_* debugging variables are read only with -DNIGHT_DEBUG_ENV=ON.

An embedder may stub the WASI environment (componentize-js does), so a
snapshot from a build without -DNIGHT_DEBUG_ENV=ON must not touch the WASI
environment imports unless the program itself reads the environment, and
must not act on NIGHT_CENSUS_TRACE (looked up lazily on a census-instrumented
module's first census event) or NIGHT_GC_STATS. A build with the option on is
the positive control: the same run traces and dumps GC stats.

Needs a real build: NIGHT_TEST_BUILD names a configured and built CMake build
directory (default build/), and node runs the module under its WASI. Skipped,
saying why, without them; the snapshot flow is not a hosted gate.
"""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BUILD = Path(os.environ.get("NIGHT_TEST_BUILD", REPO / "build"))
PROGRAM = REPO / "tests/fixtures/snapshot-roundtrip/main.js"

# Runs the module with both variables set, logging each environment import
# call to stderr. Every WASI import goes through a JS wrapper: node 22
# intermittently segfaults (about a third of runs here) running this module
# with its WASI functions imported directly, and not with them wrapped.
RUNNER = """\
const {WASI} = require("node:wasi");
const fs = require("node:fs");
const w = new WASI({version: "preview1", args: ["js"],
                    env: {NIGHT_CENSUS_TRACE: "4", NIGHT_GC_STATS: "1"},
                    returnOnExit: true});
const im = w.getImportObject();
const p1 = im.wasi_snapshot_preview1;
for (const name of Object.keys(p1)) {
  const f = p1[name];
  p1[name] = name.startsWith("environ_")
    ? (...args) => { process.stderr.write("import " + name + "\\n"); return f(...args); }
    : (...args) => f(...args);
}
const m = new WebAssembly.Module(fs.readFileSync(process.argv[2]));
process.exitCode = w.start(new WebAssembly.Instance(m, im));
"""


def cmake_true(value):
    """CMake's if(<constant>) truth for a cache value."""
    v = (value or "").upper()
    if v in ("ON", "YES", "TRUE", "Y"):
        return True
    try:
        return float(v) != 0
    except ValueError:
        return False


def cache_value(key):
    cache = BUILD / "CMakeCache.txt"
    for line in cache.read_text().splitlines():
        if line.startswith(key + ":"):
            return line.split("=", 1)[1]
    return None


@unittest.skipUnless((BUILD / "bin/nightmonkey").exists() and (BUILD / "bin/js").exists(),
                     f"no NightMonkey build at {BUILD} (set NIGHT_TEST_BUILD)")
@unittest.skipUnless(shutil.which("node"), "node is not installed")
class DebugEnvTests(unittest.TestCase):
    def run_census_snapshot(self):
        with tempfile.TemporaryDirectory() as tmp:
            module = Path(tmp) / "census.wasm"
            runner = Path(tmp) / "run.js"
            runner.write_text(RUNNER)
            aot = subprocess.run(
                [BUILD / "bin/nightmonkey", "--shell", BUILD / "bin/js", "--mir-exit-census",
                 "--mir-stress", "1", PROGRAM, "-o", module],
                capture_output=True, text=True, check=False)
            self.assertEqual(aot.returncode, 0, aot.stderr)
            run = subprocess.run(["node", "--no-warnings", runner, module],
                                 capture_output=True, text=True, check=False)
        self.assertEqual(run.returncode, 0, run.stderr)
        # The program ran (the fixture prints its primes).
        self.assertIn("primes", run.stdout)
        return run.stderr

    def test_debugging_variables_follow_the_option(self):
        stderr = self.run_census_snapshot()
        if cmake_true(cache_value("NIGHT_DEBUG_ENV")):
            self.assertIn("import environ_get", stderr)
            self.assertIn("night: trace", stderr)
            self.assertIn("night: gcstats", stderr)
        else:
            # The fixture never reads the environment, so nothing does.
            self.assertNotIn("import environ_", stderr)
            self.assertNotIn("night: trace", stderr)
            self.assertNotIn("night: gcstats", stderr)


if __name__ == "__main__":
    unittest.main()
