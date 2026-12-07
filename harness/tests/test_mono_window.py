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
FIXTURE_1M = "df8d63750033eb37c9a67862e40c39e920600321e984e186d0589ba83d9e4669"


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
        """The whole page, not a section of it: a carve-out is how a number drifts."""
        mod = _module()
        self.assertEqual(_readme(), mod.page(_committed()))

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
            changed = mod.build(tmp)
        self.assertNotEqual(changed["tiers"]["1000000"]["set_mb"],
                            _committed()["tiers"]["1000000"]["set_mb"])
        self.assertNotEqual(mod.page(changed), mod.page(_committed()))

    def test_a_cleaned_up_cells_dir_is_not_left_on_the_module(self):
        """D-30: a cells dir passed to one build must not outlive that build.

        Four tests here build against a temporary copy of the cells. While the
        cells root was a module constant (`EXP`) those builds left it pointing at
        a directory `tempfile` had just deleted, so the next build on that module
        resolved its lookup against a path the earlier test had removed and died
        with `cannot read .../cells-tier-1000000.json`. The suite only saw it once
        the order put a second build after one of those cleanups. The cells dir is
        now an argument, so the module carries no lifetime at all: the temp build
        must move the split, and a default build after the cleanup must still read
        the committed artifacts.
        """
        mod = _module()
        committed = _committed()
        with tempfile.TemporaryDirectory() as cells:
            self._fresh(cells)
            with open(os.path.join(cells, "cells-tier-1000000.json")) as f:
                data = json.load(f)
            for rep in data["arms"]["tiny"]["reps"]:
                rep["ledger"]["window_kb"] += 50000
            with open(os.path.join(cells, "cells-tier-1000000.json"), "w") as f:
                json.dump(data, f)
            changed = mod.build(cells)
        self.assertNotEqual(changed["tiers"]["1000000"]["set_mb"],
                            committed["tiers"]["1000000"]["set_mb"],
                            "the temp cells dir did not move the split, so this proves nothing")
        self.assertEqual(mod.build(), committed,
                         "a build after the temp dir was removed read the cells from the "
                         "directory the last test deleted")

    def test_one_edited_published_number_fails_the_check(self):
        """--check must fail on any page number the artifact does not produce.

        Two edits, because the first defect here was a carve-out: a number in the
        table and the same number in the opening paragraph must both fail.
        """
        mod = _module()
        for old, new in (("| 451.09 | 45.40% |", "| 415.09 | 45.40% |"),
                         ("**994.43 MB**", "**994.93 MB**")):
            with tempfile.TemporaryDirectory() as tmp:
                shutil.copy(os.path.join(EXP, "split.json"), tmp)
                text = _readme()
                edited = text.replace(old, new, 1)
                self.assertNotEqual(edited, text, "the page changed shape: %r" % old)
                with open(os.path.join(tmp, "README.md"), "w") as f:
                    f.write(edited)
                run = subprocess.run(
                    [sys.executable, os.path.join(EXP, "scripts", "split.py"),
                     "--out", tmp, "--cells", EXP, "--check"], capture_output=True, text=True)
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
                 "--out", tmp, "--cells", EXP, "--check"], capture_output=True, text=True)
            self.assertEqual(run.returncode, 2, run.stdout + run.stderr)

    def test_a_missing_tier_artifact_is_an_error_not_a_skip(self):
        mod = _module()
        with self.assertRaises(SystemExit):
            with tempfile.TemporaryDirectory() as tmp:
                for name in ("cells-12k.json", "cells-types.json", "cells-types5.json"):
                    shutil.copy(os.path.join(EXP, name), tmp)
                shutil.copy(os.path.join(EXP, "cells-tier-250000.json"), tmp)
                shutil.copy(os.path.join(EXP, "cells-tier-500000.json"), tmp)
                mod.build(tmp)

    def _fresh(self, tmp, move_kb=0):
        for name in ("cells-12k.json", "cells-types.json", "cells-types5.json"):
            shutil.copy(os.path.join(EXP, name), tmp)
        for tier in TIERS:
            with open(os.path.join(EXP, "cells-tier-%d.json" % tier)) as f:
                data = json.load(f)
            if tier == 250000 and move_kb:
                for rep in data["arms"]["tiny"]["reps"]:
                    rep["ledger"]["window_kb"] += move_kb
            with open(os.path.join(tmp, "cells-tier-%d.json" % tier), "w") as f:
                json.dump(data, f)

    def test_the_fresh_check_passes_a_faithful_run_and_fails_a_moved_window(self):
        """`reproduce.sh` compares the fresh run at the noise the host can hold.

        A gate that only ever fails is as useless as one that never does: the
        faithful copy must pass, and a window moved by more than its rep spread
        must fail.
        """
        for move_kb, want in ((0, 0), (40000, 2)):
            with tempfile.TemporaryDirectory() as cells:
                self._fresh(cells, move_kb)
                run = subprocess.run(
                    [sys.executable, os.path.join(EXP, "scripts", "split.py"),
                     "--cells", cells, "--agrees",
                     os.path.join(EXP, "split.json"), "--rungs", "250000,500000"],
                    capture_output=True, text=True)
                self.assertEqual(run.returncode, want, run.stdout[-800:] + run.stderr[-800:])

    def test_a_flipped_claimability_changes_the_page(self):
        """can_claim_differences is a reading: flipping one must move the page."""
        mod = _module()
        with tempfile.TemporaryDirectory() as cells:
            self._fresh(cells)
            with open(os.path.join(cells, "cells-tier-250000.json")) as f:
                data = json.load(f)
            data["arms"]["tiny"]["runtime_noise"]["claimable"] = True
            with open(os.path.join(cells, "cells-tier-250000.json"), "w") as f:
                json.dump(data, f)
            changed = mod.build(cells)
        self.assertNotEqual(mod.page(changed), mod.page(_committed()))

    def test_the_cell_counts_in_the_page_are_derived(self):
        """The artifacts table's counts come from the cells, not from a literal."""
        mod = _module()
        with tempfile.TemporaryDirectory() as cells:
            self._fresh(cells)
            with open(os.path.join(cells, "cells-types.json")) as f:
                data = json.load(f)
            data["cells"].append(dict(data["cells"][0], label=data["cells"][0]["label"] + "-copy"))
            with open(os.path.join(cells, "cells-types.json"), "w") as f:
                json.dump(data, f)
            changed = mod.build(cells)
        index = {e["file"]: e["what"] for e in changed["artifact_index"]}
        self.assertIn("7 cells", index["cells-types.json"])
        self.assertIn("6 cells", {e["file"]: e["what"] for e in _committed()["artifact_index"]}
                      ["cells-types.json"])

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
        """The 250k and 1M renders must still be the trees `experiments/frontend-1m` measured.

        The 1M one matters because the 1M `generic` window in `split.json` is
        carried from that directory: if the generator moved the 1M tree, the
        carried window would describe a crate this directory never measured.
        """
        from harness.core import fixture
        with tempfile.TemporaryDirectory() as tmp:
            for lines, want in ((250000, FIXTURE_250K), (1000000, FIXTURE_1M)):
                got = fixture.generate(ROOT, None, lines=lines,
                                       dest_dir=os.path.join(tmp, str(lines)))
                self.assertEqual(got["sha256"], want, "the %d render moved" % lines)

    def test_a_twin_combination_that_is_not_rendered_is_a_refusal(self):
        from harness.core import fixture
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(SystemExit):
                fixture.generate(ROOT, None, lines=1000,
                                 dest_dir=os.path.join(tmp, "t"),
                                 loans=False, generic="tiny")


if __name__ == "__main__":
    unittest.main()
