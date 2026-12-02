"""Self-checks the harness can rerun: python3 -m unittest discover -s harness/tests."""

import json
import os
import shutil
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness.core import plan as plan_mod      # noqa: E402
from harness.core import runner, stats        # noqa: E402
from harness.core.store import Store          # noqa: E402


class StatsTest(unittest.TestCase):
    def test_describe_center_and_spread(self):
        d = stats.describe([10, 11, 12, 13, 100])
        self.assertEqual(d["n"], 5)
        self.assertEqual(d["median"], 12)
        self.assertEqual(d["min"], 10)
        self.assertEqual(d["max"], 100)
        self.assertGreater(d["cv"], 1)

    def test_quantile_interpolates(self):
        self.assertEqual(stats.quantile([1, 2, 3, 4, 5], 0.5), 3)
        self.assertEqual(stats.quantile([1, 2], 0.5), 1.5)
        self.assertIsNone(stats.quantile([], 0.5))

    def test_identical_samples_show_no_difference(self):
        c = stats.compare([5.0, 6.0, 5.5, 6.5, 5.2], [5.0, 6.0, 5.5, 6.5, 5.2], seed=1)
        self.assertEqual(c["verdict"], "no_measurable_difference")
        self.assertFalse(c["excludes_zero"])

    def test_clear_shift_is_detected(self):
        c = stats.compare([100, 101, 102, 99, 100], [200, 201, 202, 199, 200], seed=1)
        self.assertEqual(c["verdict"], "slower")
        self.assertTrue(c["excludes_zero"])
        self.assertGreater(c["delta_pct"], 90)

    def test_pairing_uses_equal_length(self):
        c = stats.compare([1, 2, 3, 4], [2, 3, 4, 5])
        self.assertTrue(c["paired"])
        c2 = stats.compare([1, 2, 3], [2, 3, 4, 5])
        self.assertFalse(c2["paired"])

    def test_outlier_detection(self):
        idx = stats.detect_outliers([10, 10.1, 9.9, 10.2, 60])
        self.assertIn(4, idx)

    def test_bootstrap_is_deterministic(self):
        a = stats.bootstrap_median_ci([1, 2, 3, 4, 5, 6], seed=7)
        b = stats.bootstrap_median_ci([1, 2, 3, 4, 5, 6], seed=7)
        self.assertEqual(a, b)
        self.assertLessEqual(a["lo"], a["hi"])

    def test_mde_shrinks_with_n(self):
        self.assertGreater(stats.mde(10, 5), stats.mde(10, 50))


class PlanTest(unittest.TestCase):
    def write(self, data):
        fd, path = tempfile.mkstemp(suffix=".json")
        with os.fdopen(fd, "w") as f:
            json.dump(data, f)
        self.addCleanup(os.unlink, path)
        return path

    def test_variables_expand_and_substitute(self):
        path = self.write({"name": "p", "variables": {"OPT": ["0", "3"]},
                           "cases": [{"group": "g", "variant": "o$OPT",
                                      "run": ["echo", "$OPT"]}]})
        p = plan_mod.load(path, ROOT)
        self.assertEqual([c.variant for c in p.cases], ["o0", "o3"])
        self.assertEqual(p.cases[1].run_cmd, ["echo", "3"])

    def test_duplicate_ids_rejected(self):
        path = self.write({"name": "p", "cases": [
            {"group": "g", "variant": "v", "run": ["echo", "1"]},
            {"group": "g", "variant": "v", "run": ["echo", "2"]}]})
        with self.assertRaises(SystemExit):
            plan_mod.load(path, ROOT)

    def test_interleaved_order_round_robins(self):
        path = self.write({"name": "p", "defaults": {"reps": 2}, "cases": [
            {"group": "g", "variant": "a", "run": ["echo", "a"]},
            {"group": "g", "variant": "b", "run": ["echo", "b"]}]})
        p = plan_mod.load(path, ROOT)
        self.assertEqual([c.variant for c, _ in p.schedule()], ["a", "b", "a", "b"])

    def test_failed_case_still_runs_the_plan(self):
        rec = self.e2e({"name": "p", "defaults": {"reps": 2}, "cases": [
            {"group": "g", "variant": "ok", "run": ["/bin/true"]},
            {"group": "g", "variant": "bad", "run": ["/bin/false"]}]})
        self.assertEqual(rec["status"], "completed")
        self.assertEqual(rec["failed"], 2)
        self.assertEqual(rec["measured"], 4)

    def e2e(self, plan_data):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        st = Store(os.path.join(tmp, "runs"))
        p = plan_mod.Plan(plan_data, ROOT, "test").build()
        result = runner.execute(p, st, budget_s=60)
        meta = json.load(open(os.path.join(result.run.path, "run.json")))
        self.assertTrue(os.path.exists(os.path.join(result.run.path, "report.md")))
        self.assertTrue(os.path.exists(os.path.join(result.run.path, "summary.json")))
        return {"status": meta["status"], "measured": meta["counts"]["measured"],
                "failed": meta["counts"]["failed"]}


class StoreTest(unittest.TestCase):
    def test_latest_resolves_to_newest_run(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        st = Store(os.path.join(tmp, "runs"))
        run = st.new_run("x")
        run.meta = {"status": "completed"}
        run.finish()
        self.assertEqual(st.resolve("latest"), run.path)
        self.assertEqual(st.load("latest").name, run.name)
        self.assertTrue(os.path.basename(st.baselines) == "baselines")


if __name__ == "__main__":
    unittest.main()
