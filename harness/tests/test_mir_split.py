"""The MIR split is a published block, so it is checked like one.

`experiments/mir-split/split.json` is re-derived here from the committed cells
and flags files, and the block the README prints is re-rendered from it. A
number that moves in the cells without moving in the artifact fails, and a
number that moves in the artifact without moving in the README fails: the block
is checked against the artifact it is rendered from, and the artifact against
the measurement files under it.

Run with the other self-checks: ./busty selftest
"""

import argparse
import importlib.util
import json
import os
import shutil
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "mir-split")
RUNGS = ("100k", "250k", "500k")
CELLS = {rung: os.path.join(EXP, "cells-%s.json" % rung) for rung in RUNGS}
FLAGS = os.path.join(EXP, "flags.json")
TIER = os.path.join(EXP, "cells-tier-250k.json")


def _module():
    spec = importlib.util.spec_from_file_location(
        "mir_split", os.path.join(EXP, "scripts", "split.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _build(rungs=None, flags=FLAGS, tier=TIER):
    mod = _module()
    rungs = rungs or ["%s=%s" % (r, CELLS[r]) for r in RUNGS]
    args = argparse.Namespace(rung=rungs, flags=flags, tier_cells=tier, out=EXP, check=False)
    return mod.build(args)


def _committed():
    with open(os.path.join(EXP, "split.json")) as f:
        return json.load(f)


class MirSplitTest(unittest.TestCase):
    def test_split_rederives_from_the_committed_cells(self):
        self.assertEqual(_build(), _committed())

    def test_a_moved_window_changes_the_split(self):
        with open(CELLS["250k"]) as f:
            cells = json.load(f)
        moved = False
        for cell in cells["cells"]:
            if (cell["shape"] == "loan" and cell["items"] == 26000
                    and cell.get("body") == "heavy"):
                for rep in cell["reps"]:
                    rep["window"]["window_kb"] += 20000
                    rep["window"]["close_kb"] += 20000
                moved = True
        self.assertTrue(moved, "no 26000-body heavy loan cell to move")
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(cells, f)
            path = f.name
        try:
            changed = _build(rungs=["100k=%s" % CELLS["100k"], "250k=%s" % path,
                                    "500k=%s" % CELLS["500k"]])
        finally:
            os.unlink(path)
        self.assertNotEqual(changed, _committed())
        # the moved cell is the anchoring loan arm, so the total and the borrow
        # half must move with it while the by-value half stays put
        self.assertNotEqual(changed["split"]["total_mb"], _committed()["split"]["total_mb"])
        self.assertEqual(changed["split"]["bodies_mb"], _committed()["split"]["bodies_mb"])

    def test_every_readme_block_is_rendered_from_the_artifact(self):
        mod = _module()
        committed = _committed()
        with open(os.path.join(EXP, "README.md")) as f:
            want = mod.block(f.read())
        self.assertIsNotNone(want, "README has no rendered block")
        self.assertEqual(want, mod.render(committed))

    def test_one_edited_published_number_fails_the_check(self):
        # the check is only a gate if an edit inside the block makes the block
        # the check compares differ from the one the artifact renders
        mod = _module()
        committed = _committed()
        with open(os.path.join(EXP, "README.md")) as f:
            text = f.read()
        block = mod.block(text)
        self.assertIsNotNone(block)
        printed = "%s" % committed["tier_probe"]["window_loan_mb"]
        self.assertIn(printed, block, "the block does not print the tier window")
        edited = text.replace(printed, "999.9", 1)
        self.assertNotEqual(edited, text)
        self.assertNotEqual(mod.block(edited), mod.render(committed))
        # and running the check itself against the edited document exits 2
        with tempfile.TemporaryDirectory() as tmp:
            with open(os.path.join(tmp, "README.md"), "w") as f:
                f.write(edited)
            argv = []
            for r in RUNGS:
                argv += ["--rung", "%s=%s" % (r, CELLS[r])]
            argv += ["--flags", FLAGS, "--tier-cells", TIER, "--out", tmp, "--check"]
            import contextlib
            import io
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(mod.main(argv), 2)

    def test_every_committed_rung_is_in_the_published_block(self):
        mod = _module()
        built = _build()
        names = [r["rung"] for r in built["rungs"]]
        self.assertEqual(names, list(RUNGS))
        with open(os.path.join(EXP, "README.md")) as f:
            block = mod.block(f.read())
        for rung in RUNGS:
            self.assertIn("| %s |" % rung, block, "rung %s is not in the block" % rung)

    def test_a_moved_tier_probe_window_changes_the_published_split(self):
        with open(TIER) as f:
            probe = json.load(f)
        moved = False
        for cell in probe["cells"]:
            if cell["shape"] == "noloan":
                for rep in cell["reps"]:
                    rep["window"]["window_kb"] += 4000
                    rep["window"]["close_kb"] += 4000
                moved = True
        self.assertTrue(moved, "no by-value tier cell to move")
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(probe, f)
            path = f.name
        try:
            changed = _build(tier=path)
        finally:
            os.unlink(path)
        self.assertNotEqual(changed["split_1m"]["bodies_mb"],
                            _committed()["split_1m"]["bodies_mb"])

    def test_the_fixture_generator_default_path_is_unchanged(self):
        # the loans=False switch must not have moved the crate every other
        # measurement in the repository is quoted on: both renders of the same
        # 20,000-line tier are pinned here by digest.
        import sys
        sys.path.insert(0, ROOT)
        spec = importlib.util.spec_from_file_location(
            "fe_arms", os.path.join(ROOT, "experiments", "frontend-1m", "scripts", "arms.py"))
        fe = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(fe)
        from harness.core import fixture
        want = {True: "c2424e20c485bb50db620ff9bc756e5e8954686fffb346edc664edba03bdd848",
                False: "d21553f9e365706103f614627bd2b25b657635f3831f0541d02205a96345aa5f"}
        with tempfile.TemporaryDirectory() as tmp:
            for loans, digest in want.items():
                tree = os.path.join(tmp, "loans-%s" % loans)
                fixture.generate(ROOT, None, lines=20000, dest_dir=tree, loans=loans)
                self.assertEqual(fe.tree_fingerprint(tree)["tree_digest"], digest,
                                 "the loans=%s fixture moved" % loans)

    def test_the_split_names_the_artifact_it_read(self):
        mod = _module()
        committed = _committed()
        inputs = committed["inputs"]
        self.assertTrue(all(os.path.exists(os.path.join(ROOT, p))
                            for _, p in inputs["rungs"]))
        self.assertTrue(os.path.exists(os.path.join(ROOT, inputs["tier_cells"])))
        self.assertIn("store-1m.json", inputs["tier_bodies"])
        self.assertIn("map.json", inputs["tier_window"])
        # and the design sentence quotes the store's own row
        self.assertIn("store-1m.json", mod.render(committed))
        # and the primary split is the tier's own fixture, named by digest
        self.assertIn(committed["tier_probe"]["fixtures"]["loan"]["tree_digest"][:12],
                      mod.render(committed))


if __name__ == "__main__":
    unittest.main()
