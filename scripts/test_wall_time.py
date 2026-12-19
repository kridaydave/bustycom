#!/usr/bin/env python3
"""The wall ratchet's own tests: a ratchet that cannot fail is a green light with no bulb.

`scripts/wall_time.py` is the only instrument in this repository that fails a merge on a
slower compile, and it has two failure modes worth a test each: passing a rung whose
regression it did not resolve, and passing one it could not compare at all. Both are
green over nothing, and the second is what a floor keyed on the wrong host class would
do silently.

Nothing here times a compiler. `judge()` and `write_floor()` are the parts that decide,
so the cases are synthetic readings shaped exactly like a session's.

  python3 scripts/test_wall_time.py -v
"""

import json
import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import wall_time  # noqa: E402

CLASS = {"cpu": "AMD EPYC 9V74 80-Core Processor", "kernel": "7.0.0-1020-azure"}
KEY = wall_time.class_key(CLASS)


def _floor(rungs=None, tolerance=wall_time.TOLERANCE):
    rungs = rungs if rungs is not None else {"tier:10k": {"ms": 1122.0}, "tier:100k": {"ms": 13600.0}}
    return {"schema": 1, "tolerance": tolerance,
            "classes": {KEY: {"cpu": CLASS["cpu"], "kernel": CLASS["kernel"], "rungs": rungs}}}


def _row(name="tier:10k", median=1122.0, spread=10.0, reps=3, status="measured", problems=()):
    return {"input": name, "lines": 10_000, "sha256": "0" * 64, "status": status,
            "reps": reps, "wall_ms": [median - spread / 2, median, median + spread / 2],
            "median_ms": median, "spread_ms": spread, "exits": [0] * reps,
            "problems": list(problems)}


class TheRatchet(unittest.TestCase):
    def test_the_current_value_passes(self):
        verdict = wall_time.judge([_row()], _floor(), CLASS)
        self.assertTrue(verdict["ok"], verdict["problems"])
        self.assertEqual(verdict["rows"][0]["verdict"], "passed")
        self.assertEqual(verdict["rows"][0]["delta_pct"], 0.0)

    def test_the_regression_the_ratchet_exists_for_fails(self):
        """The 43% that survived three days: 1,122 -> 1,610 ms at tier:10k."""
        verdict = wall_time.judge([_row(median=1610.0, spread=20.0)], _floor(), CLASS)
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["rows"][0]["verdict"], "failed")
        message = " ".join(verdict["problems"])
        self.assertIn("**1610 ms**", message)
        self.assertIn("recorded **1122 ms** floor", message)
        self.assertIn("+43.5%", message)
        self.assertIn("15.0%", message, "the band is printed so a reader can argue with it")

    def test_a_reading_just_inside_the_band_passes_and_one_just_outside_fails(self):
        floor = _floor()
        inside = 1122.0 * 1.14
        outside = 1122.0 * 1.16
        self.assertTrue(wall_time.judge([_row(median=inside)], floor, CLASS)["ok"])
        self.assertFalse(wall_time.judge([_row(median=outside)], floor, CLASS)["ok"])

    def test_a_class_with_no_floor_is_not_a_pass(self):
        other = {"cpu": "Intel Xeon 6975P-C", "kernel": "7.0.0-1020-azure"}
        verdict = wall_time.judge([_row()], _floor(), other)
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["rows"][0]["verdict"], "undecided")
        self.assertIn("no floor recorded", " ".join(verdict["undecided"]))
        self.assertIn("Intel Xeon 6975P-C", " ".join(verdict["undecided"]),
                      "the class it was measured on is named, not just the absence")

    def test_a_spread_wider_than_the_band_is_not_decision_grade(self):
        # 200 ms of spread on a 1,122 ms median is 17.8%: wider than the 15% band, so
        # this session cannot resolve the change it is set to catch, whatever it reads.
        verdict = wall_time.judge([_row(spread=200.0)], _floor(), CLASS)
        self.assertFalse(verdict["ok"])
        self.assertEqual(verdict["rows"][0]["verdict"], "undecided")
        self.assertIn("cannot resolve", " ".join(verdict["undecided"]))

    def test_an_unmeasured_rung_fails_with_its_refusal(self):
        row = _row(status="unmeasured", problems=["exit 1: error[BUSTY002]: the wall"])
        verdict = wall_time.judge([row], _floor(), CLASS)
        self.assertFalse(verdict["ok"])
        self.assertIn("no timed rep", " ".join(verdict["problems"]))
        self.assertIn("BUSTY002", " ".join(verdict["problems"]))

    def test_a_paired_reading_is_printed_with_a_failure(self):
        verdict = wall_time.judge([_row(median=1610.0, spread=20.0)], _floor(), CLASS,
                                 against={"tier:10k": {"value": 1.42, "reps": 3,
                                                      "range": [1.40, 1.44]}})
        message = " ".join(verdict["problems"])
        self.assertIn("1.42x over 3 paired reps", message)

    def test_a_foreign_class_ratio_is_judged_with_the_wider_band(self):
        """The band across classes is 25%, because three classes measured 1.555 to 1.821.

        A 15% band read the 7763 runner's 1.821x against this box's 1.555x as a 17.1%
        regression on a tree whose own ratio was 1.568 when measured here. What must still
        fail is the size this lane exists for: 43%.
        """
        floor = {"schema": 1, "classes": {KEY: {"cpu": CLASS["cpu"], "kernel": CLASS["kernel"],
                                                "rungs": {"tier:100k": {"ms": 13339.8,
                                                                       "ratio": 1.555}}}}}
        other = {"cpu": "AMD EPYC 7763 64-Core Processor", "kernel": "7.0.0-1020-azure"}
        row = _row(name="tier:100k", median=16982.0, spread=50.0)
        row["ratio"] = 1.821
        inside = wall_time.judge([row], floor, other)
        self.assertTrue(inside["ok"], inside["problems"])
        self.assertEqual(inside["rows"][0]["verdict"], "passed")
        self.assertEqual(inside["rows"][0]["band"], "ratio between host classes")

        regressed = _row(name="tier:100k", median=19000.0, spread=50.0)
        regressed["ratio"] = 1.555 * 1.43
        out = wall_time.judge([regressed], floor, other)
        self.assertFalse(out["ok"])
        self.assertIn("43", " ".join(out["problems"]))

    def test_the_ratio_is_the_median_of_the_pairs(self):
        # 1.10, 1.0909 and 1.0833: the median is the middle ratio, not the ratio of the
        # medians, which would be 1.111 -- a different number and a different claim.
        pair = wall_time.paired([1000.0, 1100.0, 1200.0], [1100.0, 1200.0, 1300.0])
        self.assertAlmostEqual(pair["value"], 1.0909, places=4)
        self.assertEqual(pair["reps"], 3)


class TheRecord(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.path = os.path.join(self.dir, "wall-floor.json")

    def test_a_faster_tree_lowers_the_floor_without_ceremony(self):
        payload = _floor()
        written, refused = wall_time.write_floor(payload, [_row(median=1000.0)], CLASS, False,
                                                 None, self.path, "abc")
        self.assertEqual(written, ["tier:10k"])
        self.assertEqual(refused, [])
        with open(self.path) as f:
            record = json.load(f)
        self.assertEqual(record["classes"][KEY]["rungs"]["tier:10k"]["ms"], 1000.0)
        self.assertEqual(record["classes"][KEY]["rungs"]["tier:10k"]["binary_md5"], "abc")

    def test_a_slower_tree_may_not_widen_the_ratchet_silently(self):
        payload = _floor()
        with self.assertRaises(SystemExit) as caught:
            wall_time.write_floor(payload, [_row(median=1500.0)], CLASS, False, None,
                                  self.path, "abc")
        self.assertIn("may not be widened", str(caught.exception))
        self.assertFalse(os.path.exists(self.path), "a refused write leaves the record alone")

    def test_a_raise_with_a_reason_is_recorded_with_the_reason(self):
        payload = _floor()
        wall_time.write_floor(payload, [_row(median=1500.0)], CLASS, True,
                              "the direct emitter needs a second pass", self.path, "abc")
        with open(self.path) as f:
            record = json.load(f)
        row = record["classes"][KEY]["rungs"]["tier:10k"]
        self.assertEqual(row["ms"], 1500.0)
        self.assertEqual(row["why"], "the direct emitter needs a second pass")

    def test_a_session_that_cannot_resolve_its_own_band_records_nothing(self):
        """A floor is a lock: recording one from a 90% spread locks the noise in."""
        payload = _floor()
        written, refused = wall_time.write_floor(payload, [_row(median=16000.0, spread=14400.0)],
                                                 CLASS, False, None, self.path, "abc")
        self.assertEqual(written, [])
        self.assertIn("cannot resolve", " ".join(refused))
        self.assertIn("90.0%", " ".join(refused))
        with open(self.path) as f:
            record = json.load(f)
        self.assertEqual(record["classes"][KEY]["rungs"]["tier:10k"]["ms"], 1122.0,
                         "the rung it refused was not written, and the rest still were")

    def test_a_second_class_is_recorded_beside_the_first(self):
        other = {"cpu": "Intel Xeon 6975P-C", "kernel": "7.0.0-1020-azure"}
        payload = _floor()
        wall_time.write_floor(payload, [_row(median=1500.0)], other, False, None, self.path, "abc")
        self.assertIn(KEY, payload["classes"])
        self.assertIn(wall_time.class_key(other), payload["classes"])
        self.assertEqual(payload["classes"][KEY]["rungs"]["tier:10k"]["ms"], 1122.0,
                         "recording one class never rewrites another's floor")


if __name__ == "__main__":
    unittest.main()
