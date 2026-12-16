"""`scripts/freeze_sources.py`: the freeze names the set the staleness check reads.

The runner's half of the provenance check. `source_mtimes` answering `stale: false` is
worth nothing if the freeze that ran before it touched a narrower tree, so the case that
matters here is the one that failed in the field: a runtime `.c` edited *after* a freeze
must make the check red, and the freeze must cover it without being told the extension.

  python3 -m unittest scripts.test_freeze_sources -v
"""

import json
import os
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import identity  # noqa: E402
from scripts import freeze_sources  # noqa: E402

SCRIPT = os.path.join(ROOT, "scripts", "freeze_sources.py")


class TheFreezeCoversWhatTheCheckReads(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tree = self._tmp.name
        self.src = os.path.join(self.tree, "compiler", "crates", "driver", "src")
        os.makedirs(self.src)
        os.makedirs(os.path.join(self.tree, "compiler", "crates", "driver", "target"))
        for name in ("lib.rs", "runtime.c", "runtime.h", "notes.txt"):
            with open(os.path.join(self.src, name), "w") as f:
                f.write("// source\n")
        with open(os.path.join(self.tree, "compiler", "crates", "driver", "build.rs"), "w") as f:
            f.write("fn main() {}\n")
        with open(os.path.join(self.tree, "compiler", "Cargo.toml"), "w") as f:
            f.write("[workspace]\n")
        with open(os.path.join(self.tree, "compiler", "crates", "driver", "target", "x.c"),
                  "w") as f:
            f.write("// build output\n")
        self.binary = os.path.join(self.tree, "bustc")
        with open(self.binary, "wb") as f:
            f.write(b"\x7fELF not really\n")

    def tearDown(self):
        self._tmp.cleanup()

    def _run(self, *extra):
        return subprocess.run([sys.executable, SCRIPT, "--root", self.tree, "--json"] + list(extra),
                              capture_output=True, text=True)

    def test_the_freezes_set_is_the_checks_set(self):
        frozen = {os.path.relpath(p, self.tree) for p in identity.source_paths(self.tree)}
        self.assertIn("compiler/crates/driver/src/runtime.c", frozen,
                      "a `.c` compiled into the binary must be in the frozen set")
        self.assertIn("compiler/crates/driver/src/runtime.h", frozen)
        self.assertIn("compiler/crates/driver/build.rs", frozen)
        self.assertIn("compiler/Cargo.toml", frozen)
        self.assertNotIn("compiler/crates/driver/src/notes.txt", frozen,
                         "a file the compiler never compiles is not a source")
        self.assertFalse(any("target" in p for p in frozen),
                         "a file under `target/` is build output")

    def test_a_runtime_c_edited_after_the_freeze_fails_the_check(self):
        # The field failure: the freeze ran, then a runtime `.c` moved under the binary.
        at = time.time() - 3600
        freeze_sources.run(self.tree, at, apply=True)
        self.assertFalse(freeze_sources.run(self.tree, at, apply=False)["newer"])
        runtime = os.path.join(self.src, "runtime.c")
        stamp = time.time()
        os.utime(runtime, (stamp, stamp))
        record = freeze_sources.run(self.tree, at, apply=False)
        self.assertEqual(record["newer"], ["compiler/crates/driver/src/runtime.c"])
        self.assertTrue(identity.binary_identity(self.binary, self.tree)["stale"],
                        "the check the verdict reads must agree with the freeze")

    def test_the_command_freezes_and_exits_zero(self):
        done = self._run("--at", "2026-12-15T00:00:00Z")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        record = json.loads(done.stdout)
        self.assertTrue(record["ok"])
        self.assertEqual(record["newer"], [])
        self.assertEqual(record["touched"], record["sources"])
        self.assertEqual(record["at"], "2026-12-15T00:00:00Z")

    def test_the_command_reports_a_tree_that_disagrees_and_exits_one(self):
        freeze_sources.run(self.tree, freeze_sources.instant("2026-12-15T00:00:00Z"), apply=True)
        later = os.path.join(self.src, "lib.rs")
        stamp = time.time()
        os.utime(later, (stamp, stamp))
        done = self._run("--check", "--at", "2026-12-15T00:00:00Z")
        self.assertEqual(done.returncode, 1, "a source newer than the instant exited 0")
        record = json.loads(done.stdout)
        self.assertFalse(record["ok"])
        self.assertEqual(record["newer"], ["compiler/crates/driver/src/lib.rs"])

    def test_a_bad_instant_is_an_error_not_a_freeze(self):
        done = self._run("--at", "yesterday")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("error", done.stdout + done.stderr)


if __name__ == "__main__":
    unittest.main()
