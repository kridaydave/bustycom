"""Two build profiles are two claims, and a comparison may not merge them.

Every memory number this repository published before the release arm came from a
`debug` `bustc`. `slope_profiles.py` puts a release build's slope beside the debug
one without ever substituting one for the other, and this checks the three places
that could go wrong:

* a payload that records no profile is refused, because a row whose profile is
  unknown cannot be quoted as either build's;
* a single profile is reported as a single profile and produces no
  "release moved it" verdict, so a release arm that did not run cannot read as a
  release arm that agreed;
* the two slopes are read from the artifacts' own scaling blocks, so the debug
  number in the table is the one that run measured.

Run with the other self-checks: ./busty selftest
"""

import importlib.util
import json
import os
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def _load():
    path = os.path.join(ROOT, "scripts", "slope_profiles.py")
    spec = importlib.util.spec_from_file_location("slope_profiles", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


sp = _load()


def artifact(profile, slope, rustc_slope, ok=True):
    return {
        "ok": ok,
        "error": None if ok else "a rung did not measure",
        "bustc": {"path": "compiler/target/%s/bustc" % profile if profile else "/usr/bin/bustc",
                  "profile": profile},
        "host": {"hostname": "ip-10-0-0-1",
                 "noise": {"level": "quiet", "can_claim_differences": True}},
        "scaling": {"rungs": 4,
                    "series": [{"lines": 2110}, {"lines": 10540}, {"lines": 52735}],
                    "fits": {"bustc": {"marginal_kb_per_klines": slope, "intercept_kb": 15142.9,
                                       "held_out": {"residual_pct": -1.13}},
                             "rustc": {"marginal_kb_per_klines": rustc_slope,
                                       "intercept_kb": 77227.5,
                                       "held_out": {"residual_pct": 1.63}}},
                    "ratio_first": 4.23, "ratio_last": 2.27,
                    "direction": "falls"},
    }


class Reading(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()

    def write(self, name, payload):
        d = os.path.join(self.tmp, name)
        os.makedirs(d)
        with open(os.path.join(d, "head-to-head.json"), "w") as f:
            json.dump(payload, f)
        return d

    def test_reads_the_slope_and_the_profile_the_run_recorded(self):
        row = sp.read_artifact(self.write("debug", artifact("debug", 1757.63, 3180.67)))
        self.assertEqual(row["profile"], "debug")
        self.assertEqual(row["bustc_kb_per_klines"], 1757.63)
        self.assertEqual(row["problems"], [])

    def test_a_payload_with_no_profile_is_refused(self):
        row = sp.read_artifact(self.write("x", artifact(None, 1200.0, 3180.67)))
        self.assertIsNone(row["profile"])
        self.assertTrue(any("no build profile" in p for p in row["problems"]))

    def test_a_ratio_block_is_read_as_its_value(self):
        payload = artifact("debug", 1757.63, 3180.67)
        payload["scaling"]["ratio_first"] = {"value": 4.23}
        row = sp.read_artifact(self.write("block", payload))
        self.assertEqual(row["ratio_first"], 4.23)

    def test_one_profile_gets_no_release_verdict(self):
        row = sp.read_artifact(self.write("debug", artifact("debug", 1757.63, 3180.67)))
        summary = sp.summarise([row])
        self.assertEqual(summary["profiles"], 1)
        self.assertIsNone(summary["release_vs_debug"])
        self.assertIn("one profile measured: debug", summary["verdict"])

    def test_two_profiles_state_both_slopes_and_which_moved(self):
        rows = [sp.read_artifact(self.write("debug", artifact("debug", 1757.63, 3180.67))),
                sp.read_artifact(self.write("release", artifact("release", 1406.1, 3180.67)))]
        summary = sp.summarise(rows)
        self.assertEqual(summary["debug_kb_per_klines"], 1757.63)
        self.assertEqual(summary["release_kb_per_klines"], 1406.1)
        self.assertEqual(summary["release_vs_debug"], 0.8)
        self.assertEqual(summary["moved"], "materially")
        text = sp.render(summary)
        self.assertIn("1757.6", text)
        self.assertIn("1406.1", text)

    def test_the_slope_carries_its_basis_and_the_whole_tree_beside_it(self):
        """`fits` is each arm's own `VmHWM`; the tree fit is a second number.

        The CI memory lane failed when `scaling` published no fit at all because
        every paired ratio on the honest whole-tree peaks was unclaimable. A
        profile row has to say which basis its slope is on, and carry the
        whole-tree slope beside it, without either standing in for the other.
        """
        payload = artifact("debug", 790.7, 2933.5)
        payload["scaling"]["fits"]["bustc"]["basis"] = "process_peak_kb (VmHWM)"
        payload["scaling"]["tree_fits"] = {
            "bustc": {"marginal_kb_per_klines": 913.7, "basis": "tree_peak_kb (whole tree, 10 ms)"},
            "rustc": {"marginal_kb_per_klines": 3246.8,
                      "basis": "tree_peak_kb (whole tree, 10 ms)"}}
        payload["scaling"]["series"] = [
            {"lines": 2110, "ratio": 0.54, "ratio_claimable": False, "ratio_resolved": True},
            {"lines": 10540, "ratio": 0.69, "ratio_claimable": False, "ratio_resolved": True},
            {"lines": 52735, "ratio": 1.06, "ratio_claimable": True, "ratio_resolved": True}]
        row = sp.read_artifact(self.write("debug", payload))
        self.assertEqual(row["problems"], [])
        self.assertEqual(row["slope_basis"], "process_peak_kb (VmHWM)")
        self.assertEqual(row["bustc_kb_per_klines"], 790.7)
        self.assertEqual(row["bustc_tree_kb_per_klines"], 913.7)
        self.assertNotEqual(row["bustc_kb_per_klines"], row["bustc_tree_kb_per_klines"])
        text = sp.render(sp.summarise([row]))
        self.assertIn("process_peak_kb (VmHWM)", text)
        self.assertIn("913.7", text)

    def test_an_artifact_with_no_fit_names_the_fit_s_own_reason(self):
        payload = artifact("debug", None, None)
        payload["scaling"]["fits"] = {
            "bustc": {"model": None, "refused": "fewer than three measured rungs"},
            "rustc": {"model": None, "refused": "fewer than three measured rungs"}}
        row = sp.read_artifact(self.write("debug", payload))
        self.assertTrue(any("fewer than three measured rungs" in p for p in row["problems"]),
                        row["problems"])

    def test_a_slope_that_does_not_move_is_named_as_such(self):
        rows = [sp.read_artifact(self.write("debug", artifact("debug", 1757.63, 3180.67))),
                sp.read_artifact(self.write("release", artifact("release", 1730.0, 3180.67)))]
        summary = sp.summarise(rows)
        self.assertEqual(summary["moved"], "not materially")
        self.assertIn("architectural", summary["verdict"])


if __name__ == "__main__":
    unittest.main()
