"""compiler/build.rs takes the value tags from runtime/NightEngineVersion.h: the Rust constants
follow the header."""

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


if __name__ == "__main__":
    unittest.main()
