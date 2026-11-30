#!/usr/bin/env python3
"""Execute the deferred in-process build's contract (--night-warmup) against a
built shell: a cold tree compiles nothing, a warm one builds once from inside
a call, and what the interpreter had started before the build stays its own."""

import argparse
import os
from pathlib import Path
import re
import subprocess


def run(wrapper, env, warmup, fixture, *extra, ok=True):
    result = subprocess.run(
        [str(wrapper), "--night-warmup", str(warmup), *extra, str(fixture)],
        env=env, capture_output=True, text=True, timeout=600,
    )
    if ok:
        assert result.returncode == 0, result.stdout + result.stderr
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    args = parser.parse_args()
    build = args.build.resolve()
    wrapper = build / "bin/inproc-shell.sh"
    tests = Path(__file__).resolve().parent.parent / "tests/jit-test/night"
    if not wrapper.is_file():
        parser.error(f"missing built wrapper: {wrapper}")
    env = os.environ.copy()
    for k in ("NIGHT_INPROCESS_OFF", "NIGHT_OPTIONS", "NIGHT_WARMUP"):
        env.pop(k, None)
    env.update(NIGHT_INPROC_STRICT="1", NIGHT_INPROCESS_STATS="1",
               NIGHT_CACHE_DIR=str(build / "warmup-cache"))

    cold = tests / "warmup-cold-tree.js"
    result = run(wrapper, env, 1000, cold)
    assert "night: inprocess batch:" not in result.stderr, result.stderr
    print("PASS cold tree: nothing compiled")
    # The same script with the build up front compiles the tree.
    result = run(wrapper, env, 0, cold)
    assert "night: inprocess batch:" in result.stderr, result.stderr
    assert re.search(r"\(\d{3,} armed\)", result.stderr), result.stderr
    print("PASS cold tree, warm-up 0: compiled before it ran")

    late = tests / "warmup-late-generators.js"
    result = run(wrapper, env, 10, late)
    assert "night: inprocess batch:" in result.stderr, result.stderr
    assert result.stderr.count("night: inprocess batch:") == 1, result.stderr
    m = re.search(r"night: inprocess warm-up: built after (\d+) calls into (\d+) "
                  r"scripts, (\d+) generator/async scripts kept interpreted", result.stderr)
    assert m, result.stderr
    calls, scripts, kept = map(int, m.groups())
    assert calls >= 10 * scripts, result.stderr
    # counter and doubleLater were called before the build; fresh was not
    # (no self-hosted builtin of the batch is a generator or async).
    assert kept == 2, result.stderr
    print(f"PASS late build: after {calls} calls, {kept} started generators kept interpreted")

    # A failed deferred build: invalid compiler options fail it at the
    # threshold. Strict ends the run although the fixture catches around the
    # call that triggers it; non-strict goes on interpreted.
    failed = tests / "warmup-failed-build.js"
    bad = ("--night-options", "--pipeline invalid-tier")
    result = run(wrapper, env, 10, failed, *bad, ok=False)
    assert result.returncode != 0, result.stdout + result.stderr
    assert "night: inprocess: the deferred batch failed" in result.stderr, result.stderr
    assert result.returncode == 1, result.stdout + result.stderr
    assert "caught" not in result.stdout and "night: inprocess batch:" not in result.stderr, result.stdout + result.stderr
    print("PASS failed deferred build, strict: the run ends")
    lax = dict(env)
    lax.pop("NIGHT_INPROC_STRICT")
    result = run(wrapper, lax, 10, failed, *bad)
    assert "night: inprocess batch:" not in result.stderr, result.stderr
    assert "staying interpreted" in result.stderr, result.stderr
    print("PASS failed deferred build: the run goes on interpreted")

    # Builtins replaced during the warm-up: the build is refused, the run
    # stays interpreted and correct, even under NIGHT_INPROC_STRICT.
    changed = tests / "warmup-builtin-changed.js"
    result = run(wrapper, env, 10, changed)
    assert "night: inprocess batch:" not in result.stderr, result.stderr
    assert "a builtin changed during the warm-up; staying interpreted" in result.stderr, result.stderr
    print("PASS builtins replaced during the warm-up: no build")


if __name__ == "__main__":
    main()
