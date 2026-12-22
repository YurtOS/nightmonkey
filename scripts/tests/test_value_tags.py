"""compiler/build.rs takes the value tags from runtime/NightEngineVersion.h: the Rust constants
follow the header, and a form of its block that build.rs does not read fails the build, since
the C++ preprocessor may still accept it."""

import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
HEADER = ROOT / "runtime/NightEngineVersion.h"
FEATURES = {147: [147], 159: [159], 160: [159, 160], 161: [159, 160, 161]}


class ValueTags(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        cls.tmp = pathlib.Path(tmp.name)
        (cls.tmp / "compiler").mkdir()
        shutil.copytree(ROOT / "runtime", cls.tmp / "runtime")
        cls.rustc(ROOT / "compiler/build.rs", "build")
        (cls.tmp / "main.rs").write_text(
            f'#[path = "{ROOT}/compiler/src/wasm/value_tags.rs"]\nmod value_tags;\n'
            "fn main() { println!(\"{:X}\", value_tags::TAG_BOOLEAN); }\n")

    @classmethod
    def rustc(cls, source, name, *args):
        subprocess.run(["rustc", "--edition=2021", "-Adead_code", *args, "-o", cls.tmp / name, source],
                       check=True, env={**os.environ, "OUT_DIR": str(cls.tmp)})

    def build(self, header, engine=161):
        """Runs build.rs on `header`."""
        (self.tmp / "runtime/NightEngineVersion.h").write_text(header)
        (self.tmp / "value_tags.rs").unlink(missing_ok=True)
        env = {k: v for k, v in os.environ.items() if not k.startswith("CARGO_FEATURE_")}
        env.update({f"CARGO_FEATURE_FF{v}": "1" for v in FEATURES[engine]},
                   OUT_DIR=str(self.tmp), CARGO_MANIFEST_DIR=str(self.tmp / "compiler"))
        return subprocess.run([self.tmp / "build"], env=env, capture_output=True, text=True)

    def boolean(self, header, engine):
        """TAG_BOOLEAN of the compiler built with `header`."""
        self.assertEqual(self.build(header, engine).returncode, 0)
        self.rustc(self.tmp / "main.rs", "main",
                   *(a for v in FEATURES[engine] for a in ("--cfg", f'feature="ff{v}"')))
        return subprocess.run([self.tmp / "main"], check=True, capture_output=True, text=True).stdout.strip()

    def test_rust_follows_the_header(self):
        header = HEADER.read_text()
        for engine, tag in [(147, "FFFFFF82"), (159, "FFFFFF82"), (160, "FFFFFF88"), (161, "FFFFFF88")]:
            with self.subTest(engine=engine):
                self.assertEqual(self.boolean(header, engine), tag)
        changed, n = re.subn(r"(BOOLEAN\b[^\n]*)0xFFFFFF88", r"\g<1>0xFFFFFF87", header)
        self.assertEqual(n, 1)
        self.assertEqual(self.boolean(changed, 161), "FFFFFF87")

    def test_the_newest_set_that_applies(self):
        """A set for 161 is 161's alone."""
        header = HEADER.read_text()
        first = "#if NIGHT_ENGINE_FF >= 160\n"
        old = header[header.index(first) + len(first):header.index("#elif")]
        new = old.replace("BOOLEAN, 0xFFFFFF88", "BOOLEAN, 0xFFFFFF87")
        self.assertNotEqual(old, new)
        header = header.replace(first, f"#if NIGHT_ENGINE_FF >= 161\n{new}#elif NIGHT_ENGINE_FF >= 160\n")
        self.assertEqual(self.boolean(header, 161), "FFFFFF87")
        self.assertEqual(self.boolean(header, 160), "FFFFFF88")

    def test_an_unread_form_fails_the_build(self):
        header = HEADER.read_text()
        first = "#if NIGHT_ENGINE_FF >= 160\n"
        define = re.search(r"#define NIGHT_VALUE_TAGS\(_\) *\\\n", header).group()
        one_set = define + "  _(INT32, 0xFFFFFF81)\n"
        row = re.search(r"  _\(NULL, 0xFFFFFF84\) *\\\n", header).group()
        last = "  _(GCTHING_MIN, 0xFFFFFF8B)\n"
        use = "NIGHT_VALUE_TAGS(NIGHT_CHECK_TAG)\n"
        block = header[header.index(first):header.index(use) + len(use)]
        only_old = "#if NIGHT_ENGINE_FF < 161\n#else\n"
        override = "#undef NIGHT_VALUE_TAGS\n#define NIGHT_VALUE_TAGS NIGHT_TAGS_162\n"
        for name, old, new in [
            ("two spaces after #if", first, first.replace("#if ", "#if  ")),
            ("no space after >=", first, "#if NIGHT_ENGINE_FF >=160\n"),
            ("space after #", first, "# if NIGHT_ENGINE_FF >= 160\n"),
            ("leading zero, newer", first, "#if NIGHT_ENGINE_FF >= 0162\n"),
            ("leading zero, same digits", first, "#if NIGHT_ENGINE_FF >= 0160\n"),
            ("sign", first, "#if NIGHT_ENGINE_FF >= +160\n"),
            ("== before the block", first, f"#if NIGHT_ENGINE_FF == 162\n{one_set}#elif NIGHT_ENGINE_FF >= 160\n"),
            ("== in the block", "#elif NIGHT_ENGINE_FF >= 159\n", "#elif NIGHT_ENGINE_FF == 159\n"),
            ("compound condition", first, "#if NIGHT_ENGINE_FF >= 160 && 1\n"),
            ("#else", "#elif NIGHT_ENGINE_FF >= 147\n", "#else\n"),
            ("not newest first", "#elif NIGHT_ENGINE_FF >= 159\n", "#elif NIGHT_ENGINE_FF >= 161\n"),
            ("a set after the block", use, one_set + use),
            ("an alias after the block", use, override + use),
            ("an alias, spaced", use, override.replace("#", "#  ") + use),
            ("an alias in place of the use", use, override + "NIGHT_TAGS_162(NIGHT_CHECK_TAG)\n"),
            ("no use", use, ""),
            ("the block under a condition", block, f"{only_old}{block}#endif\n"),
            ("the block under a spaced condition", block, f"#  if NIGHT_ENGINE_FF < 161\n{block}#  endif\n"),
            ("the block under a condition, no include guard", "#ifndef runtime_NightEngineVersion_h\n",
             "#if NIGHT_ENGINE_FF < 161\n"),
            ("the use under a condition", use, f"{only_old}{use}#endif\n"),
            ("the block in a comment", block, f"/*\n{block}*/\n"),
            ("the use in a comment", use, f"/*\n{use}*/\n"),
            ("the use in a continued comment", use, "// \\\n" + use),
            ("two rows on a line, set not selected", "  _(BOOLEAN, 0xFFFFFF82) ",
             "  _(BOOLEAN,0xFFFFFF82) _(MAGIC, 0xFFFFFF85) "),
            ("a sign in a tag, set not selected", "  _(BOOLEAN, 0xFFFFFF82) ", "  _(BOOLEAN, 0x+FFFFF82) "),
            ("row indentation", row, " " + row),
            ("row tag", row, row.replace("0xFFFFFF84", "0x84")),
            ("empty set", define, "#define NIGHT_VALUE_TAGS(_)\n"),
            ("missing backslash", row, row.replace("\\", " ")),
            ("backslash after the last row", last, last.replace("\n", " \\\n")),
        ]:
            with self.subTest(name):
                self.assertIn(old, header)
                result = self.build(header.replace(old, new, 1))
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("NIGHT_VALUE_TAGS: ", result.stderr)


if __name__ == "__main__":
    unittest.main()
