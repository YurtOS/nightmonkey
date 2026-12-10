"""scripts/run-aot-differential.sh smoke: which night tests it compares.

A test that declares `// |night-test| lane-marker=required` calls
nightTestLane(), which needs the marker only scripts/run-night-tests.sh sets;
here it would throw the same error in both lanes and count as agreeing. The
smoke run leaves it out and says so.
"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]


class SmokeCorpusTests(unittest.TestCase):
    def test_a_lane_marker_test_is_left_out_and_named(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for d in ("scripts", "build/bin", "tests/differential/corpus", "tests/jit-test/night"):
                (root / d).mkdir(parents=True)
            for script in ("run-aot-differential.sh", "night-test-directives.sh"):
                shutil.copy(REPO / "scripts" / script, root / "scripts" / script)
            # The comparison itself is replaced: it lists the files it is given.
            (root / "scripts/aot-differential.py").write_text(
                "import sys\nif sys.argv[1] == 'files':\n    print('\\n'.join(['compared:'] + sys.argv[3:]))\n")
            wrapper = root / "build/bin/inproc-shell.sh"
            wrapper.write_text("#!/usr/bin/env bash\nexit 0\n")
            wrapper.chmod(0o755)
            (root / "tests/aot-differential-allow.txt").write_text("")
            night = root / "tests/jit-test/night"
            (night / "plain.js").write_text("assertEq(1, 1);\n")
            (night / "probe.js").write_text(
                "// |night-test| setpref=a.b=true\n// |night-test| lane-marker=required\nnightTestLane ();\n")
            # The directive is read as the runner reads it: a CR line end is
            # not part of it,
            (night / "crlf.js").write_text("// |night-test| lane-marker=required\r\nnightTestLane();\r\n")
            # and it counts only in the leading block, as a whole line.
            (night / "late.js").write_text("var x;\n// |night-test| lane-marker=required\n")
            (night / "words.js").write_text(
                "// |night-test| setpref=note=// |night-test| lane-marker=required\n"
                "// nightTestLane() and // |night-test| lane-marker=required, in prose\n")
            run = subprocess.run(["bash", root / "scripts/run-aot-differential.sh", "smoke", root / "build"],
                                 capture_output=True, text=True, check=False)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            lines = run.stdout.splitlines()
            self.assertEqual([l for l in lines if l.startswith("run-aot-differential: not compared")],
                             ["run-aot-differential: not compared, it needs the night-test lane marker: night/" + n
                              for n in ("crlf.js", "probe.js")])
            compared = lines[lines.index("compared:") + 1:]
            compared = [l for l in compared if l.startswith(str(root))]
            self.assertEqual(compared, [str(root / "tests/differential/corpus"), str(night / "late.js"),
                                        str(night / "plain.js"), str(night / "words.js")])
            # A reader that fails stops the run: it does not mean "not declared".
            (root / "scripts/night-test-directives.sh").write_text(
                "echo '// |night-test| lane-marker=required'\nexit 1\n")
            run = subprocess.run(["bash", root / "scripts/run-aot-differential.sh", "smoke", root / "build"],
                                 capture_output=True, text=True, check=False)
            self.assertEqual(run.returncode, 2, run.stdout + run.stderr)
            self.assertIn("run-aot-differential: cannot read the directives of night/crlf.js", run.stderr)
            self.assertNotIn("compared", run.stdout)

    def test_the_checked_in_probe_fixture_is_one(self):
        lines = (REPO / "tests/jit-test/night/test-hooks.js").read_text().splitlines()
        self.assertIn("// |night-test| lane-marker=required", lines[:2])


if __name__ == "__main__":
    unittest.main()
