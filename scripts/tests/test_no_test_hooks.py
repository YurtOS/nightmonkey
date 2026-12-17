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
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BUILD = os.environ.get("NIGHT_TEST_BUILD")
BIN = Path(BUILD).resolve() / "bin" if BUILD else None

# The globals, and their natives as the linker's name section spells them.
GLOBALS = ("nightClassWord", "nightTestStamp", "nightTestLane", "nightTestPrivateHook")
NATIVES = ("NightClassWord", "NightTestStamp", "NightTestLane", "NightTestPrivateHook")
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


if __name__ == "__main__":
    unittest.main()
