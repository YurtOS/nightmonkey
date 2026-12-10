#!/usr/bin/env python3
"""Check a MIR exit and block census: no exit was taken, and a named op ran.

Usage: census-check.py --op MNEMONIC --count N [--allow-exit SID:PC]... OUTPUT

OUTPUT is the combined stdout and stderr of ONE js-inproc invocation with
NIGHT_OPTIONS="--mir-exit-census --block-census": its static lines
(`night: mir exit <id> sid#<s> pc <p> <what>`, `night: mir block <id>
sid#<s> <block> <ops...>`) and its counts (`night: census kind <k> id <id>
n <n>`, kind 90 exits, kind 98 blocks) come from the same compilation. Ids
are per compiler process, so the lines of another invocation (a separate
--dump-mir run, say) must not be mixed in.

Fails closed. Rules:
  1. Complete join. One `night: census sites N` line, with N the number of
     count lines of every kind but 98 (the runtime's primary map; block
     counts are printed apart from it); every (kind, id) counted once, of
     any kind; static lines of both kinds; every static id once; every
     exit or block count with n > 0 names exactly one static line.
  2. No exit. No exit count with n > 0, but for the (script, pc) pairs given
     with --allow-exit; an allowance nothing used fails too.
  3. The path ran. The counts of the blocks whose ops include MNEMONIC sum
     to N. A block count says the block was entered, not that it finished,
     so this means something only together with rule 2.
Exit status: 0 pass, 1 a rule failed (one `census: FAIL rule <n>: ...` line
each), 2 usage or an OUTPUT that cannot be read.
"""

import argparse
import re
import sys

EXIT, BLOCK = 90, 98
STATIC_EXIT = re.compile(r"night: mir exit (\d+) sid#(\d+) pc (\d+) (.+)")
# The block, a space, then its ops joined by spaces (flow.rs): a block with
# no ops ends in the space.
STATIC_BLOCK = re.compile(r"night: mir block (\d+) sid#(\d+) (b\d+) ((?:\S+(?: \S+)*)?)")
COUNT = re.compile(r"night: census kind (\d+) id (\d+) n (\d+)")
SITES = re.compile(r"night: census sites (\d+)")
CLAIMED = ("night: mir exit ", "night: mir block ", "night: census ")


def check(text, op, want, allowed):
    failures = []
    static = {EXIT: {}, BLOCK: {}}
    counts = {EXIT: {}, BLOCK: {}}
    sites = []  # the header's record count, per `night: census sites` line
    primary = 0  # the records the header counts: every kind but the blocks'
    counted = set()  # (kind, id) of every count line, of any kind
    for line in text.splitlines():
        if not line.startswith(CLAIMED):
            continue
        if m := STATIC_EXIT.fullmatch(line):
            kind, ident, record = EXIT, int(m[1]), (int(m[2]), int(m[3]))
        elif m := STATIC_BLOCK.fullmatch(line):
            kind, ident, record = BLOCK, int(m[1]), m[4].split()
        elif m := COUNT.fullmatch(line):
            kind, ident = int(m[1]), int(m[2])
            primary += kind != BLOCK
            if (kind, ident) in counted:
                failures.append(f"rule 1: two counts for kind {kind} id {ident}")
            counted.add((kind, ident))
            if kind in counts:
                counts[kind][ident] = int(m[3])
            continue
        elif m := SITES.fullmatch(line):
            sites.append(int(m[1]))
            continue
        else:
            failures.append(f"rule 1: unreadable census line: {line}")
            continue
        if ident in static[kind]:
            failures.append(f"rule 1: two static lines for kind {kind} id {ident}")
        static[kind][ident] = record
    if len(sites) != 1:
        failures.append(f"rule 1: {len(sites)} `night: census sites` lines, expected 1 (one census-enabled run)")
    elif sites[0] != primary:
        failures.append(f"rule 1: `night: census sites {sites[0]}`, but {primary} records other than block counts")
    for kind, name in ((EXIT, "exit"), (BLOCK, "block")):
        if not static[kind]:
            failures.append(f"rule 1: no static `night: mir {name}` line")
        for ident, n in sorted(counts[kind].items()):
            if n > 0 and ident not in static[kind]:
                failures.append(f"rule 1: kind {kind} id {ident} n {n} has no static line")
    used = set()
    for ident, n in sorted(counts[EXIT].items()):
        where = static[EXIT].get(ident)
        if n == 0 or where is None:
            continue
        if where in allowed:
            used.add(where)
        else:
            failures.append(f"rule 2: exit {ident} sid#{where[0]} pc {where[1]} taken {n} times")
    for sid, pc in sorted(allowed - used):
        failures.append(f"rule 2: --allow-exit {sid}:{pc} matched no taken exit")
    holders = [i for i, ops in static[BLOCK].items() if op in ops]
    got = sum(counts[BLOCK].get(i, 0) for i in holders)
    if not holders:
        failures.append(f"rule 3: no block holds {op}")
    elif got != want:
        failures.append(f"rule 3: blocks with {op} ran {got} times, expected {want}")
    taken = sum(1 for n in counts[EXIT].values() if n > 0)
    summary = (f"{len(static[EXIT])} exit sites, {taken} taken ({len(used)} allowed); "
               f"{len(holders)} blocks with {op}, entered {got} times")
    return failures, summary


def site(text):
    m = re.fullmatch(r"(\d+):(\d+)", text)
    if not m:
        raise argparse.ArgumentTypeError(f"expected SID:PC, found {text!r}")
    return int(m[1]), int(m[2])


def positive(text):
    if not text.isdigit() or int(text) == 0:
        raise argparse.ArgumentTypeError(f"expected a count above 0, found {text!r}")
    return int(text)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("output")
    ap.add_argument("--op", required=True, help="the mnemonic rule 3 counts")
    ap.add_argument("--count", required=True, type=positive, help="how often its blocks must have run")
    ap.add_argument("--allow-exit", action="append", default=[], type=site, metavar="SID:PC")
    args = ap.parse_args()
    try:
        with open(args.output) as f:
            text = f.read()
    except (OSError, UnicodeDecodeError) as e:
        print(f"census-check: cannot read {args.output!r}: {e}", file=sys.stderr)
        return 2
    failures, summary = check(text, args.op, args.count, set(args.allow_exit))
    for failure in failures:
        print(f"census: FAIL {failure}")
    print(f"census: {'FAILED' if failures else 'ok'}: {summary}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
