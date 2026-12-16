"""tools/census-check.py: every rule passes on a green census and fails alone.

GREEN is recorded: the constructor's static lines and every count of
tests/fixtures/census/ctor.js (500 constructions) run as
  NIGHT_OPTIONS="--mir-exit-census --block-census" build/bin/inproc-shell.sh ctor.js
at 0172c25 (the full output has 2,512 lines; the other functions never ran).
Each failing case is GREEN with one edit. With NIGHT_TEST_BUILD (a built
CMake build directory) the live class runs the same program, and one that
exits, through the built shell, so a change of the census line formats is a
failure here and not a checker that silently reads nothing.
"""

import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
CHECKER = REPO / "tools/census-check.py"
BUILD = os.environ.get("NIGHT_TEST_BUILD")

GREEN = """\
night: mir block 0 sid#11 b0 const.val guard.unbox.i32
night: mir block 1 sid#11 b2 const.val exit
night: mir exit 0 sid#11 pc 0 Continue
night: mir block 2 sid#11 b1 jump
night: mir block 3 sid#11 b4 frame.store guard.unbox.obj
night: mir block 4 sid#11 b5 guard.ctor
night: mir block 5 sid#11 b7 box init_field
night: mir block 6 sid#11 b6 const.val exit
night: mir exit 1 sid#11 pc 13 Continue
night: mir block 7 sid#11 b8 const.i32 box weaken init_field
night: mir block 8 sid#11 b10 const.val exit
night: mir exit 2 sid#11 pc 24 Continue
night: mir block 9 sid#11 b9 publish_layout return
night: census sites 0
night: census kind 98 id 0 n 500
night: census kind 98 id 2 n 500
night: census kind 98 id 3 n 500
night: census kind 98 id 4 n 500
night: census kind 98 id 5 n 500
night: census kind 98 id 7 n 500
night: census kind 98 id 9 n 500
"""
# The same run with exit 1 taken every time: one record in the primary map,
# which the header counts, and its block's count.
EXIT_TAKEN = GREEN.replace("night: census sites 0\n", "night: census sites 1\nnight: census kind 90 id 1 n 500\n") \
    + "night: census kind 98 id 6 n 500\n"

# GREEN with three slow-call sites (kind 97, T2's line format): two of the
# record R in the blocks b7 and b8, which ran 500 times each, with one slow
# call each, and one site of another record. The header counts every count
# line of a kind other than 98, so it reads 3 here.
R = "js.rt.initelem:hidden"
OTHER = "getprop.data x"
SLOW = GREEN.replace("night: census sites 0\n", f"""\
night: mir slowcall 0 sid#11 b7 {R}
night: mir slowcall 1 sid#11 b8 {R}
night: mir slowcall 2 sid#11 b9 {OTHER}
night: census sites 3
night: census kind 97 id 0 n 1
night: census kind 97 id 1 n 1
night: census kind 97 id 2 n 4
""")


def check(text, *options):
    with tempfile.TemporaryDirectory() as tmp:
        output = Path(tmp) / "census.txt"
        output.write_text(text)
        result = subprocess.run(
            [sys.executable, CHECKER, *(options or ("--op", "publish_layout", "--count", "500")), output],
            capture_output=True, text=True, check=False)
    return result.returncode, result.stdout.splitlines() + result.stderr.splitlines()


class CensusCheckTests(unittest.TestCase):
    def assert_fails(self, text, *failures, options=()):
        status, lines = check(text, *options)
        self.assertEqual(status, 1, lines)
        self.assertEqual([l for l in lines if l.startswith("census: FAIL ")],
                         ["census: FAIL " + f for f in failures])
        self.assertTrue(lines[-1].startswith("census: FAILED: "), lines)

    def test_green_census_passes(self):
        self.assertEqual(check(GREEN), (0, [
            "census: ok: 3 exit sites, 0 taken (0 allowed); 1 blocks with publish_layout, entered 500 times"]))
        # The named op is the fixture family's: the two field stores.
        self.assertEqual(check(GREEN, "--op", "init_field", "--count", "1000")[0], 0)

    def test_rule_1_unmapped_ids(self):
        # The static line of an active block, then of a taken exit, deleted.
        self.assert_fails(GREEN.replace("night: mir block 3 sid#11 b4 frame.store guard.unbox.obj\n", ""),
                          "rule 1: kind 98 id 3 n 500 has no static line")
        self.assert_fails((EXIT_TAKEN).replace("night: mir exit 1 sid#11 pc 13 Continue\n", ""),
                          "rule 1: kind 90 id 1 n 500 has no static line")

    def test_rule_1_ambiguous_or_unreadable(self):
        self.assert_fails(GREEN + "night: mir block 9 sid#12 b0 publish_layout return\n",
                          "rule 1: two static lines for kind 98 id 9")
        self.assert_fails(GREEN + "night: census kind 98 id 9 n 1\n",
                          "rule 1: two counts for kind 98 id 9",
                          "rule 3: blocks with publish_layout ran 1 times, expected 500")
        self.assert_fails(GREEN + "night: mir exit 3 sid#11 at 30 Continue\n",
                          "rule 1: unreadable census line: night: mir exit 3 sid#11 at 30 Continue")
        status, lines = check(GREEN + GREEN)
        self.assertEqual(status, 1)
        self.assertIn("census: FAIL rule 1: 2 `night: census sites` lines, expected 1 (one census-enabled run)", lines)
        self.assertIn("census: FAIL rule 1: two static lines for kind 90 id 0", lines)

    def test_a_block_without_instructions(self):
        # flow.rs prints `{b} {}` with the ops joined by spaces, so a block
        # with none ends in a space; a block line in no other shape is read.
        empty = "night: mir block 10 sid#11 b11 \nnight: census kind 98 id 10 n 500\n"
        self.assertEqual(check(GREEN + empty), check(GREEN))
        for line in ("night: mir block 10 sid#11 b11", "night: mir block 10 sid#11 b11  ",
                     "night: mir block 10 sid#11 b11 jump "):
            with self.subTest(line=line):
                self.assert_fails(GREEN + line + "\n", f"rule 1: unreadable census line: {line}")

    def test_rule_1_the_header_counts_the_records(self):
        # A taken exit's record deleted, the header left: no rule 2 finding
        # to see, so the record count is what catches it.
        self.assert_fails(EXIT_TAKEN.replace("night: census kind 90 id 1 n 500\n", ""),
                          "rule 1: `night: census sites 1`, but 0 records other than block counts")
        self.assert_fails(GREEN + "night: census kind 90 id 1 n 0\n",
                          "rule 1: `night: census sites 0`, but 1 records other than block counts")
        # One record missing and another given twice: the header's count
        # still fits, so the repeat is what catches it.
        other = "night: census kind 65 id 7 n 3\n"
        two = EXIT_TAKEN.replace("night: census sites 1\n", "night: census sites 2\n" + other)
        self.assertEqual(check(two, "--op", "publish_layout", "--count", "500", "--allow-exit", "11:13")[0], 0)
        self.assert_fails(two.replace("night: census kind 90 id 1 n 500\n", other),
                          "rule 1: two counts for kind 65 id 7")
        # Records of other kinds are counted too; block counts are not.
        self.assertEqual(check(GREEN.replace("night: census sites 0\n",
                                             "night: census sites 1\nnight: census kind 65 id 7 n 3\n"))[0], 0)

    def test_rule_1_no_census(self):
        empty = ["rule 1: 0 `night: census sites` lines, expected 1 (one census-enabled run)",
                 "rule 1: no static `night: mir exit` line", "rule 1: no static `night: mir block` line",
                 "rule 3: no block holds publish_layout"]
        self.assert_fails("", *empty)
        self.assert_fails("42\nnight: tier 3 mir\n", *empty)
        # The counts without their static lines (a run joined with nothing).
        counts = "".join(l + "\n" for l in GREEN.splitlines() if l.startswith("night: census "))
        self.assert_fails(counts, empty[1], empty[2],
                          *[f"rule 1: kind 98 id {i} n 500 has no static line" for i in (0, 2, 3, 4, 5, 7, 9)],
                          empty[3])
        # Only one of the two options was on.
        self.assert_fails("".join(l + "\n" for l in GREEN.splitlines() if " mir exit " not in l), empty[1])

    def test_rule_2_an_exit_was_taken(self):
        self.assert_fails(EXIT_TAKEN, "rule 2: exit 1 sid#11 pc 13 taken 500 times")
        status, lines = check(EXIT_TAKEN, "--op", "publish_layout", "--count", "500",
                              "--allow-exit", "11:13")
        self.assertEqual((status, lines), (0, [
            "census: ok: 3 exit sites, 1 taken (1 allowed); 1 blocks with publish_layout, entered 500 times"]))
        # An allowance for another pc does not cover it, and is itself stale.
        self.assert_fails(EXIT_TAKEN, "rule 2: exit 1 sid#11 pc 13 taken 500 times",
                          "rule 2: --allow-exit 11:24 matched no taken exit",
                          options=("--op", "publish_layout", "--count", "500", "--allow-exit", "11:24"))

    def test_rule_3_the_named_op_ran_the_expected_number_of_times(self):
        self.assert_fails(GREEN.replace("id 9 n 500", "id 9 n 499"),
                          "rule 3: blocks with publish_layout ran 499 times, expected 500")
        self.assert_fails(GREEN.replace("id 9 n 500", "id 9 n 501"),
                          "rule 3: blocks with publish_layout ran 501 times, expected 500")
        self.assert_fails(GREEN.replace("night: census kind 98 id 9 n 500\n", ""),
                          "rule 3: blocks with publish_layout ran 0 times, expected 500")
        self.assert_fails(GREEN, "rule 3: no block holds ctor.stamp",
                          options=("--op", "ctor.stamp", "--count", "500"))
        # A mnemonic is matched whole: `init_field` is not `init_field.x`.
        self.assert_fails(GREEN.replace("box init_field\n", "box init_field.x\n"),
                          "rule 3: blocks with init_field ran 500 times, expected 1000",
                          options=("--op", "init_field", "--count", "1000"))

    def test_usage(self):
        cases = ((("--op", "publish_layout"), "--op and --count are given together"),
                 (("--count", "500"), "--op and --count are given together"),
                 (("--op", "publish_layout", "--count", "0"), "expected a count above 0, found '0'"),
                 (("--op", "publish_layout", "--count", "500", "--allow-exit", "11"), "expected SID:PC, found '11'"))
        for options, message in cases:
            with self.subTest(options=options):
                status, lines = check(GREEN, *options)
                self.assertEqual(status, 2)
                self.assertIn(message, lines[-1])

    def test_rule_4_slow_sum(self):
        with self.subTest("a sum of 2 inside 1..3"):
            self.assertEqual(check(SLOW, "--slow", f"{R}=1..3"), (0, [
                f"census: ok: 3 exit sites, 0 taken (0 allowed); record {R}: 2 sites, 2 executing, 2 slow calls"]))
        with self.subTest("no site has the record"):
            self.assert_fails(SLOW, "rule 4: no site has record js.rt.no.such.record",
                              options=("--slow", "js.rt.no.such.record=0..0"))
        with self.subTest("one below MIN"):
            self.assert_fails(SLOW, f"rule 4: record {R} made 2 slow calls, expected 3..3",
                              options=("--slow", f"{R}=3..3"))
        with self.subTest("one above MAX"):
            self.assert_fails(SLOW, f"rule 4: record {R} made 2 slow calls, expected 0..1",
                              options=("--slow", f"{R}=0..1"))

    def test_rule_5_site_bounds(self):
        one = ("--site", f"{R}=500:1..1")
        sites = "sid#11 b7 ran 500 times with 1 slow calls; sid#11 b8 ran 500 times with 1 slow calls"
        with self.subTest("two sites, two arguments"):
            self.assertEqual(check(SLOW, *one, *one)[0], 0)
        with self.subTest("no site has the record"):
            self.assert_fails(SLOW, "rule 5: no site has record js.rt.no.such.record",
                              options=("--site", "js.rt.no.such.record=500:1..1"))
        with self.subTest("EXEC off by one"):
            self.assert_fails(SLOW, f"rule 5: record {R}: its 2 executing sites ({sites}) "
                                    "do not match its 2 --site arguments one to one",
                              options=(*one, "--site", f"{R}=501:1..1"))
        with self.subTest("one executing site too many"):
            self.assert_fails(SLOW, f"rule 5: record {R}: its 2 executing sites ({sites}) "
                                    "do not match its 1 --site arguments one to one", options=one)
        with self.subTest("one executing site too few"):
            self.assert_fails(SLOW, f"rule 5: record {R}: its 2 executing sites ({sites}) "
                                    "do not match its 3 --site arguments one to one", options=(*one, *one, *one))
        with self.subTest("slow calls outside MIN..MAX"):
            self.assert_fails(SLOW, f"rule 5: record {R}: its 2 executing sites ({sites}) "
                                    "do not match its 2 --site arguments one to one",
                              options=(*one, "--site", f"{R}=500:2..2"))
        with self.subTest("a site whose block never ran is not an executing site"):
            idle = SLOW.replace("night: census kind 98 id 7 n 500\n", "") \
                .replace("night: census kind 97 id 1 n 1\n", "").replace("census sites 3", "census sites 2")
            self.assertEqual(check(idle, *one), (0, [
                f"census: ok: 3 exit sites, 0 taken (0 allowed); record {R}: 2 sites, 1 executing, 1 slow calls"]))

    def test_slow_records_fail_closed(self):
        rule = ("--slow", f"{R}=1..3")
        with self.subTest("a count whose id has no static line"):
            self.assert_fails(SLOW.replace("census sites 3\n", "census sites 4\nnight: census kind 97 id 9 n 1\n"),
                              "rule 1: kind 97 id 9 n 1 has no static line", options=rule)
        with self.subTest("a block with no static block line"):
            self.assert_fails(SLOW.replace(f"slowcall 1 sid#11 b8 {R}", f"slowcall 1 sid#11 b99 {R}"),
                              "rule 1: slowcall 1 names sid#11 b99, which has no static block line", options=rule)
        with self.subTest("a block two static block lines share"):
            self.assert_fails(SLOW + "night: mir block 10 sid#11 b7 jump\n",
                              "rule 1: slowcall 0 names sid#11 b7, which 2 static block lines share", options=rule)
        with self.subTest("the same site counted twice"):
            self.assert_fails(SLOW.replace(f"slowcall 1 sid#11 b8 {R}", f"slowcall 1 sid#11 b7 {R}"),
                              f"rule 1: slowcalls 0 and 1 are both record {R} in sid#11 b7", options=rule)
        with self.subTest("two static lines for one id"):
            self.assert_fails(SLOW + f"night: mir slowcall 2 sid#11 b9 {OTHER}\n",
                              "rule 1: two static lines for kind 97 id 2", options=rule)
        # A slow call cannot outnumber the entries of its block: a block count
        # that is missing (the header does not count those) or too small.
        with self.subTest("slow calls in a block with no count"):
            self.assert_fails(SLOW.replace("night: census kind 98 id 7 n 500\n", ""),
                              "rule 1: slowcall 1 made 1 slow calls in sid#11 b8, which ran 0 times",
                              options=("--site", f"{R}=500:1..1"))
        with self.subTest("more slow calls than block entries"):
            self.assert_fails(SLOW.replace("kind 97 id 0 n 1", "kind 97 id 0 n 900"),
                              "rule 1: slowcall 0 made 900 slow calls in sid#11 b7, which ran 500 times",
                              options=("--site", f"{R}=500:0..1000", "--site", f"{R}=500:1..1"))
        with self.subTest("a slow-call line without a block"):
            line = f"night: mir slowcall 2 sid#11 {OTHER}"
            self.assert_fails(SLOW.replace(f"night: mir slowcall 2 sid#11 b9 {OTHER}", line),
                              f"rule 1: slow-call line without a block: {line}",
                              "rule 1: kind 97 id 2 n 4 has no static line", options=("--site", f"{R}=500:1..1") * 2)

    def test_rule_5_exchanged_counts_pass(self):
        # The recorded limit of --site: with equal EXEC the rule cannot say
        # which site is which. The third call needs the matching: the first
        # site fits both arguments and must leave the wider one to the second.
        three = SLOW.replace("kind 97 id 0 n 1", "kind 97 id 0 n 3")
        exchanged = SLOW.replace("kind 97 id 1 n 1", "kind 97 id 1 n 3")
        options = ("--site", f"{R}=500:1..1", "--site", f"{R}=500:3..3")
        self.assertEqual(check(three, *options)[0], 0)
        self.assertEqual(check(exchanged, *options)[0], 0)
        self.assertEqual(check(exchanged, "--site", f"{R}=500:1..3", "--site", f"{R}=500:1..1")[0], 0)

    def test_slow_usage(self):
        cases = (((), "at least one of --op, --slow, --site is required"),
                 (("--slow", "R=3"), "expected RECORD=MIN..MAX, found 'R=3'"),
                 (("--slow", "R=3..1"), "expected RECORD=MIN..MAX, found 'R=3..1'"),
                 (("--site", "R=1..2"), "expected RECORD=EXEC:MIN..MAX, found 'R=1..2'"),
                 # An executing site ran at least once.
                 (("--site", "R=0:0..0"), "expected RECORD=EXEC:MIN..MAX, found 'R=0:0..0'"),
                 # The last of two would win silently (census= lines are joined).
                 (("--op", "missing_op", "--count", "500", "--op", "publish_layout", "--count", "500"),
                  "--op and --count are given once"),
                 (("--op", "a", "--count", "1", "--count", "2"), "--op and --count are given once"))
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "census.txt"
            output.write_text(SLOW)
            for options, message in cases:
                with self.subTest(options=options):
                    # Not through `check`, which gives an empty option list the --op rule.
                    result = subprocess.run([sys.executable, CHECKER, *options, output],
                                            capture_output=True, text=True, check=False)
                    self.assertEqual((result.returncode, result.stdout), (2, ""))
                    self.assertIn(message, result.stderr.splitlines()[-1])

    def test_an_unreadable_output_is_usage(self):
        with tempfile.TemporaryDirectory() as tmp:
            for path in (Path(tmp) / "missing.txt", Path(tmp), Path(tmp) / "two\nlines.txt"):
                with self.subTest(path=path.name):
                    result = subprocess.run(
                        [sys.executable, CHECKER, "--op", "publish_layout", "--count", "500", path],
                        capture_output=True, text=True, check=False)
                    self.assertEqual((result.returncode, result.stdout), (2, ""))
                    self.assertEqual(len(result.stderr.splitlines()), 1, result.stderr)
                    self.assertTrue(result.stderr.startswith(f"census-check: cannot read {str(path)!r}: "), result.stderr)


@unittest.skipUnless(BUILD, "NIGHT_TEST_BUILD is not set (a built CMake build directory)")
class LiveCensusTests(unittest.TestCase):
    def census(self, program, *options):
        env = {**os.environ, "NIGHT_INPROC_STRICT": "1", "NIGHT_INPROCESS_OFF": "0",
               "NIGHT_OPTIONS": "--mir-exit-census --block-census"}
        run = subprocess.run(
            [Path(BUILD).resolve() / "bin/inproc-shell.sh", REPO / "tests/fixtures/census" / program],
            env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False, timeout=600)
        self.assertEqual(run.returncode, 0, run.stdout[-2000:])
        return check(run.stdout, *options)

    def test_a_constructor_that_never_exits(self):
        status, lines = self.census("ctor.js")
        self.assertEqual(status, 0, lines)
        self.assertRegex(lines[-1], r"^census: ok: [1-9]\d* exit sites, 0 taken \(0 allowed\); "
                                    r"1 blocks with publish_layout, entered 500 times$")
        self.assertEqual(self.census("ctor.js", "--op", "publish_layout", "--count", "499")[0], 1)

    def test_an_exit_that_is_taken(self):
        status, lines = self.census("exits.js", "--op", "publish_layout", "--count", "2000")
        self.assertEqual(status, 1, lines)
        failures = [l for l in lines if l.startswith("census: FAIL ")]
        self.assertEqual(len(failures), 1, lines)
        self.assertRegex(failures[0], r"^census: FAIL rule 2: exit \d+ sid#\d+ pc 40 taken 64 times$")

    def test_a_slow_call_site(self):
        # slow.js: one executing site of the record, in a block that ran 400
        # times, with 4 slow calls (the fixture's header has the derivation).
        record = "getprop.data censusSlowX"
        status, lines = self.census("slow.js", "--site", f"{record}=400:4..4")
        self.assertEqual(status, 0, lines)
        self.assertRegex(lines[-1], rf"^census: ok: [1-9]\d* exit sites, 0 taken \(0 allowed\); "
                                    rf"record {re.escape(record)}: 1 sites, 1 executing, 4 slow calls$")
        # The block's count and the site's count are both read.
        self.assertEqual(self.census("slow.js", "--site", f"{record}=401:4..4")[0], 1)
        self.assertEqual(self.census("slow.js", "--site", f"{record}=400:5..5")[0], 1)
        # Every slow-call line of the run names its block: the one failure.
        status, lines = self.census("slow.js", "--slow", "js.rt.no.such.record=0..0")
        self.assertEqual(status, 1, lines)
        self.assertEqual([l for l in lines if l.startswith("census: FAIL ")],
                         ["census: FAIL rule 4: no site has record js.rt.no.such.record"])


if __name__ == "__main__":
    unittest.main()
