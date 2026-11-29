#!/usr/bin/env python3
"""AOT differential runner: compiled code must match the interpreter.

Every test runs twice through the NightMonkey shell wrapper
(build/bin/inproc-shell.sh): once interpreter-only (NIGHT_INPROCESS_OFF=1)
and once with the test AOT-compiled in-process (--night-inprocess, strict).
Both runs load tests/differential/observe.js right before the test, which
prints every -0 and NaN that print or an assertion would hide as its exact
IEEE-754 bits. The runs must agree on stdout (with those records), stderr
(uncaught exceptions: type, message, location) and the exit status.

  aot-differential.py shell <shell args...>
      One test, as a jstests.py shell (scripts/aot-differential-shell.sh):
      runs both lanes, records the outcome under $NIGHT_DIFF_OUT, and passes
      the AOT lane's stdout (records stripped), stderr and status on, so the
      harness's verdict is the AOT lane's.
  aot-differential.py files <out> <file.js|dir>...
      Plain scripts (the seed corpus), each as `shell <file>`.
  aot-differential.py report <out> [--allow FILE]
      Summarises <out>; fails on a mismatch the allow list does not name, or
      on nothing compared.
  aot-differential.py selftest <inject-runner>
      End to end proof with a real build: a wasm-jit-runner built with
      --features inject-divergence (wasm-jit-runner/src/inject.rs) flips one
      constant in compiled code only; the runner must report the mismatch
      that print cannot show, and report nothing without the injection.

Environment: NIGHT_DIFF_BUILD (the build directory, default <repo>/build),
NIGHT_DIFF_SHELL (the shell wrapper, default <build>/bin/inproc-shell.sh),
NIGHT_DIFF_OUT (shell mode's output directory), NIGHT_DIFF_TESTS_ROOT (test
names are relative to it; default: the jstests root found in the path),
NIGHT_DIFF_TIMEOUT (seconds per lane, default 150). NIGHT_OPTIONS reaches the
AOT lane as the wrapper reads it.

A mismatch is rerun in the interpreter lane: if the interpreter disagrees
with itself the test is nondeterministic (reported, not a failure). A lane
that times out makes the test incomparable (reported, not a failure).
"""

import difflib
import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
OBSERVE = REPO / "tests/differential/observe.js"
# A record is always a whole print() line, but may follow putstr() output.
RECORD = re.compile(rb"NIGHT-DIFF \S+ [0-9a-f]{16}\n")
EXCEPTION = re.compile(r"(uncaught exception: .*|\b[A-Z][A-Za-z]*(?:Error|Exception)\b: .*)")
DIFF_LINES = 60

_children = set()  # the running lanes' processes (each leads its own group)
# Reentrant: the signal handler runs on the thread that may hold it.
_children_lock = threading.RLock()


def _on_signal(signum, _frame):
    # jstests.py sends SIGABRT, then SIGKILL, to a test over its timeout; take
    # the running lanes' process groups down with us.
    with _children_lock:
        for child in _children:
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except OSError:
                pass
    os._exit(128 + signum)


def build_dir():
    return Path(os.environ.get("NIGHT_DIFF_BUILD", REPO / "build"))


def shell_path():
    return os.environ.get("NIGHT_DIFF_SHELL") or str(build_dir() / "bin/inproc-shell.sh")


# Shell options that take a value: their value is not the test.
VALUE_OPTIONS = {"-f", "-e", "-p", "--module", "--selfhosted-xdr-path", "--selfhosted-xdr-mode",
                 "--module-load-path", "--night-options"}


def instrument(args):
    """args with `-f observe.js` right before the test (the last `-f X` or
    `--module X`, or a trailing positional script, which becomes `-f X`);
    None if there is none."""
    hook = ["-f", str(OBSERVE)]
    if "--check" in args:  # jstests --test-reflect-stringify: not a run
        return None
    if len(args) >= 2 and args[-2] in ("-f", "--module"):
        return args[:-2] + hook + args[-2:]
    if args and not args[-1].startswith("-") and (len(args) == 1 or args[-2] not in VALUE_OPTIONS):
        # As `-f`: the wrapper compiles its last `-f` as the positional script,
        # and would take a positional after the hook for the hook's argument.
        return args[:-1] + hook + ["-f", args[-1]]
    return None


def test_name(args):
    path = args[-1] if args else "<none>"
    root = os.environ.get("NIGHT_DIFF_TESTS_ROOT")
    if root:
        try:
            return str(Path(path).resolve().relative_to(Path(root).resolve()))
        except ValueError:
            pass
    marker = "/js/src/tests/"
    if marker in path:
        return path.split(marker, 1)[1]
    try:
        return str(Path(path).resolve().relative_to(REPO))
    except ValueError:
        return path


def run_lane(lane, args, timeout):
    """(rc, stdout, stderr) of one lane; rc None on a timeout."""
    env = dict(os.environ)
    if lane == "interp":
        env["NIGHT_INPROCESS_OFF"] = "1"
    else:
        env["NIGHT_INPROCESS_OFF"] = "0"
        env["NIGHT_INPROC_STRICT"] = "1"
    with _children_lock:
        child = subprocess.Popen(
            [shell_path(), *args], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, env=env, start_new_session=True)
        _children.add(child)
    try:
        out, err = child.communicate(timeout=timeout)
        rc = child.returncode
    except subprocess.TimeoutExpired:
        os.killpg(child.pid, signal.SIGKILL)
        out, err = child.communicate()
        rc = None
    finally:
        with _children_lock:
            _children.discard(child)
    return rc, out, err


def exception_of(stderr):
    for line in stderr.decode("utf-8", "replace").splitlines():
        m = EXCEPTION.search(line)
        if m:
            return m.group(1)
    return None


def unified(name, a, b):
    lines = list(difflib.unified_diff(
        a.decode("utf-8", "replace").splitlines(), b.decode("utf-8", "replace").splitlines(),
        f"interpreter/{name}", f"aot/{name}", lineterm="", n=1))
    if len(lines) > DIFF_LINES:
        lines = lines[:DIFF_LINES] + [f"... ({len(lines) - DIFF_LINES} more diff lines)"]
    return "\n".join(lines)


def compare(args):
    """Run both lanes; returns (record dict, aot lane result)."""
    timeout = float(os.environ.get("NIGHT_DIFF_TIMEOUT", "150"))
    run_args = instrument(args)
    name = test_name(args)
    if run_args is None:
        aot = run_lane("aot", args, timeout)
        return {"test": name, "kind": "uninstrumented"}, aot
    interp = run_lane("interp", run_args, timeout)
    aot = run_lane("aot", run_args, timeout)
    rec = {"test": name}
    if interp[0] is None or aot[0] is None:
        rec["kind"] = "timeout"
        rec["timed_out"] = [lane for lane, r in (("interpreter", interp), ("aot", aot)) if r[0] is None]
        return rec, aot
    if interp == aot:
        rec["kind"] = "same"
        return rec, aot
    rec["status"] = {"interpreter": interp[0], "aot": aot[0]}
    rec["exception"] = {"interpreter": exception_of(interp[2]), "aot": exception_of(aot[2])}
    if interp[1] != aot[1]:
        rec["stdout"] = unified(name, interp[1], aot[1])
    if interp[2] != aot[2]:
        rec["stderr"] = unified(name, interp[2], aot[2])
    # Upstream's own verdict first: jstests.py does not fail a test its
    # manifest marks `random`, and neither does this comparison.
    if manifest_random(args[-1]):
        rec["kind"] = "nondeterministic"
        rec["why"] = "its |reftest| line marks it random"
        return rec, aot
    # Then the interpreter against itself, twice: output that changes from
    # run to run (timings, ms clocks) is not a divergence.
    rec["kind"] = "mismatch"
    for _ in range(RERUNS):
        if run_lane("interp", run_args, timeout) != interp:
            rec["kind"] = "nondeterministic"
            rec["why"] = "the interpreter's output changed between runs"
            break
    return rec, aot


RERUNS = 2
REFTEST = re.compile(r"\|reftest\|(.*)")


def manifest_random(path):
    """Whether the test's `// |reftest| ...` line (jstests' in-file manifest,
    its first line) marks it plain `random`."""
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            first = f.readline()
    except OSError:
        return False
    m = REFTEST.search(first)
    return bool(m) and "random" in m.group(1).split("--")[0].split()


def record_path(out, test):
    import hashlib
    safe = re.sub(r"[^A-Za-z0-9._-]", "_", test)
    return Path(out) / f"{safe}-{hashlib.sha256(test.encode()).hexdigest()[:8]}.json"


def save(out, rec):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    # One short line per test, appended atomically (O_APPEND, well under
    # PIPE_BUF) by the harness's parallel workers.
    line = (rec["test"].replace("\t", " ").replace("\n", " ") + "\t" + rec["kind"] + "\n").encode()
    fd = os.open(out / "results.tsv", os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
    try:
        os.write(fd, line)
    finally:
        os.close(fd)
    if rec["kind"] != "same":
        record_path(out, rec["test"]).write_text(json.dumps(rec, indent=1) + "\n")


def cmd_shell(args):
    out = os.environ.get("NIGHT_DIFF_OUT")
    if not out:
        print("aot-differential: NIGHT_DIFF_OUT is not set", file=sys.stderr)
        return 2
    rec, (rc, stdout, stderr) = compare(args)
    # Not a test: jstests.py evaluates manifest conditions with `-e`; that
    # run goes to the AOT lane alone and is not recorded.
    if rec["kind"] != "uninstrumented":
        save(out, rec)
    sys.stdout.buffer.write(RECORD.sub(b"", stdout))
    sys.stdout.flush()
    sys.stderr.buffer.write(stderr)
    sys.stderr.flush()
    if rc is None:
        print("aot-differential: the AOT lane timed out", file=sys.stderr)
        return 1
    # A signal death (negative status) is reported as the shell would.
    return rc if rc >= 0 else 128 - rc


def cmd_files(argv):
    jobs = os.cpu_count() or 1
    if argv[:1] == ["-j"]:
        jobs, argv = int(argv[1]), argv[2:]
    if len(argv) < 2:
        print("usage: aot-differential.py files [-j N] <out> <file.js|dir>...", file=sys.stderr)
        return 2
    out, paths = argv[0], argv[1:]
    files = []
    for p in map(Path, paths):
        files.extend(sorted(p.rglob("*.js")) if p.is_dir() else [p])
    if not files:
        print("aot-differential: no scripts found", file=sys.stderr)
        return 2
    from concurrent.futures import ThreadPoolExecutor

    def one(f):
        rec, _ = compare([str(f.resolve())])
        save(out, rec)
        return rec

    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        for rec in pool.map(one, files):
            print(f"{rec['kind']:16} {rec['test']}", flush=True)
    return 0


def read_allow(path):
    """{test: reason}. One entry per line: `<test path>  # <reason>`; the
    reason is required."""
    allow = {}
    if not path:
        return allow
    for n, raw in enumerate(Path(path).read_text().splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        test, sep, reason = line.partition("#")
        test, reason = test.strip(), reason.strip()
        if not sep or not reason or not test or " " in test:
            raise SystemExit(f"{path}:{n}: want `<test path>  # <reason>`, got: {raw}")
        allow[test] = reason
    return allow


def cmd_report(argv):
    usage = "usage: aot-differential.py report <out> [--allow FILE] [--require-jstests]"
    allow_path = None
    if "--allow" in argv:
        i = argv.index("--allow")
        if i + 1 >= len(argv):
            print(usage, file=sys.stderr)
            return 2
        allow_path = argv[i + 1]
        argv = argv[:i] + argv[i + 2:]
    # The seed corpus alone must not pass a jstests run that compared none.
    require_jstests = "--require-jstests" in argv
    argv = [a for a in argv if a != "--require-jstests"]
    if len(argv) != 1:
        print(usage, file=sys.stderr)
        return 2
    out = Path(argv[0])
    allow = read_allow(allow_path)
    results = out / "results.tsv"
    rows = []
    if results.exists():
        for line in results.read_text().splitlines():
            test, _, kind = line.rpartition("\t")
            rows.append((test, kind))
    counts = {}
    for _, kind in rows:
        counts[kind] = counts.get(kind, 0) + 1
    compared = counts.get("same", 0) + counts.get("mismatch", 0)
    failing, allowed = [], []
    for test, kind in rows:
        if kind != "mismatch":
            continue
        (allowed if test in allow else failing).append(test)
    for kind in ("nondeterministic", "timeout"):
        for test, k in rows:
            if k == kind:
                print(f"NIGHT-DIFF-{kind.upper()} {test}")
    for test in allowed:
        print(f"NIGHT-DIFF-ALLOWED {test}  # {allow[test]}")
    for test in failing:
        print(f"NIGHT-DIFF-MISMATCH {test}")
        rec = json.loads(record_path(out, test).read_text())
        status = rec.get("status", {})
        print(f"  status: interpreter {status.get('interpreter')}, aot {status.get('aot')}")
        exc = rec.get("exception", {})
        if exc.get("interpreter") != exc.get("aot"):
            print(f"  exception: interpreter {exc.get('interpreter')!r}, aot {exc.get('aot')!r}")
        for stream in ("stdout", "stderr"):
            if stream in rec:
                print(f"  {stream}:")
                print("\n".join("    " + line for line in rec[stream].splitlines()))
    seen = {test for test, _ in rows}
    for test in sorted(set(allow) - {t for t, k in rows if k == "mismatch"}):
        if test in seen:
            print(f"NIGHT-DIFF-NOTE allow-list entry no longer differs: {test}")
    summary = " ".join(f"{k}={counts.get(k, 0)}" for k in
                       ("same", "mismatch", "nondeterministic", "timeout"))
    print(f"NIGHT-DIFF-SUMMARY tests={len(rows)} {summary} allowed={len(allowed)} failing={len(failing)}")
    if compared == 0:
        print("aot-differential: nothing was compared", file=sys.stderr)
        return 1
    if require_jstests and not any(k in ("same", "mismatch") and not t.startswith("tests/")
                                   for t, k in rows):
        print("aot-differential: no jstest was compared", file=sys.stderr)
        return 1
    return 1 if failing else 0


def cmd_selftest(argv):
    if len(argv) != 1:
        print("usage: aot-differential.py selftest <inject-runner>", file=sys.stderr)
        return 2
    runner = str(Path(argv[0]).resolve())
    test = REPO / "tests/differential/selftest/inject-flip-sign.js"
    ok = True

    def check(cond, what):
        nonlocal ok
        print(("ok   " if cond else "FAIL ") + what)
        ok = ok and cond

    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        log = tmp / "inject.log"
        base = {k: os.environ.get(k) for k in ("NIGHT_RUNNER", "NIGHT_INJECT_DIVERGENCE",
                                                "NIGHT_INJECT_DIVERGENCE_LOG")}
        try:
            os.environ["NIGHT_RUNNER"] = runner
            os.environ.pop("NIGHT_INJECT_DIVERGENCE", None)
            clean, _ = compare([str(test)])
            check(clean["kind"] == "same", f"no injection: {clean['kind']} (want same)")

            os.environ["NIGHT_INJECT_DIVERGENCE"] = "flip-sign-1234.5"
            os.environ["NIGHT_INJECT_DIVERGENCE_LOG"] = str(log)
            rec, _ = compare([str(test)])
            fired = log.exists() and any(int(l.split()[1]) > 0 for l in log.read_text().split("\n") if l)
            check(fired, "the injection rewrote a constant in compiled code")
            check(rec["kind"] == "mismatch", f"injection: {rec['kind']} (want mismatch)")
            diff = rec.get("stdout", "")
            check("-NIGHT-DIFF print[0] 0000000000000000" in diff
                  and "+NIGHT-DIFF print[0] 8000000000000000" in diff,
                  "the diff shows +0 (interpreter) against -0 (AOT) bit for bit")
            interp = run_lane("interp", [str(test)], 150)
            aot = run_lane("aot", [str(test)], 150)
            check(interp == aot,
                  "without the observation hook both lanes print the same text (print hides -0)")

            out = tmp / "out"
            save(out, rec)
            allow = tmp / "allow.txt"
            allow.write_text("tests/differential/selftest/inject-flip-sign.js  # selftest\n")
            quiet = subprocess.run([sys.executable, __file__, "report", str(out)],
                                   capture_output=True, text=True)
            check(quiet.returncode == 1 and "NIGHT-DIFF-MISMATCH tests/differential/selftest/" in quiet.stdout,
                  "report fails on the mismatch")
            allowed = subprocess.run([sys.executable, __file__, "report", str(out), "--allow", str(allow)],
                                     capture_output=True, text=True)
            check(allowed.returncode == 0, "report passes once the allow list names it")
        finally:
            for k, v in base.items():
                if v is None:
                    os.environ.pop(k, None)
                else:
                    os.environ[k] = v
    print("selftest: " + ("passed" if ok else "FAILED"))
    return 0 if ok else 1


def main():
    signal.signal(signal.SIGABRT, _on_signal)
    signal.signal(signal.SIGTERM, _on_signal)
    if len(sys.argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    cmd, argv = sys.argv[1], sys.argv[2:]
    if cmd == "shell":
        return cmd_shell(argv)
    if cmd == "files":
        return cmd_files(argv)
    if cmd == "report":
        return cmd_report(argv)
    if cmd == "selftest":
        return cmd_selftest(argv)
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
