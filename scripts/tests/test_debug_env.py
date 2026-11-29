"""The NIGHT_* debugging variables are read only with -DNIGHT_DEBUG_ENV=ON.

An embedder may stub the WASI environment (componentize-js does), so in a
build without -DNIGHT_DEBUG_ENV=ON NightMonkey does not load the environment
at snapshot resume, and does not act on NIGHT_CENSUS_TRACE (looked up lazily
on a census-instrumented module's first census event) or NIGHT_GC_STATS. The
fixture reads no variable, so its run touches no environment import at all. A build with the option on is
the positive control: the same run traces and dumps GC stats. In either build
a resumed program's own getenv sees the run's environment.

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


def debug_env_build():
    """Whether the build has NIGHT_DEBUG_ENV on, as CMake's own if() reads the
    cached option (CMakeLists.txt tests it the same way). Independent of the
    compile define: an ON build whose runtime lost the define then fails the
    positive control instead of passing as an OFF build."""
    value = None
    for line in (BUILD / "CMakeCache.txt").read_text().splitlines():
        if line.startswith("NIGHT_DEBUG_ENV:"):
            value = line.split("=", 1)[1]
    if value is None:
        raise AssertionError(f"{BUILD}: NIGHT_DEBUG_ENV is not in CMakeCache.txt")
    with tempfile.TemporaryDirectory() as tmp:
        script, result = Path(tmp) / "truth.cmake", Path(tmp) / "truth.txt"
        script.write_text('if(NIGHT_DEBUG_ENV)\n  file(WRITE "${OUT}" ON)\n'
                          'else()\n  file(WRITE "${OUT}" OFF)\nendif()\n')
        subprocess.run(["cmake", f"-DNIGHT_DEBUG_ENV={value}", f"-DOUT={result}", "-P", script],
                       capture_output=True, text=True, check=True)
        answer = result.read_text()
    if answer not in ("ON", "OFF"):
        raise AssertionError(f"CMake evaluated NIGHT_DEBUG_ENV={value!r} to {answer!r}")
    return answer == "ON"


@unittest.skipUnless((BUILD / "bin/nightmonkey").exists() and (BUILD / "bin/js").exists(),
                     f"no NightMonkey build at {BUILD} (set NIGHT_TEST_BUILD)")
@unittest.skipUnless(shutil.which("node"), "node is not installed")
class DebugEnvTests(unittest.TestCase):
    def run_snapshot(self, program, *options):
        with tempfile.TemporaryDirectory() as tmp:
            module = Path(tmp) / "snapshot.wasm"
            runner = Path(tmp) / "run.js"
            runner.write_text(RUNNER)
            aot = subprocess.run(
                [BUILD / "bin/nightmonkey", "--shell", BUILD / "bin/js", *options, program,
                 "-o", module],
                capture_output=True, text=True, check=False)
            self.assertEqual(aot.returncode, 0, aot.stderr)
            run = subprocess.run(["node", "--no-warnings", runner, module],
                                 capture_output=True, text=True, check=False)
        self.assertEqual(run.returncode, 0, run.stderr)
        return run

    def test_debugging_variables_follow_the_option(self):
        run = self.run_snapshot(PROGRAM, "--mir-exit-census", "--mir-stress", "1")
        # The program ran (the fixture prints its primes).
        self.assertIn("primes", run.stdout)
        stderr = run.stderr
        if debug_env_build():
            self.assertIn("import environ_get", stderr)
            self.assertIn("night: trace", stderr)
            self.assertIn("night: gcstats", stderr)
        else:
            # The fixture never reads the environment, so nothing does.
            self.assertNotIn("import environ_", stderr)
            self.assertNotIn("night: trace", stderr)
            self.assertNotIn("night: gcstats", stderr)

    def test_program_reads_the_run_environment(self):
        # The resumed program's getenv sees this run's variables, not the
        # wizening process's: the shell drops the snapshot's environment.
        with tempfile.TemporaryDirectory() as tmp:
            program = Path(tmp) / "env.js"
            program.write_text('function main() { print("census=" + os.getenv("NIGHT_CENSUS_TRACE")); }\n')
            run = self.run_snapshot(program)
        self.assertIn("census=4", run.stdout)


if __name__ == "__main__":
    unittest.main()
