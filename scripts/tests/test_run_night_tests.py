"""Exercise the regression harness with a temporary shell and test tree."""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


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
            capture_output=True, text=True, check=False, env=self.env,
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

    def test_unknown_directive_is_a_setup_failure(self):
        self.directive_shell("func @s1 {}")
        bad = self.run_directives("// |night-test| mir-lack=x\n")
        self.assertEqual(bad.returncode, 2)
        self.assertIn("unknown night-test directive", bad.stderr)


if __name__ == "__main__":
    unittest.main()
