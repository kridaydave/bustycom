"""`harness.core.identity`: which binary a number is about, and whether the tree moved.

A file's mtime is the only thing that says a build covered the tree it is being read as,
and `cargo` will hand back a binary whose crates were rebuilt from fingerprints rather
than from this checkout. The unit is the record, so the cases here are a real directory
of dummy sources and a real file with a chosen mtime -- no compiler involved.

  python3 -m unittest harness.tests.test_identity -v
"""

import os
import sys
import tempfile
import time
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness.core import identity  # noqa: E402


class TheBinaryIsNamedAndDated(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tree = self._tmp.name
        os.makedirs(os.path.join(self.tree, "compiler", "crates", "crate-a", "src"))
        os.makedirs(os.path.join(self.tree, "compiler", "crates", "crate-b", "target"))
        self.source = os.path.join(self.tree, "compiler", "crates", "crate-a", "src", "lib.rs")
        with open(self.source, "w") as f:
            f.write("fn main() {}\n")
        self.manifest = os.path.join(self.tree, "compiler", "Cargo.toml")
        with open(self.manifest, "w") as f:
            f.write("[workspace]\n")
        self.binary = os.path.join(self.tree, "bustc")
        with open(self.binary, "wb") as f:
            f.write(b"\x7fELF not really\n")

    def tearDown(self):
        self._tmp.cleanup()

    def _age(self, path, seconds):
        stamp = time.time() - seconds
        os.utime(path, (stamp, stamp))

    def test_a_binary_newer_than_every_source_is_not_stale(self):
        self._age(self.source, 600)
        self._age(self.manifest, 600)
        self._age(self.binary, 60)
        rec = identity.binary_identity(self.binary, self.tree)
        self.assertFalse(rec["stale"])
        self.assertEqual(rec["path"], "bustc",
                         "a path inside the tree is recorded relative to it")
        self.assertIsNotNone(rec["written"])
        self.assertIsNotNone(rec["newest_source"])

    def test_a_source_newer_than_the_binary_makes_it_stale(self):
        self._age(self.binary, 600)
        self._age(self.source, 60)
        rec = identity.binary_identity(self.binary, self.tree)
        self.assertTrue(rec["stale"], "a source newer than the binary was not noticed")

    def test_a_manifest_counts_as_a_source(self):
        self._age(self.source, 600)
        self._age(self.binary, 300)
        self._age(self.manifest, 60)
        self.assertTrue(identity.binary_identity(self.binary, self.tree)["stale"])

    def test_a_crate_target_directory_is_not_a_source(self):
        buried = os.path.join(self.tree, "compiler", "crates", "crate-b", "target", "x.rs")
        with open(buried, "w") as f:
            f.write("// build output\n")
        self._age(self.source, 600)
        self._age(self.manifest, 600)
        self._age(self.binary, 300)
        self._age(buried, 60)
        self.assertFalse(identity.binary_identity(self.binary, self.tree)["stale"],
                         "a file under `target/` is build output, not a source")

    def test_a_runtime_c_file_newer_than_the_binary_makes_it_stale(self):
        runtime = os.path.join(self.tree, "compiler", "crates", "crate-a", "src", "runtime.c")
        with open(runtime, "w") as f:
            f.write("void busty_runtime(void) {}\n")
        self._age(self.source, 900)
        self._age(self.manifest, 900)
        self._age(self.binary, 600)
        self._age(runtime, 60)
        self.assertTrue(identity.binary_identity(self.binary, self.tree)["stale"],
                        "a `.c` compiled into the binary is a source the freeze must see")

    def test_a_runtime_header_newer_than_the_binary_makes_it_stale(self):
        header = os.path.join(self.tree, "compiler", "crates", "crate-a", "src", "runtime.h")
        with open(header, "w") as f:
            f.write("void busty_runtime(void);\n")
        self._age(self.source, 900)
        self._age(self.manifest, 900)
        self._age(self.binary, 600)
        self._age(header, 60)
        self.assertTrue(identity.binary_identity(self.binary, self.tree)["stale"],
                        "a `.h` a runtime `.c` includes is a source too")

    def test_a_build_script_counts_as_a_source(self):
        # `build.rs` needs no extension of its own: it already ends in `.rs`, and the two
        # in this repository (`busty-driver`, `busty-macro-host`) are read by that arm.
        # The case is here so the claim is a test rather than a reading of the walk.
        build = os.path.join(self.tree, "compiler", "crates", "crate-a", "build.rs")
        with open(build, "w") as f:
            f.write("fn main() {}\n")
        self._age(self.source, 900)
        self._age(self.manifest, 900)
        self._age(self.binary, 600)
        self._age(build, 60)
        self.assertTrue(identity.binary_identity(self.binary, self.tree)["stale"])

    def test_a_missing_binary_is_null_not_a_record(self):
        self.assertIsNone(identity.binary_identity(os.path.join(self.tree, "absent"), self.tree))


if __name__ == "__main__":
    unittest.main()
