"""Exercise the regression harness with a temporary shell and test tree."""

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
# SLOW, a recorded census with slow-call sites of the record R, is owned by
# test_census_check.py; the fake shell of the census cases prints it.
from test_census_check import R, SLOW  # noqa: E402


# A fake shell's answer to the runner's question whether the shell has the
# test hooks (`-e <script>`, before the first test): it says it has.
HOOKS_PROBE = '[ "$1" = -e ] && { echo "night-test-hooks: present"; exit 0; }\n'


class NightTestHarnessTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        (self.root / "scripts").mkdir()
        (self.root / "tests/jit-test").mkdir(parents=True)
        for script in ("run-night-tests.sh", "night-test-directives.sh"):
            shutil.copy(Path(__file__).resolve().parents[1] / script, self.root / "scripts" / script)
        (self.root / "tools").mkdir()
        shutil.copy(Path(__file__).resolve().parents[2] / "tools/census-check.py", self.root / "tools")

    def shell(self):
        wrapper = self.root / "build/bin/inproc-shell.sh"
        wrapper.parent.mkdir(parents=True, exist_ok=True)
        wrapper.write_text('#!/usr/bin/env bash\n' + HOOKS_PROBE + 'exec bash "$@"\n')
        wrapper.chmod(0o755)

    def run_harness(self):
        return subprocess.run(
            ["bash", str(self.root / "scripts/run-night-tests.sh")],
            capture_output=True, text=True, check=False,
        )

    def test_empty_suite_is_a_setup_failure(self):
        self.shell()
        result = self.run_harness()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("no regression tests", result.stderr)

    def test_missing_wrapper_is_a_setup_failure(self):
        result = self.run_harness()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("missing executable shell wrapper", result.stderr)

    def test_test_paths_with_spaces_are_run_once(self):
        self.shell()
        (self.root / "tests/jit-test/with spaces.js").write_text("exit 0\n")
        result = self.run_harness()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("night tests: 1 passed, 0 failed", result.stdout)

    def test_shell_failure_fails_the_suite(self):
        self.shell()
        (self.root / "tests/jit-test/failure.js").write_text("exit 7\n")
        result = self.run_harness()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("night tests: 0 passed, 1 failed", result.stdout)

    def exclusion_run(self, version, cache=True):
        self.shell()
        (self.root / "tests/jit-test/ok.js").write_text("exit 0\n")
        (self.root / "tests/jit-test/sub").mkdir(exist_ok=True)
        (self.root / "tests/jit-test/sub/needs-hook.js").write_text("exit 9\n")
        (self.root / "tests/night-tests-excludes-ff147.txt").write_text(
            "# a comment\n\nsub/needs-hook.js\n")
        if cache:
            (self.root / "build/CMakeCache.txt").write_text(
                f"NIGHT_ENGINE_VERSION:STRING={version}\n")
        return self.run_harness()

    def test_version_exclusions_skip_tests_only_for_that_engine(self):
        # A test one engine cannot pass is skipped on that engine's builds and
        # still runs (and fails here) on any other, or with no CMake cache.
        skipped = self.exclusion_run("ff147")
        self.assertEqual(skipped.returncode, 0, skipped.stdout + skipped.stderr)
        self.assertIn("night tests: 1 passed, 0 failed, 1 skipped for engine ff147", skipped.stdout)
        for version, cache in (("ff159", True), (None, False)):
            with self.subTest(version=version):
                other = self.exclusion_run(version, cache)
                self.assertNotEqual(other.returncode, 0)
                self.assertIn("night tests: 1 passed, 1 failed", other.stdout)

    def directive_shell(self, dump):
        # A wrapper that answers NIGHT_OPTIONS=--dump-mir with `dump`, as the
        # AOT lane's dump does, and otherwise passes (the JS is not run).
        wrapper = self.root / "build/bin/inproc-shell.sh"
        wrapper.parent.mkdir(parents=True, exist_ok=True)
        wrapper.write_text(
            "#!/usr/bin/env bash\n" + HOOKS_PROBE +
            '[ "${NIGHT_OPTIONS:-}" = --dump-mir ] && printf \'%s\\n\' "$NIGHT_DUMP"\n'
            'exit 0\n')
        wrapper.chmod(0o755)
        self.env = {"NIGHT_DUMP": dump, "PATH": "/usr/bin:/bin"}

    def run_directives(self, header):
        (self.root / "tests/jit-test/d.js").write_text(header + "exit 0\n")
        return subprocess.run(
            ["bash", str(self.root / "scripts/run-night-tests.sh")],
            capture_output=True, text=True, check=False, env=self.env, cwd=self.root,
        )

    def test_mir_directives(self):
        self.directive_shell("func @s1 {\n  init_field\n}")
        ok = self.run_directives(
            "// |night-test| setpref=a.b=true\n"
            "// |night-test| mir-has=init_field\n"
            "// |night-test| mir-lacks=js.rt.initprop\n")
        self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
        self.assertIn("night tests: 1 passed, 0 failed", ok.stdout)
        # Each of these must fail, for its own reason.
        for header, why in (
            ("// |night-test| mir-lacks=init_field\n", "still contains init_field"),
            ("// |night-test| mir-has=absent_op\n", "lacks absent_op"),
        ):
            with self.subTest(header=header):
                bad = self.run_directives(header)
                self.assertNotEqual(bad.returncode, 0)
                self.assertIn(why, bad.stdout)

    def test_empty_dump_cannot_satisfy_mir_lacks(self):
        self.directive_shell("")
        bad = self.run_directives("// |night-test| mir-lacks=js.rt.initprop\n")
        self.assertNotEqual(bad.returncode, 0)
        self.assertIn("printed no function", bad.stdout)

    def test_rejected_mir_is_not_evidence(self):
        self.directive_shell("func @s1 {\n  init_field\n}\nnight: invalid MIR for sid#2:\nfunc @s2 {}")
        bad = self.run_directives(
            "// |night-test| mir-has=init_field\n"
            "// |night-test| mir-lacks=js.rt.initprop\n")
        self.assertNotEqual(bad.returncode, 0)
        self.assertIn("rejected a body as invalid MIR", bad.stdout)

    def test_failed_dump_run_fails_the_file(self):
        self.directive_shell("func @s1 {}")
        wrapper = self.root / "build/bin/inproc-shell.sh"
        wrapper.write_text(
            "#!/usr/bin/env bash\n" + HOOKS_PROBE +
            '[ "${NIGHT_OPTIONS:-}" = --dump-mir ] && { echo func @s1; exit 3; }\n'
            "exit 0\n")
        bad = self.run_directives("// |night-test| mir-lacks=js.rt.initprop\n")
        self.assertNotEqual(bad.returncode, 0)
        self.assertIn("--dump-mir run failed", bad.stdout)

    def logging_shell(self, probe_answer):
        # Logs the lane marker and whether the run is the hooks probe, the
        # --dump-mir run or a test; answers the probe with `probe_answer`.
        wrapper = self.root / "build/bin/inproc-shell.sh"
        wrapper.parent.mkdir(parents=True, exist_ok=True)
        wrapper.write_text(
            "#!/usr/bin/env bash\n"
            'kind=test; [ "$1" = -e ] && kind=probe; [ "${NIGHT_OPTIONS:-}" = --dump-mir ] && kind=dump\n'
            'echo "$kind lane=${NIGHT_TEST_LANE-unset} off=${NIGHT_INPROCESS_OFF-unset}" >> "$NIGHT_LOG"\n'
            f'[ "$kind" = probe ] && {{ {probe_answer}; }}\n'
            '[ "$kind" = dump ] && echo "func @s1 { init_field }"\n'
            "exit 0\n")
        wrapper.chmod(0o755)
        self.log = self.root / "log"
        self.log.write_text("")
        self.env = {"NIGHT_LOG": str(self.log), "PATH": "/usr/bin:/bin"}

    def test_lane_marker_reaches_every_shell_run(self):
        self.logging_shell('echo "night-test-hooks: present"; exit 0')
        cases = (
            ({}, ["probe lane=aot off=1", "test lane=aot off=unset", "dump lane=aot off=unset"]),
            ({"NIGHT_INPROCESS_OFF": "0", "NIGHT_TEST_LANE": "interpreter"},
             ["probe lane=aot off=1", "test lane=aot off=0", "dump lane=aot off=0"]),
            ({"NIGHT_INPROCESS_OFF": "1", "NIGHT_TEST_LANE": "aot"},
             ["probe lane=interpreter off=1", "test lane=interpreter off=1"]),
        )
        for extra, runs in cases:
            with self.subTest(extra=extra):
                self.log.write_text("")
                self.env = {**self.env, **extra}
                ok = self.run_directives("// |night-test| mir-has=init_field\n")
                self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
                self.assertEqual(self.log.read_text().splitlines(), runs)
                for name in extra:
                    del self.env[name]

    def test_a_lane_marker_test_must_declare_it(self):
        self.logging_shell('echo "night-test-hooks: present"; exit 0')
        declared = "// |night-test| lane-marker=required\n"
        for body in ("nightTestLane();\n", "nightTestLane ();\n", "// see nightTestLane\n"):
            with self.subTest(body=body):
                self.log.write_text("")
                bad = self.run_directives(body)
                self.assertEqual(bad.returncode, 1, bad.stdout + bad.stderr)
                self.assertIn("FAIL tests/jit-test/d.js: it names nightTestLane without the directive "
                              "lane-marker=required", bad.stdout)
                self.assertEqual(self.log.read_text().splitlines(), ["probe lane=aot off=1"])
                ok = self.run_directives(declared + body)
                self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
        # A reader that fails stops the run: it does not mean "no directives".
        reader = self.root / "scripts/night-test-directives.sh"
        text = reader.read_text()
        reader.write_text("echo '// |night-test| lane-marker=required'\nexit 1\n")
        broken = self.run_directives(declared + "nightTestLane();\n")
        self.assertEqual(broken.returncode, 2, broken.stdout + broken.stderr)
        self.assertIn("run-night-tests: cannot read the directives of tests/jit-test/d.js", broken.stderr)
        self.assertNotIn("night tests:", broken.stdout)
        reader.write_text(text)
        crlf = self.run_directives("// |night-test| lane-marker=required\r\nnightTestLane();\r\n")
        self.assertEqual(crlf.returncode, 0, crlf.stdout + crlf.stderr)
        # The directive has one value, and counts only among the leading lines.
        self.assertEqual(self.run_directives("// |night-test| lane-marker=maybe\n").returncode, 2)
        self.assertEqual(self.run_directives("var x;\n" + declared + "nightTestLane();\n").returncode, 1)

    def test_shell_without_test_hooks_stops_before_the_first_test(self):
        # Each answer is a shell that cannot be shown to have the hooks: it
        # says it has none, says nothing, fails, says more than the line, or
        # says the line and fails.
        for answer in ('echo "night-test-hooks: absent"; exit 0', "exit 0", "exit 3",
                       'echo "night-test-hooks: present"; echo ReferenceError; exit 0',
                       'echo "night-test-hooks: present"; exit 3'):
            with self.subTest(answer=answer):
                self.logging_shell(answer)
                bad = self.run_directives("")
                self.assertEqual(bad.returncode, 2, bad.stdout + bad.stderr)
                self.assertIn("-DNIGHT_TEST_HOOKS=ON", bad.stderr)
                self.assertNotIn("night tests:", bad.stdout)
                self.assertEqual(self.log.read_text().splitlines(), ["probe lane=aot off=1"])

    def census_shell(self, status=0):
        # Logs NIGHT_OPTIONS and the argv of every run but the hooks probe. A
        # run whose options have --block-census is a census run: it prints
        # the recorded census SLOW and ends with `status`.
        wrapper = self.root / "build/bin/inproc-shell.sh"
        wrapper.parent.mkdir(parents=True, exist_ok=True)
        wrapper.write_text(
            "#!/usr/bin/env bash\n" + HOOKS_PROBE +
            'kind=test; case " ${NIGHT_OPTIONS:-} " in *" --block-census "*) kind=census ;; esac\n'
            '[ "${NIGHT_OPTIONS:-}" = --dump-mir ] && kind=dump\n'
            'echo "$kind options=[${NIGHT_OPTIONS-unset}] argv=[$*]" >> "$NIGHT_LOG"\n'
            '[ "$kind" = dump ] && echo "func @s1 { init_field }"\n'
            f'[ "$kind" = census ] && {{ cat "$NIGHT_CENSUS"; exit {status}; }}\n'
            "exit 0\n")
        wrapper.chmod(0o755)
        (self.root / "census.txt").write_text(SLOW)
        self.log = self.root / "log"
        self.log.write_text("")
        self.env = {"NIGHT_LOG": str(self.log), "NIGHT_CENSUS": str(self.root / "census.txt"),
                    "PATH": "/usr/bin:/bin"}

    HOLDS = f"// |night-test| census=--slow {R}=1..3 --site {R}=500:1..1 --site {R}=500:1..1\n"
    VIOLATED = f"// |night-test| census=--slow {R}=5..9\n"
    VIOLATION = f"census: FAIL rule 4: record {R} made 2 slow calls, expected 5..9"

    def test_census_directive(self):
        self.census_shell()
        with self.subTest("a bound that holds"):
            ok = self.run_directives(self.HOLDS)
            self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
            self.assertEqual(ok.stdout.splitlines()[-2:], ["night tests: census-checked 1 files, 1 passed",
                                                           "night tests: 1 passed, 0 failed"])
        with self.subTest("a bound that is violated"):
            bad = self.run_directives(self.VIOLATED)
            self.assertEqual(bad.returncode, 1, bad.stdout + bad.stderr)
            lines = bad.stdout.splitlines()
            self.assertEqual(lines[:2], ["FAIL tests/jit-test/d.js: the census check failed", self.VIOLATION])
            self.assertEqual(lines[-2:], ["night tests: census-checked 1 files, 0 passed",
                                          "night tests: 0 passed, 1 failed"])
        # Several census= lines are one checker call: their --site arguments
        # are one assignment, and no line's rule is lost.
        site = f"// |night-test| census=--site {R}=500:1..1\n"
        op = "// |night-test| census=--op {} --count 500\n"
        with self.subTest("two lines that hold together"):
            ok = self.run_directives(site + site)
            self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
            self.assertIn("night tests: census-checked 1 files, 1 passed", ok.stdout)
        for name, header, why in (
                ("the second line is violated", self.HOLDS + self.VIOLATED, self.VIOLATION),
                ("a repeated --op", op.format("missing_op") + op.format("publish_layout"),
                 "census-check.py: error: --op and --count are given once"),
                *((f"help is not a check: {arguments!r}", f"// |night-test| census={arguments}\n",
                   "FAIL tests/jit-test/d.js: the census directive asks for help, not a check")
                  # The checker ends a help request with status 0; argparse takes -h in a
                  # cluster, and the runner splits the arguments on tabs as well.
                  for arguments in ("--help", "\t--help", "-hh", "--help\t--op missing",
                                    f"--slow {R}=5..9 -hx", f"--slow {R}=1..3\t-h"))):
            with self.subTest(name):
                bad = self.run_directives(header)
                self.assertEqual(bad.returncode, 1, bad.stdout + bad.stderr)
                self.assertIn(why, bad.stdout.splitlines())
                self.assertEqual(bad.stdout.splitlines()[-2:], ["night tests: census-checked 1 files, 0 passed",
                                                                "night tests: 0 passed, 1 failed"])

    def test_census_run_keeps_the_lane_configuration(self):
        # The lane's own NIGHT_OPTIONS with the two options appended (the
        # --dump-mir run replaces them), and the file's --setpref arguments.
        self.census_shell()
        argv = f"argv=[--setpref=a.b=true {self.root / 'tests/jit-test/d.js'}]"
        census = "--mir-exit-census --block-census"
        for lane, appended in ((None, census), ("--pipeline mir --strict-coverage",
                                                "--pipeline mir --strict-coverage " + census)):
            with self.subTest(lane=lane):
                self.log.write_text("")
                if lane is not None:
                    self.env["NIGHT_OPTIONS"] = lane
                ok = self.run_directives("// |night-test| setpref=a.b=true\n" + self.HOLDS)
                self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
                self.assertEqual(self.log.read_text().splitlines(), [
                    f"test options=[{'unset' if lane is None else lane}] {argv}",
                    f"census options=[{appended}] {argv}"])

    def test_census_run_is_made_beside_a_failing_mir_has(self):
        self.census_shell()
        bad = self.run_directives("// |night-test| mir-has=absent_op\n" + self.VIOLATED)
        self.assertEqual(bad.returncode, 1, bad.stdout + bad.stderr)
        self.assertEqual(bad.stdout.splitlines(), [
            "FAIL tests/jit-test/d.js: the compiled module lacks absent_op",
            "FAIL tests/jit-test/d.js: the census check failed", self.VIOLATION,
            f"census: FAILED: 3 exit sites, 0 taken (0 allowed); record {R}: 2 sites, 2 executing, 2 slow calls",
            "night tests: census-checked 1 files, 0 passed", "night tests: 0 passed, 1 failed"])

    def test_census_run_only_where_the_lane_lowers_through_mir(self):
        # Not in the interpreter lane, under --pipeline baseline or under an
        # active --mir-stress: the file passes on its plain run alone, and
        # the count shows that nothing was census-checked.
        self.census_shell()
        cases = (({"NIGHT_INPROCESS_OFF": "1"}, 0),
                 ({"NIGHT_OPTIONS": "--pipeline baseline --strict-coverage"}, 0),
                 ({"NIGHT_OPTIONS": "--pipeline mir --mir-stress 3 --strict-coverage"}, 0),
                 ({"NIGHT_OPTIONS": "--pipeline mir --mir-stress 0 --strict-coverage"}, 1),
                 # The compiler takes the last value of each option.
                 ({"NIGHT_OPTIONS": "--pipeline baseline --pipeline mir"}, 1),
                 ({"NIGHT_OPTIONS": "--pipeline mir --pipeline baseline"}, 0),
                 ({"NIGHT_OPTIONS": "--mir-stress 3 --mir-stress 0"}, 1),
                 ({"NIGHT_OPTIONS": "--mir-stress 0 --mir-stress 3"}, 0),
                 # The compiler reads the value as a u32 (+0 is 0, off) and splits
                 # the words on any whitespace, a CR included.
                 ({"NIGHT_OPTIONS": "--mir-stress +0"}, 1),
                 ({"NIGHT_OPTIONS": "--mir-stress 3 --mir-stress +00"}, 1),
                 ({"NIGHT_OPTIONS": "--mir-stress +3"}, 0),
                 ({"NIGHT_OPTIONS": "--mir-stress 0\r"}, 1),
                 ({"NIGHT_OPTIONS": "--pipeline\rbaseline"}, 0),
                 # The words are not globbed (a file named baseline is in the directory).
                 ({"NIGHT_OPTIONS": "--pipeline b?seline"}, 1))
        (self.root / "baseline").write_text("")
        base = self.env
        for extra, checked in cases:
            with self.subTest(extra=extra):
                self.log.write_text("")
                self.env = {**base, **extra}
                ok = self.run_directives(self.HOLDS)
                self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)
                self.assertEqual(ok.stdout.splitlines(), [
                    f"night tests: census-checked {checked} files, {checked} passed",
                    "night tests: 1 passed, 0 failed"])
                # One line per run; the logged options may hold a CR.
                self.assertEqual([l.split()[0] for l in self.log.read_bytes().decode().split("\n")[:-1]],
                                 ["test", "census"][:1 + checked])

    def test_a_failed_census_run_fails_the_file(self):
        self.census_shell(status=3)
        bad = self.run_directives(self.HOLDS)
        self.assertEqual(bad.returncode, 1, bad.stdout + bad.stderr)
        lines = bad.stdout.splitlines()
        self.assertEqual(lines[0], "FAIL tests/jit-test/d.js: the census run failed")
        self.assertEqual(lines[-2:], ["night tests: census-checked 1 files, 0 passed",
                                      "night tests: 0 passed, 1 failed"])

    def test_unknown_directive_is_a_setup_failure(self):
        self.directive_shell("func @s1 {}")
        bad = self.run_directives("// |night-test| mir-lack=x\n")
        self.assertEqual(bad.returncode, 2)
        self.assertIn("unknown night-test directive", bad.stderr)


if __name__ == "__main__":
    unittest.main()
