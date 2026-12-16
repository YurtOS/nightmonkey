#!/usr/bin/env python3
"""Check a MIR exit and block census: no exit was taken, and a named op ran.

Usage: census-check.py [--op MNEMONIC --count N] [--slow RECORD=MIN..MAX]...
                       [--site RECORD=EXEC:MIN..MAX]... [--allow-exit SID:PC]... OUTPUT

At least one of --op (with --count, each once), --slow and --site is given.

OUTPUT is the combined stdout and stderr of ONE js-inproc invocation with
NIGHT_OPTIONS="--mir-exit-census --block-census": its static lines
(`night: mir exit <id> sid#<s> pc <p> <what>`, `night: mir block <id>
sid#<s> <block> <ops...>`) and its counts (`night: census kind <k> id <id>
n <n>`, kind 90 exits, kind 98 blocks) come from the same compilation. With
a --slow or --site rule the slow-call sites are read as well: the static
lines `night: mir slowcall <id> sid#<s> <block> <record>` (the record is the
rest of the line) and the counts of kind 97; a site with no slow call has no
count line, so an absent count is 0. Without such a rule slow-call lines are
not read, whatever their form. Ids
are per compiler process, so the lines of another invocation (a separate
--dump-mir run, say) must not be mixed in.

Fails closed. Rules:
  1. Complete join. One `night: census sites N` line, with N the number of
     count lines of every kind but 98 (the runtime's primary map; block
     counts are printed apart from it); every (kind, id) counted once, of
     any kind; static lines of both kinds; every static id once; every
     exit or block count with n > 0 names exactly one static line. With a
     --slow or --site rule the same holds for slow-call lines and counts,
     and: every slow-call line names its block; that block has exactly one
     static block line and ran at least as often as the site made slow
     calls; no two sites of a record a rule names share a block (an op that
     makes a slow call ends its MIR block, so two such sites are one op
     counted twice or a body lowered twice).
  2. No exit. No exit count with n > 0, but for the (script, pc) pairs given
     with --allow-exit; an allowance nothing used fails too.
  3. The path ran. The counts of the blocks whose ops include MNEMONIC sum
     to N. A block count says the block was entered, not that it finished,
     so this means something only together with rule 2.
  4. --slow RECORD=MIN..MAX: some site has RECORD, and the slow-call counts
     of all sites with it sum to MIN..MAX.
  5. --site RECORD=EXEC:MIN..MAX (EXEC at least 1), once per executing site:
     some site has RECORD, and its executing sites (those whose block ran at
     least once) match the record's --site arguments one to one: as many
     sites as arguments, each site's block ran its argument's EXEC times and
     its slow calls are within MIN..MAX. Any such assignment passes, so the
     rule says which site is which only where the arguments differ in EXEC
     or the record has one executing site: two sites with equal EXEC and
     exchanged slow counts pass.
Exit status: 0 pass, 1 a rule failed (one `census: FAIL rule <n>: ...` line
each), 2 usage or an OUTPUT that cannot be read.
"""

import argparse
import re
import sys

EXIT, SLOW, BLOCK = 90, 97, 98
STATIC_EXIT = re.compile(r"night: mir exit (\d+) sid#(\d+) pc (\d+) (.+)")
# The block, a space, then its ops joined by spaces (flow.rs): a block with
# no ops ends in the space.
STATIC_BLOCK = re.compile(r"night: mir block (\d+) sid#(\d+) (b\d+) ((?:\S+(?: \S+)*)?)")
STATIC_SLOW = re.compile(r"night: mir slowcall (\d+) sid#(\d+) (b\d+) (.+)")
SLOW_LINE = "night: mir slowcall "
COUNT = re.compile(r"night: census kind (\d+) id (\d+) n (\d+)")
SITES = re.compile(r"night: census sites (\d+)")
CLAIMED = ("night: mir exit ", "night: mir block ", "night: census ")


def one_to_one(fits):
    """Whether every row of `fits` (a list of column sets) can take a column of its own."""
    taken = {}  # column -> row

    def place(row, seen):
        for column in fits[row] - seen:
            seen.add(column)
            if column not in taken or place(taken[column], seen):
                taken[column] = row
                return True
        return False

    return all(place(row, set()) for row in range(len(fits)))


def check(text, op, want, allowed, slow=(), site_rules=()):
    failures = []
    join_slow = bool(slow or site_rules)
    claimed = CLAIMED + (SLOW_LINE,) if join_slow else CLAIMED
    static = {EXIT: {}, BLOCK: {}, SLOW: {}}
    counts = {EXIT: {}, BLOCK: {}, SLOW: {}}
    sites = []  # the header's record count, per `night: census sites` line
    primary = 0  # the records the header counts: every kind but the blocks'
    counted = set()  # (kind, id) of every count line, of any kind
    for line in text.splitlines():
        if not line.startswith(claimed):
            continue
        if m := STATIC_EXIT.fullmatch(line):
            kind, ident, record = EXIT, int(m[1]), (int(m[2]), int(m[3]))
        elif m := STATIC_BLOCK.fullmatch(line):
            kind, ident, record = BLOCK, int(m[1]), ((int(m[2]), m[3]), m[4].split())
        elif m := STATIC_SLOW.fullmatch(line):
            kind, ident, record = SLOW, int(m[1]), ((int(m[2]), m[3]), m[4])
        elif line.startswith(SLOW_LINE):
            failures.append(f"rule 1: slow-call line without a block: {line}")
            continue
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
    # The slow-call sites, by record: (id, block, how often the block ran, slow calls).
    block_ids = {}
    for ident, (where, _) in static[BLOCK].items():
        block_ids.setdefault(where, []).append(ident)
    named = {rule[0] for rule in (*slow, *site_rules)}
    sites_of, shared = {}, {}
    for ident, (where, record) in sorted(static[SLOW].items() if join_slow else ()):
        blocks = block_ids.get(where, [])
        if len(blocks) != 1:
            failures.append(f"rule 1: slowcall {ident} names sid#{where[0]} {where[1]}, which "
                            + (f"{len(blocks)} static block lines share" if blocks else "has no static block line"))
        ran, calls = sum(counts[BLOCK].get(i, 0) for i in blocks), counts[SLOW].get(ident, 0)
        if len(blocks) == 1 and calls > ran:
            failures.append(f"rule 1: slowcall {ident} made {calls} slow calls in sid#{where[0]} {where[1]}, "
                            f"which ran {ran} times")
        sites_of.setdefault(record, []).append((ident, where, ran, calls))
        if record in named:
            shared.setdefault((record, where), []).append(ident)
    for (record, where), idents in shared.items():
        if len(idents) > 1:
            failures.append(f"rule 1: slowcalls {' and '.join(map(str, idents))} are both record {record} "
                            f"in sid#{where[0]} {where[1]}")
    if join_slow:
        for ident, n in sorted(counts[SLOW].items()):
            if n > 0 and ident not in static[SLOW]:
                failures.append(f"rule 1: kind {SLOW} id {ident} n {n} has no static line")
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
    taken = sum(1 for n in counts[EXIT].values() if n > 0)
    summary = [f"{len(static[EXIT])} exit sites, {taken} taken ({len(used)} allowed)"]
    if op is not None:
        holders = [i for i, (_, ops) in static[BLOCK].items() if op in ops]
        got = sum(counts[BLOCK].get(i, 0) for i in holders)
        if not holders:
            failures.append(f"rule 3: no block holds {op}")
        elif got != want:
            failures.append(f"rule 3: blocks with {op} ran {got} times, expected {want}")
        summary.append(f"{len(holders)} blocks with {op}, entered {got} times")
    for record, low, high in slow:
        got = sum(calls for _, _, _, calls in sites_of.get(record, ()))
        if record not in sites_of:
            failures.append(f"rule 4: no site has record {record}")
        elif not low <= got <= high:
            failures.append(f"rule 4: record {record} made {got} slow calls, expected {low}..{high}")
    bounds = {}  # record -> its --site arguments
    for record, *bound in site_rules:
        bounds.setdefault(record, []).append(bound)
    for record, wanted in bounds.items():
        if record not in sites_of:
            failures.append(f"rule 5: no site has record {record}")
            continue
        executing = [s for s in sites_of[record] if s[2] > 0]
        fits = [{i for i, (runs, low, high) in enumerate(wanted) if ran == runs and low <= calls <= high}
                for _, _, ran, calls in executing]
        if len(executing) != len(wanted) or not one_to_one(fits):
            found = "; ".join(f"sid#{sid} {block} ran {ran} times with {calls} slow calls"
                              for _, (sid, block), ran, calls in executing) or "none"
            failures.append(f"rule 5: record {record}: its {len(executing)} executing sites ({found}) "
                            f"do not match its {len(wanted)} --site arguments one to one")
    for record in sorted(named):
        found = sites_of.get(record, [])
        summary.append(f"record {record}: {len(found)} sites, {sum(1 for s in found if s[2] > 0)} executing, "
                       f"{sum(s[3] for s in found)} slow calls")
    return failures, "; ".join(summary)


def site(text):
    m = re.fullmatch(r"(\d+):(\d+)", text)
    if not m:
        raise argparse.ArgumentTypeError(f"expected SID:PC, found {text!r}")
    return int(m[1]), int(m[2])


def positive(text):
    if not text.isdigit() or int(text) == 0:
        raise argparse.ArgumentTypeError(f"expected a count above 0, found {text!r}")
    return int(text)


def slow_bound(text):
    m = re.fullmatch(r"(.+)=(\d+)\.\.(\d+)", text)
    if not m or int(m[2]) > int(m[3]):
        raise argparse.ArgumentTypeError(f"expected RECORD=MIN..MAX, found {text!r}")
    return m[1], int(m[2]), int(m[3])


def site_bound(text):
    m = re.fullmatch(r"(.+)=(\d+):(\d+)\.\.(\d+)", text)
    if not m or int(m[2]) == 0 or int(m[3]) > int(m[4]):  # an executing site ran at least once
        raise argparse.ArgumentTypeError(f"expected RECORD=EXEC:MIN..MAX, found {text!r}")
    return m[1], int(m[2]), int(m[3]), int(m[4])


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("output")
    ap.add_argument("--op", action="append", help="the mnemonic rule 3 counts")
    ap.add_argument("--count", action="append", type=positive, help="how often its blocks must have run")
    ap.add_argument("--slow", action="append", default=[], type=slow_bound, metavar="RECORD=MIN..MAX")
    ap.add_argument("--site", action="append", default=[], type=site_bound, metavar="RECORD=EXEC:MIN..MAX")
    ap.add_argument("--allow-exit", action="append", default=[], type=site, metavar="SID:PC")
    args = ap.parse_args()
    if (args.op is None) != (args.count is None):
        ap.error("--op and --count are given together")
    if args.op is not None:
        if len(args.op) > 1 or len(args.count) > 1:  # the last would win silently
            ap.error("--op and --count are given once")
        args.op, args.count = args.op[0], args.count[0]
    if args.op is None and not args.slow and not args.site:
        ap.error("at least one of --op, --slow, --site is required")
    try:
        with open(args.output) as f:
            text = f.read()
    except (OSError, UnicodeDecodeError) as e:
        print(f"census-check: cannot read {args.output!r}: {e}", file=sys.stderr)
        return 2
    failures, summary = check(text, args.op, args.count, set(args.allow_exit), args.slow, args.site)
    for failure in failures:
        print(f"census: FAIL {failure}")
    print(f"census: {'FAILED' if failures else 'ok'}: {summary}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
