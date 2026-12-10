#!/usr/bin/env python3
"""Parity diff for --dump-facts output (see likelier/dump.rs).

Usage: diff-facts.py OLD.dump NEW.dump [--table T] [--script SID] [--show N]
       diff-facts.py OLD.dump NEW.dump --fail-on-diff [--show N]

Reports, per table: sites only-old, only-new, agreeing, conflicting.
Quality is compared PER SITE, never by aggregate census.

Without --fail-on-diff the exit status is 0 whatever is found. With it the
status is 1 when an input has a line that is not a `table key = value` row
(likelier/dump.rs; `#` lines and blank lines are skipped), has no fact rows
or gives a row twice, or a table has a site only-old, only-new or
conflicting (one `diff-facts: FAIL: ...` line each), and 0 with a
`diff-facts: ok: ...` line otherwise. --table and --script are refused in
that mode, so a filter cannot empty the comparison. `meta` lines are shown,
not compared.
"""

import argparse
import re
import sys
from collections import defaultdict

# A row as likelier/dump.rs writes it: split at its first ` = `, a table
# name and a nonempty key (which may hold spaces), then the value.
HEAD = re.compile(r"([a-z][a-z_]*) (\S(?:.*\S)?)")


def parse(path, strict=False):
    tables = defaultdict(dict)
    meta = {}
    twice = []  # "table key" given more than once: the last value is used
    bad = []  # strict: the lines that are not rows
    with open(path) as f:
        for n, raw in enumerate(f, 1):
            line = raw.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            if strict:
                head, sep, val = line.partition(" = ")
                m = HEAD.fullmatch(head) if sep else None
                if not m:
                    bad.append(f"{path}:{n}: not a `table key = value` row: {line!r}")
                    continue
                table, key = m.groups()
            else:
                table, rest = line.split(" ", 1)
                if " = " in rest:
                    key, val = rest.split(" = ", 1)
                else:
                    key, val = rest, "1"
            if table == "meta":
                meta[key] = val
            else:
                if key in tables[table]:
                    twice.append(f"{table} {key}")
                tables[table][key] = val
    return meta, tables, twice, bad


def site_script(key):
    return key.split(":")[0]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("old")
    ap.add_argument("new")
    ap.add_argument("--table", help="restrict to one table")
    ap.add_argument("--script", help="restrict to one script id")
    ap.add_argument(
        "--show", type=int, default=0, help="print up to N example keys per bucket"
    )
    ap.add_argument(
        "--fail-on-diff", action="store_true",
        help="exit 1 on any difference, or on an input without fact rows",
    )
    args = ap.parse_args()
    if args.fail_on_diff and (args.table is not None or args.script is not None):
        ap.error("--fail-on-diff compares every table and script: no --table or --script")

    meta_a, a, twice_a, bad_a = parse(args.old, args.fail_on_diff)
    meta_b, b, twice_b, bad_b = parse(args.new, args.fail_on_diff)
    print(
        f"old: {args.old} (classes {meta_a.get('n_classes')}, "
        f"cons {meta_a.get('n_cons')})"
    )
    print(
        f"new: {args.new} (classes {meta_b.get('n_classes')}, "
        f"cons {meta_b.get('n_cons')})"
    )

    names = sorted(set(a) | set(b))
    if args.table:
        names = [t for t in names if t == args.table]

    hdr = f"{'table':<20} {'only-old':>9} {'only-new':>9} {'agree':>9} {'conflict':>9}"
    print(hdr)
    print("-" * len(hdr))
    failures = bad_a + bad_b
    failures += [f"{p} has no fact rows" for p, t in ((args.old, a), (args.new, b)) if not t]
    failures += [f"{p} gives {row} twice" for p, rows in ((args.old, twice_a), (args.new, twice_b)) for row in rows]
    agreeing = 0
    for t in names:
        ta, tb = a.get(t, {}), b.get(t, {})
        keys_a, keys_b = set(ta), set(tb)
        if args.script:
            keys_a = {k for k in keys_a if site_script(k) == args.script}
            keys_b = {k for k in keys_b if site_script(k) == args.script}
        only_a = sorted(keys_a - keys_b)
        only_b = sorted(keys_b - keys_a)
        both = keys_a & keys_b
        agree = sorted(k for k in both if ta[k] == tb[k])
        conflict = sorted(k for k in both if ta[k] != tb[k])
        print(
            f"{t:<20} {len(only_a):>9} {len(only_b):>9} "
            f"{len(agree):>9} {len(conflict):>9}"
        )
        agreeing += len(agree)
        if only_a or only_b or conflict:
            failures.append(
                f"{t}: only-old {len(only_a)}, only-new {len(only_b)}, conflict {len(conflict)}"
            )
        if args.show:
            for label, keys in (
                ("only-old", only_a),
                ("only-new", only_b),
                ("conflict", conflict),
            ):
                for k in keys[: args.show]:
                    if label == "conflict":
                        print(f"    {label} {t} {k}: old=[{ta[k]}] new=[{tb[k]}]")
                    else:
                        src = ta if label == "only-old" else tb
                        print(f"    {label} {t} {k}: [{src[k]}]")
    if not args.fail_on_diff:
        return 0
    for failure in failures:
        print(f"diff-facts: FAIL: {failure}")
    if not failures:
        print(f"diff-facts: ok: {len(names)} tables, {agreeing} rows agree")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
