#!/usr/bin/env python3
"""Run the tests that need a real build, all of them, on one build.

usage: test-build-level.py BUILD_DIR

scripts/tests/test_no_test_hooks.py, test_census_check.py,
test_nochange_gate.py and test_timing.py skip what they cannot run (no
NIGHT_TEST_BUILD; a build without NIGHT_TEST_HOOKS). On the build hosted CI
makes nothing may be skipped, so this fails unless exactly EXPECTED tests ran,
none was skipped and all passed (an expected failure is not a pass either): a
suite that did not load, ran nothing or skipped is not a pass. EXPECTED is a
written number on purpose: adding a test without changing it fails here.
"""

import os
import sys
import unittest
from pathlib import Path

MODULES = ["scripts.tests.test_no_test_hooks", "scripts.tests.test_census_check",
           "scripts.tests.test_nochange_gate", "scripts.tests.test_timing"]
EXPECTED = 68


def main():
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    os.environ["NIGHT_TEST_BUILD"] = sys.argv[1]
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromNames(MODULES))
    # An expected failure is a test that did not pass: not a pass here.
    failed = len(result.failures) + len(result.errors) + len(result.expectedFailures) + len(result.unexpectedSuccesses)
    ok = failed == 0 and result.testsRun == EXPECTED and not result.skipped
    print(f"build-level tests: {'ok' if ok else 'FAILED'}: ran {result.testsRun} of {EXPECTED}, "
          f"{len(result.skipped)} skipped, {failed} failed")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
