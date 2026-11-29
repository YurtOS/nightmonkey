"""A default build reads no NIGHT_* debugging variable (-DNIGHT_DEBUG_ENV).

An embedder may stub the WASI environment (componentize-js does), so a
snapshot from a build without -DNIGHT_DEBUG_ENV=ON must not act on
NIGHT_CENSUS_TRACE, even in a census-instrumented module, which looks the
variable up lazily on its first census event.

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

# Runs the module with NIGHT_CENSUS_TRACE set and the census on. Every WASI
# import goes through a JS wrapper: node (22) segfaults running this module
# with its WASI functions imported directly, and runs it with them wrapped.
RUNNER = """\
const {WASI} = require("node:wasi");
const fs = require("node:fs");
const w = new WASI({version: "preview1", args: ["js"],
                    env: {NIGHT_CENSUS_TRACE: "4"}, returnOnExit: true});
const im = w.getImportObject();
const p1 = im.wasi_snapshot_preview1;
for (const name of Object.keys(p1)) {
  const f = p1[name];
  p1[name] = (...args) => f(...args);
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
    def test_census_trace_is_not_read_without_the_option(self):
        if cmake_true(cache_value("NIGHT_DEBUG_ENV")):
            self.skipTest(f"{BUILD} is configured with -DNIGHT_DEBUG_ENV=ON")
        with tempfile.TemporaryDirectory() as tmp:
            module = Path(tmp) / "census.wasm"
            runner = Path(tmp) / "run.js"
            runner.write_text(RUNNER)
            subprocess.run(
                [BUILD / "bin/nightmonkey", "--shell", BUILD / "bin/js", "--mir-exit-census",
                 "--mir-stress", "1", PROGRAM, "-o", module],
                check=True, capture_output=True)
            run = subprocess.run(["node", "--no-warnings", runner, module],
                                 capture_output=True, text=True, check=False)
        self.assertEqual(run.returncode, 0, run.stderr)
        # The program ran (the fixture prints its primes), and traced nothing.
        self.assertIn("primes", run.stdout)
        self.assertNotIn("night: trace", run.stderr)


if __name__ == "__main__":
    unittest.main()
