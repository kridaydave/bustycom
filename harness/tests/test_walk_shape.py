"""The 12,000-root body/optimizer axes are a published block, so they are checked like one.

`experiments/mono-window/cells-body.json` carries the arms and the reduction the
mono-window experiment publishes from them. The reduction is re-derived here from
the committed arms, so a number can only move when the measurement under it moves.

Three things are pinned separately because the reduction depends on them and none
of them is visible in the derived block:

* every arm carries its own census, so a per-item rate always has its denominator
  beside it and a zero-item arm reports no rate instead of dividing by zero;
* a difference is quoted only beside the wider of its two arms' own rep spreads,
  and `clears` is computed from that spread — a moved window that stays inside it
  must not start claiming;
* the arm plan is what the gate counts: an arm that produced no window fails the
  run rather than being averaged away.

Run with the other self-checks: ./busty selftest
"""

import importlib.util
import json
import os
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "mono-window")
ARTIFACT = os.path.join(EXP, "cells-body.json")


def _module():
    spec = importlib.util.spec_from_file_location(
        "walk_shape", os.path.join(EXP, "scripts", "walk_shape.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _committed():
    with open(ARTIFACT) as f:
        return json.load(f)


class WalkShapeTest(unittest.TestCase):
    def test_the_reduction_rederives_from_the_committed_arms(self):
        self.assertEqual(_module().derive(_committed()["cells"]), _committed()["derived"])

    def test_every_arm_carries_a_census_and_a_window(self):
        """A per-item rate with no denominator, or an arm with no window, is not a row."""
        cells = _committed()["cells"]
        self.assertEqual(len(cells), 6)
        for cell in cells:
            self.assertTrue(cell["count"]["mono_items_total"] > 0, cell["label"])
            self.assertEqual(len(cell["reps"]), 2, cell["label"])
            for rep in cell["reps"]:
                self.assertIsNotNone(rep["ledger"]["window_kb"], cell["label"])

    def test_a_moved_window_moves_the_reduction(self):
        cells = _committed()["cells"]
        moved = json.loads(json.dumps(cells))
        for rep in moved[1]["reps"]:
            rep["ledger"]["window_kb"] += 20000
        self.assertNotEqual(_module().derive(moved), _committed()["derived"])

    def test_an_arm_that_measured_nothing_reports_no_rate(self):
        """Zero items is a real reading: the rate is None, never a division."""
        cells = json.loads(json.dumps(_committed()["cells"]))
        cells[0]["count"]["mono_items_total"] = 0
        derived = _module().derive(cells)
        self.assertIsNone(derived["arms"][cells[0]["label"]]["per_item_kb"])
        self.assertIsNone(derived["fit"]["intercept_per_item_kb"])

    def test_a_difference_inside_the_spread_does_not_claim(self):
        """Move an arm by less than its own spread and `clears` must read false."""
        cells = json.loads(json.dumps(_committed()["cells"]))
        # s2 against s1: pull one of s2's reps down until the pair's spread covers the delta.
        cells[1]["reps"][1]["ledger"]["window_kb"] = 50000
        derived = _module().derive(cells)
        pair = [p for p in derived["statement_pairs"]
                if p["from"] == "p12000-s1" and p["to"] == "p12000-s2"][0]
        self.assertGreater(pair["spread_kb"], abs(pair["delta_kb"]))
        self.assertFalse(pair["clears"])


if __name__ == "__main__":
    unittest.main()
