"""The mono-window split is a published block, so it is checked like one.

`experiments/mono-window/split.json` is re-derived here from the committed cells,
the front-end map and the store's own row, and the block the README prints is
re-rendered from it. A number that moves in a cell without moving in the artifact
fails, and a number that moves in the artifact without moving in the README
fails: the block is checked against the artifact it is rendered from, and the
artifact against the measurement files under it.

Two things are pinned separately because the split depends on them and neither is
visible in `split.json`:

* the tier fixture's own default rendering (`generic=True`) is byte-stable, so
  the arms are measured on the crate every other experiment quotes;
* the three arms of one rung are the same crate — same line count, same leaf
  count, same items — which is what makes the subtraction a difference of two
  measurements instead of a comparison of two different crates.

Run with the other self-checks: ./busty selftest
"""

import argparse
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "mono-window")
TIERS = (250000, 500000, 1000000)
sys.path.insert(0, ROOT)

# The fixture as published: its 10,000-line render, and its 250,000-line render —
# the second is the tree the front-end map measured (tree digest `a44cd17a…`), so
# a move here means these arms stopped being arms of the crate the map quotes.
FIXTURE_10K = "62934b84eec8"
FIXTURE_250K = "addcff03c390f1d6417843169eccfc6367b2eb9e7efe6ba699f00fe1217e4be7"


def _module():
    spec = importlib.util.spec_from_file_location(
        "mono_split", os.path.join(EXP, "scripts", "split.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _committed():
    with open(os.path.join(EXP, "split.json")) as f:
        return json.load(f)


def _readme():
    with open(os.path.join(EXP, "README.md")) as f:
        return f.read()


class MonoSplitTest(unittest.TestCase):
    def test_split_rederives_from_the_committed_cells(self):
        self.assertEqual(_module().build(), _committed())

    def test_every_published_number_is_rendered_from_the_artifact(self):
        mod = _module()
        text = _readme()
        start, end = text.find(mod.BEGIN), text.find(mod.END)
        self.assertGreaterEqual(start, 0, "the README has no mono-window block")
        self.assertGreaterEqual(end, 0, "the README has no mono-window block")
        have = text[start:end + len(mod.END)] + "\n"
        self.assertEqual(have, mod.block(_committed()))

    def test_a_moved_arm_window_changes_the_split(self):
        """A window that moves in a tier file must move the split and the block."""
        mod = _module()
        with open(os.path.join(EXP, "cells-tier-1000000.json")) as f:
            cells = json.load(f)
        moved = False
        for rep in cells["arms"]["tiny"]["reps"]:
            rep["ledger"]["window_kb"] += 50000
            moved = True
        self.assertTrue(moved, "the 1M tiny arm has no reps to move")
        with tempfile.TemporaryDirectory() as tmp:
            for name in ("cells-12k.json", "cells-types.json", "cells-types5.json"):
                shutil.copy(os.path.join(EXP, name), tmp)
            for tier in TIERS:
                src = os.path.join(EXP, "cells-tier-%d.json" % tier)
                if tier == 1000000:
                    with open(os.path.join(tmp, "cells-tier-%d.json" % tier), "w") as f:
                        json.dump(cells, f)
                else:
                    shutil.copy(src, tmp)
            mod.EXP = tmp
            changed = mod.build()
        self.assertNotEqual(changed["tiers"]["1000000"]["set_mb"],
                            _committed()["tiers"]["1000000"]["set_mb"])
        self.assertNotEqual(mod.block(changed), mod.block(_committed()))

    def test_one_edited_published_number_fails_the_check(self):
        """--check must fail on a README number that the artifact does not produce."""
        with tempfile.TemporaryDirectory() as tmp:
            shutil.copy(os.path.join(EXP, "split.json"), tmp)
            text = _readme()
            mod = _module()
            self.assertIn(mod.END, text)
            edited = text.replace("| 451.09 | 45.40% |", "| 415.09 | 45.40% |", 1)
            self.assertNotEqual(edited, text, "the floor row changed shape; fix the test")
            with open(os.path.join(tmp, "README.md"), "w") as f:
                f.write(edited)
            run = subprocess.run(
                [sys.executable, os.path.join(EXP, "scripts", "split.py"),
                 "--out", tmp, "--check"], capture_output=True, text=True)
            self.assertEqual(run.returncode, 2, run.stdout + run.stderr)

    def test_an_edited_artifact_fails_the_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            split = _committed()
            split["tiers"]["1000000"]["clones_mb"] = 999.0
            with open(os.path.join(tmp, "split.json"), "w") as f:
                json.dump(split, f)
            with open(os.path.join(tmp, "README.md"), "w") as f:
                f.write(_readme())
            run = subprocess.run(
                [sys.executable, os.path.join(EXP, "scripts", "split.py"),
                 "--out", tmp, "--check"], capture_output=True, text=True)
            self.assertEqual(run.returncode, 2, run.stdout + run.stderr)

    def test_a_missing_tier_artifact_is_an_error_not_a_skip(self):
        mod = _module()
        with self.assertRaises(SystemExit):
            with tempfile.TemporaryDirectory() as tmp:
                for name in ("cells-12k.json", "cells-types.json", "cells-types5.json"):
                    shutil.copy(os.path.join(EXP, name), tmp)
                shutil.copy(os.path.join(EXP, "cells-tier-250000.json"), tmp)
                shutil.copy(os.path.join(EXP, "cells-tier-500000.json"), tmp)
                mod.EXP = tmp
                mod.build()

    def test_the_three_arms_are_the_same_crate(self):
        """Same lines, same leaves, same items — or the subtraction is a category error."""
        from harness.core import fixture
        with tempfile.TemporaryDirectory() as tmp:
            sizes = {}
            for name, generic in (("generic", True), ("tiny", "tiny"), ("nongen", False)):
                got = fixture.generate(ROOT, None, lines=10000,
                                       dest_dir=os.path.join(tmp, name), generic=generic)
                sizes[name] = (got["lines"], got["leaves"], got["items"], got["sha256"])
            self.assertEqual(len({v[:3] for v in sizes.values()}), 1,
                             "the arms are not the same crate: %s" % (sizes,))

    def test_the_fixture_default_path_is_unchanged(self):
        from harness.core import fixture
        with tempfile.TemporaryDirectory() as tmp:
            got = fixture.generate(ROOT, None, lines=10000, dest_dir=os.path.join(tmp, "t"))
        self.assertEqual(got["lines"], 10000)
        self.assertTrue(got["sha256"].startswith(FIXTURE_10K),
                        "the fixture's published rendering moved: %s" % got["sha256"])

    def test_the_tier_the_map_measured_is_the_tier_this_directory_measured(self):
        """The 250k render must still be the tree `experiments/frontend-1m` measured."""
        from harness.core import fixture
        with tempfile.TemporaryDirectory() as tmp:
            got = fixture.generate(ROOT, None, lines=250000, dest_dir=os.path.join(tmp, "t"))
        self.assertEqual(got["sha256"], FIXTURE_250K)


if __name__ == "__main__":
    unittest.main()
