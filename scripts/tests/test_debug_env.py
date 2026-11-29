"""The NIGHT_* debugging variables are read only with -DNIGHT_DEBUG_ENV=ON.

An embedder may stub the WASI environment (componentize-js does), so a
snapshot from a build without -DNIGHT_DEBUG_ENV=ON must not touch the WASI
environment imports unless the program itself reads the environment, and
must not act on NIGHT_CENSUS_TRACE (looked up lazily on a census-instrumented
module's first census event) or NIGHT_GC_STATS. A build with the option on is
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
    """Whether the runtime was compiled with NIGHT_DEBUG_ENV, as CMake
    resolved the option: the runtime target's generated defines (Makefile or
    Ninja generator), not the raw cache value read a second time."""
    makefile = BUILD / "CMakeFiles" / "night_runtime.dir" / "flags.make"
    ninja = BUILD / "build.ninja"
    if makefile.exists():
        defines = [l for l in makefile.read_text().splitlines() if l.startswith("CXX_DEFINES")]
    elif ninja.exists():
        defines = [l for l in ninja.read_text().splitlines() if l.strip().startswith("DEFINES")]
    else:
        raise AssertionError(f"{BUILD}: no flags.make or build.ninja to read the defines from")
    if not defines:
        raise AssertionError(f"{BUILD}: no compile defines found for the runtime")
    return any("-DNIGHT_DEBUG_ENV=1" in l for l in defines)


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
