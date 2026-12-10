#!/usr/bin/env python3
"""Run the layout table's unit tests (tests/runtime/layout_table_test.cpp,
built as bin/night-layout-test for wasm32-wasi) under bin/wasm-jit-runner and
require every case to pass, and exactly EXPECTED of them to have run."""

import argparse
from pathlib import Path
import re
import subprocess
import sys

# The number of cases in tests/runtime/layout_table_test.cpp. A build that
# silently drops cases fails here.
EXPECTED = 104


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    args = parser.parse_args()
    build = args.build.resolve()
    runner = build / "bin/wasm-jit-runner"
    test = build / "bin/night-layout-test"
    for path in (runner, test):
        if not path.is_file():
            print(f"layout-table: missing {path}", file=sys.stderr)
            return 1
    result = subprocess.run([str(runner), "--dir", "/", str(test)],
                            capture_output=True, text=True, timeout=600)
    sys.stdout.write(result.stdout)
    sys.stderr.write(result.stderr)
    if result.returncode != 0:
        print(f"layout-table: FAILED (exit {result.returncode})")
        return 1
    m = re.search(r"^layout-table tests: (\d+) passed, (\d+) failed$",
                  result.stdout, re.M)
    if not m:
        print("layout-table: no summary line")
        return 1
    passed, failed = int(m.group(1)), int(m.group(2))
    if failed != 0:
        print(f"layout-table: FAILED ({failed} failed)")
        return 1
    if passed != EXPECTED:
        print(f"layout-table: expected {EXPECTED} tests, ran {passed}")
        return 1
    print(f"layout-table: {passed} passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
