"""tools/diff-facts.py --fail-on-diff: a facts comparison that can fail.

tests/fixtures/diff-facts/ctor.dump is the --dump-facts output of
tests/fixtures/census/ctor.js at 0172c25; ctor-one-row.dump is it with one
row changed (`ctor_nslots 11 = 3`); empty.dump has no bytes.
"""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
TOOL = REPO / "tools/diff-facts.py"
FIXTURES = REPO / "tests/fixtures/diff-facts"
CTOR, ONE_ROW, EMPTY = (FIXTURES / n for n in ("ctor.dump", "ctor-one-row.dump", "empty.dump"))


def diff(old, new, *options):
    result = subprocess.run([sys.executable, TOOL, old, new, *options],
                            capture_output=True, text=True, check=False)
    return result.returncode, [l for l in result.stdout.splitlines() if l.startswith("diff-facts: ")], result.stderr


class DiffFactsTests(unittest.TestCase):
    def edited(self, edit):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        path = Path(directory.name) / "edited.dump"
        path.write_text(edit(CTOR.read_text()))
        return path

    def test_identical_dumps_pass(self):
        self.assertEqual(diff(CTOR, CTOR, "--fail-on-diff")[:2],
                         (0, ["diff-facts: ok: 16 tables, 19 rows agree"]))

    def test_one_differing_row_fails(self):
        for old, new in ((CTOR, ONE_ROW), (ONE_ROW, CTOR)):
            with self.subTest(old=old.name):
                self.assertEqual(diff(old, new, "--fail-on-diff")[:2],
                                 (1, ["diff-facts: FAIL: ctor_nslots: only-old 0, only-new 0, conflict 1"]))

    def test_a_row_or_a_table_on_one_side_fails(self):
        without_row = self.edited(lambda t: t.replace("arg_types 11:1 = 0x1\n", ""))
        without_table = self.edited(lambda t: t.replace("ctor_publish 11 = 11\n", ""))
        self.assertEqual(diff(CTOR, without_row, "--fail-on-diff")[:2],
                         (1, ["diff-facts: FAIL: arg_types: only-old 1, only-new 0, conflict 0"]))
        self.assertEqual(diff(without_row, CTOR, "--fail-on-diff")[:2],
                         (1, ["diff-facts: FAIL: arg_types: only-old 0, only-new 1, conflict 0"]))
        self.assertEqual(diff(without_table, CTOR, "--fail-on-diff")[:2],
                         (1, ["diff-facts: FAIL: ctor_publish: only-old 0, only-new 1, conflict 0"]))

    def test_an_input_without_rows_fails(self):
        header_only = self.edited(lambda t: "".join(l + "\n" for l in t.splitlines()[:3]))
        for name, path in (("empty.dump", EMPTY), ("edited.dump", header_only)):
            with self.subTest(input=name):
                for old, new in ((path, CTOR), (CTOR, path), (path, path)):
                    status, lines, _ = diff(old, new, "--fail-on-diff")
                    self.assertEqual(status, 1, lines)
                    self.assertIn(f"diff-facts: FAIL: {path} has no fact rows", lines)

    def test_a_row_given_twice_fails(self):
        # The same value twice, and two values (the tool keeps the last, so
        # without this the second pair would compare equal).
        same = self.edited(lambda t: t + "ctor_nslots 11 = 2\n")
        other = self.edited(lambda t: t.replace("ctor_nslots 11 = 2\n", "ctor_nslots 11 = 3\nctor_nslots 11 = 2\n"))
        for path in (same, other):
            for old, new in ((path, CTOR), (CTOR, path)):
                self.assertEqual(diff(old, new, "--fail-on-diff")[:2],
                                 (1, [f"diff-facts: FAIL: {path} gives ctor_nslots 11 twice"]))
        self.assertEqual(diff(CTOR, other)[:2], (0, []))

    def test_a_line_that_is_not_a_fact_row_fails(self):
        # likelier/dump.rs writes `table key = value` rows (and `#` lines):
        # a diagnostic or a row without a key is no fact, even when both
        # inputs have it. The row splits at its first ` = `, so `= = 1` has
        # no key either.
        for line in ("night: tier disabled", "ctor_stamp ", "ctor_stamp  = 1", "ctor_stamp = 1",
                     "ctor_stamp = = 1"):
            for name, text in (("alone", line + "\n"), ("in a dump", CTOR.read_text() + line + "\n")):
                with self.subTest(line=line, input=name):
                    path = self.edited(lambda t: text)
                    status, lines, _ = diff(path, path, "--fail-on-diff")
                    self.assertEqual(status, 1, lines)
                    self.assertIn(f"diff-facts: FAIL: {path}:{text.count(chr(10))}: not a `table key = value` row: "
                                  f"{line!r}", lines)
                    self.assertFalse([l for l in lines if l.startswith("diff-facts: ok")], lines)
            # Either input is read: the line on one side only.
            path = self.edited(lambda t: t + line + "\n")
            for old, new in ((path, CTOR), (CTOR, path)):
                with self.subTest(line=line, old=old.name):
                    status, lines, _ = diff(old, new, "--fail-on-diff")
                    self.assertEqual(status, 1, lines)
                    self.assertIn(f"diff-facts: FAIL: {path}:{len(CTOR.read_text().splitlines()) + 1}: "
                                  f"not a `table key = value` row: {line!r}", lines)
        # Without the mode it is still only a report, which reads the line as
        # before: table `night:`, key `tier disabled`.
        path = self.edited(lambda t: "night: tier disabled\n")
        self.assertEqual(diff(path, path)[:2], (0, []))
        report = subprocess.run([sys.executable, TOOL, path, path], capture_output=True, text=True, check=False)
        self.assertRegex(report.stdout, r"(?m)^night: +0 +0 +1 +0$")

    def test_filters_are_rejected_in_the_mode(self):
        for option in (("--table", "ctor_nslots"), ("--script", "11"), ("--table", ""), ("--script", "")):
            with self.subTest(option=option):
                status, _, stderr = diff(CTOR, CTOR, "--fail-on-diff", *option)
                self.assertEqual(status, 2)
                self.assertIn("--fail-on-diff compares every table and script", stderr)

    def test_without_the_mode_a_difference_still_only_reports(self):
        self.assertEqual(diff(CTOR, ONE_ROW)[:2], (0, []))
        self.assertEqual(diff(CTOR, ONE_ROW, "--table", "ctor_nslots")[:2], (0, []))


if __name__ == "__main__":
    unittest.main()
