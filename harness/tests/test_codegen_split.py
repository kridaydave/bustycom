"""The codegen decomposition: stamped rows, phase windows, and its gates.

Nothing here needs rustc at scale: the row parser, the window reader and the
driver's arithmetic are pure functions, and the plan's shape is data. The one
end-to-end case runs a two-line shell program that prints a synthetic pass table
through the same fork+pipe path the real case uses, so a stamped row is proved to
arrive with its time on the sampler's clock.
"""

import importlib.util
import json
import os
import subprocess
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)

from harness.core import plan as plan_mod     # noqa: E402
from harness.core import probes               # noqa: E402
from harness.core import runner               # noqa: E402
from harness.core.store import Store          # noqa: E402

DRIVER = os.path.join(ROOT, "scripts", "codegen_split.py")


def _driver():
    spec = importlib.util.spec_from_file_location("codegen_split_driver", DRIVER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def row(pass_name, seconds, end, start_kb, end_kb):
    return json.dumps({"pass": pass_name, "time": seconds,
                       "rss_start": start_kb * 1024, "rss_end": end_kb * 1024})


class RowStampTest(unittest.TestCase):
    def test_rows_carry_the_window_they_closed(self):
        stamps = [[10.0, "time: " + row("codegen_crate", 2.0, 10.0, 700, 900)],
                  [10.0, "noise line"]]
        rows, skipped = probes.parse_row_stamps(stamps)
        self.assertEqual(len(rows), 1)
        self.assertEqual(skipped, [])
        self.assertEqual(rows[0]["pass"], "codegen_crate")
        self.assertEqual(rows[0]["start_at_s"], 8.0)
        self.assertEqual(rows[0]["end_at_s"], 10.0)
        self.assertEqual(rows[0]["rss_end_kb"], 900)

    def test_a_row_without_a_duration_still_ends_somewhere(self):
        rows, _ = probes.parse_row_stamps([[3.0, "time: " + json.dumps(
            {"pass": "total", "rss_start": 0, "rss_end": 1024})]])
        self.assertEqual(rows[0]["start_at_s"], 3.0)
        self.assertEqual(rows[0]["end_at_s"], 3.0)

    def test_garbage_is_skipped_not_guessed(self):
        self.assertEqual(probes.parse_row_stamps([[1.0, "time: {not json"]]), ([], []))
        self.assertEqual(probes.parse_row_stamps(None), ([], []))

    def test_a_row_without_rss_is_skipped_and_named_not_zeroed(self):
        rows, skipped = probes.parse_row_stamps(
            [[1.0, "time: " + json.dumps({"pass": "codegen_crate", "time": 1.0})]])
        self.assertEqual(rows, [])
        self.assertEqual(skipped, ["codegen_crate"])


class WindowPeakTest(unittest.TestCase):
    SERIES = [[0.0, 100, 90], [0.51, 500, 480], [1.0, 900, 850], [1.5, 200, 190]]

    def test_peak_inside_the_window_only(self):
        got = probes.window_peak(self.SERIES, 0.5, 1.0)
        self.assertEqual(got["window_peak_kb"], 900)
        self.assertEqual(got["samples"], 2)

    def test_an_empty_window_is_null_not_zero(self):
        got = probes.window_peak(self.SERIES, 2.0, 3.0)
        self.assertIsNone(got["window_peak_kb"])
        self.assertEqual(got["samples"], 0)

    def test_no_series_is_null(self):
        self.assertIsNone(probes.window_peak([], 0, 1)["window_peak_kb"])


class PlanShapeTest(unittest.TestCase):
    def plan(self):
        return plan_mod.Plan(plan_mod.codegen_split(ROOT), ROOT, "test").build()

    def test_every_arm_is_a_codegen_split_probe_that_stamps_and_keeps_a_series(self):
        p = self.plan()
        arms = [c for c in p.cases if c.variant != "floor"]
        self.assertTrue(arms)
        for case in arms:
            self.assertEqual(case.probe, "codegen_split", case.id)
            self.assertTrue(case.stamp_rows, case.id)
            self.assertGreaterEqual(case.rss_keep, 1000, case.id)

    def test_the_two_arms_the_derivative_rests_on_carry_three_reps(self):
        by_id = {c.id: c for c in self.plan().cases}
        self.assertEqual(by_id["100k/cgu16-t1"].reps, 3)
        self.assertEqual(by_id["100k/cgu16-t4"].reps, 3)

    def test_the_cgu_sweep_is_a_real_sweep(self):
        by_id = {c.id: c for c in self.plan().cases}
        caps = set()
        for arm, want in (("cgu1-t1", "1"), ("cgu16-t1", "16"),
                          ("cgu64-t4", "64"), ("cgu256-t4", "256")):
            argv = by_id[f"100k/{arm}"].run_cmd
            got = [w.split("=", 1)[1] for w in argv if w.startswith("codegen-units=")]
            self.assertEqual(got, [want], arm)
            caps.add(want)
        self.assertEqual(len(caps), 4)

    def test_a_self_profile_arm_needs_summarize_and_a_rung_it_fits(self):
        cases = {c.id: c for c in self.plan().cases}
        profile = [cid for cid in cases if cid.endswith("/self-profile")]
        if profile:
            for cid in profile:
                lines = int(cases[cid].group.rstrip("k")) * 1000
                self.assertLessEqual(lines, 500000, cid)
                self.assertTrue(probes.self_profile_dir(cases[cid].run_cmd), cid)


class ProbeGateTest(unittest.TestCase):
    """The probe's own refusal, through the real runner, on a stub compiler."""

    def setUp(self):
        import tempfile
        self.tmp = tempfile.mkdtemp(prefix="cg-split-")
        self.store = Store(os.path.join(self.tmp, "runs"))

    def _run(self, body: str):
        script = os.path.join(self.tmp, "fake-rustc.sh")
        with open(script, "w") as f:
            f.write("#!/usr/bin/env bash\n" + body)
        os.chmod(script, 0o755)
        data = {"name": "t", "slug": "t", "order": "sequential",
                "defaults": {"reps": 1, "warmup": 0, "timeout_s": 60},
                "cases": [{"group": "t", "variant": "arm", "kind": "probe",
                           "probe": "codegen_split", "stamp_rows": True,
                           "rss_keep": 5000, "capture": 200,
                           "run": [script]}]}
        p = plan_mod.Plan(data, ROOT, "test").build()
        result = runner.execute(p, self.store, budget_s=60)
        with open(os.path.join(result.run.path, "numbers.json")) as f:
            numbers = json.load(f)
        return result, numbers

    def test_a_table_without_codegen_crate_fails_the_case(self):
        body = ('echo "time: {\\"pass\\":\\"total\\",\\"time\\":0.1,'
                '\\"rss_start\\":1024,\\"rss_end\\":2048}" >&2\n'
                'echo "time: {\\"pass\\":\\"link_binary\\",\\"time\\":0.1,'
                '\\"rss_start\\":1024,\\"rss_end\\":2048}" >&2\n')
        result, numbers = self._run(body)
        row0 = result.run.samples[0]
        self.assertEqual(row0["status"], "probe_failed")
        self.assertIn("codegen_crate", row0["fail"])
        entry = numbers["probes"]["codegen_split_by_case"]["t/arm"]["by_rep"]["1"]
        self.assertFalse(entry["codegen_row_present"])
        self.assertTrue(entry["artifact"])

    def test_a_complete_table_passes_and_records_the_window(self):
        # A row's window ends at the instant its line was read, so rows echoed
        # the moment the process starts close a window that can sit entirely
        # before the sampler's first walk; the sample count then measures the
        # scheduler, not the gate. The stub stays alive for 0.3 s first, so the
        # rows land on top of a series the sampler already holds.
        body = ('sleep 0.3\n'
                'echo "time: {\\"pass\\":\\"codegen_crate\\",\\"time\\":0.2,'
                '\\"rss_start\\":1024,\\"rss_end\\":2048}" >&2\n'
                'sleep 0.05\n'
                'echo "time: {\\"pass\\":\\"codegen_to_LLVM_IR\\",\\"time\\":0.2,'
                '\\"rss_start\\":1024,\\"rss_end\\":2048}" >&2\n'
                'sleep 0.05\n'
                'echo "time: {\\"pass\\":\\"monomorphization_collector_graph_walk\\",'
                '\\"time\\":0.1,\\"rss_start\\":1024,\\"rss_end\\":1024}" >&2\n'
                'sleep 0.05\n'
                'echo "time: {\\"pass\\":\\"link_binary\\",\\"time\\":0.1,'
                '\\"rss_start\\":1024,\\"rss_end\\":2048}" >&2\n')
        result, numbers = self._run(body)
        row0 = result.run.samples[0]
        self.assertEqual(row0["status"], "ok", row0.get("err_head"))
        entry = numbers["probes"]["codegen_split_by_case"]["t/arm"]["by_rep"]["1"]
        self.assertTrue(entry["codegen_row_present"])
        phases = entry["phases"]
        self.assertIn("codegen_to_LLVM_IR", phases)
        self.assertGreater(phases["codegen_to_LLVM_IR"]["samples"], 0)
        # The window's peak is the sampler's reading of the real process, not the
        # row's synthetic rss_end: this stub is 376 kB, and that is the answer.
        self.assertIsNotNone(phases["codegen_to_LLVM_IR"]["window_peak_kb"])
        self.assertGreater(phases["codegen_to_LLVM_IR"]["window_peak_kb"], 0)


class DriverArithmeticTest(unittest.TestCase):
    """The split and shape blocks, on synthetic arms with known answers."""

    def arms(self):
        def phase(start_kb, end_kb, peak_kb, samples=10):
            return {"rss_start_kb": start_kb, "rss_end_kb": end_kb,
                    "increment_kb": end_kb - start_kb,
                    "window_peak_kb": peak_kb, "samples": samples, "seconds": 1.0}

        return {
            "cgu16-t4": {"maxrss_kb": 1_000_000, "tree_peak_kb": 990_000,
                         "sizes": {"*.rcgu.bc": {"bytes": 20_000_000}},
                         "phases": {"codegen_crate": phase(700_000, 900_000, 900_000),
                                    "codegen_to_LLVM_IR": phase(700_000, 900_000, 900_000),
                                    "LLVM_passes": phase(900_000, 600_000, 950_000),
                                    "link_binary": phase(600_000, 300_000, 610_000)},
                         "per_rep_maxrss_kb": [1_000_000, 1_010_000, 995_000]},
            "cgu16-t1": {"maxrss_kb": 900_000},
            "cgu64-t4": {"maxrss_kb": 1_010_000},
            "cgu256-t4": {"maxrss_kb": 1_020_000},
            "cgu16-t4-bc": {"maxrss_kb": 1_000_000,
                            "sizes": {"*.rcgu.bc": {"bytes": 20_000_000}}},
        }

    def test_the_increment_is_end_minus_start_of_the_ir_build(self):
        split = _driver().split_block(self.arms())
        self.assertEqual(split["ir_build_increment_kb"], 200_000)
        self.assertEqual(split["llvm_bitcode_kb"], 19_531)
        self.assertEqual(split["rustc_share_upper_kb"], 200_000 - 19_531)

    def test_the_optimizer_transient_is_signed_not_clamped(self):
        arms = self.arms()
        arms["cgu16-t4"]["phases"]["LLVM_passes"]["window_peak_kb"] = 880_000
        split = _driver().split_block(arms)
        self.assertEqual(split["optimizer_transient_above_ir_kb"], -20_000)

    def test_per_worker_is_the_three_worker_difference(self):
        shape = _driver().shape_block(self.arms())
        self.assertAlmostEqual(shape["per_worker_kb"], (1_000_000 - 900_000) / 3, places=1)

    def test_the_cgu_spread_excludes_the_save_temps_and_opt3_arms(self):
        shape = _driver().shape_block(self.arms())
        self.assertEqual(set(shape["cgu_arms"]), {"cgu16-t4", "cgu64-t4", "cgu256-t4"})
        self.assertEqual(shape["cgu_spread_kb"], 20_000)

    def test_identical_build_spread_is_read_from_the_default_arms_reps(self):
        self.assertEqual(_driver().shape_block(self.arms())["identical_build_spread_kb"], 15_000)

    def test_a_split_without_the_rows_is_an_error_not_a_zero(self):
        split = _driver().split_block({"cgu16-t4": {"maxrss_kb": 10}})
        self.assertIn("error", split)


if __name__ == "__main__":
    unittest.main()


class ClaimsTest(unittest.TestCase):
    """The check has to fail when one published number moves.

    A check over part of a document is greener than the truth: this one covers the
    whole block and is proved by editing a single character in a copy of it.
    """

    def setUp(self):
        import shutil
        import tempfile
        self.tmp = tempfile.mkdtemp(prefix="cg-claims-")
        self.artifact = os.path.join(self.tmp, "evidence.json")
        payload = {
            "tool": "codegen-split",
            "tiers": {
                "500k": {
                    "lines": 500000,
                    "arms": {
                        "cgu16-t4": {"maxrss_kb": 5_116_440, "tree_peak_kb": 5_093_928,
                                     "sizes": {"*.rcgu.bc": {"bytes": 99_994_652}},
                                     "per_rep_maxrss_kb": [5_013_100, 4_842_400, 4_996_500],
                                     "phases": {
                                         "codegen_crate": {"rss_start_kb": 3_181_392,
                                                           "rss_end_kb": 5_107_504,
                                                           "increment_kb": 1_926_112,
                                                           "window_peak_kb": 5_107_504,
                                                           "samples": 100, "seconds": 20.0},
                                         "codegen_to_LLVM_IR": {"rss_start_kb": 3_181_392,
                                                                "rss_end_kb": 5_107_504,
                                                                "increment_kb": 1_926_112,
                                                                "window_peak_kb": 5_107_504,
                                                                "samples": 100, "seconds": 20.0},
                                         "LLVM_passes": {"rss_start_kb": 5_100_000,
                                                         "rss_end_kb": 3_000_000,
                                                         "increment_kb": -2_100_000,
                                                         "window_peak_kb": 5_093_928,
                                                         "samples": 90, "seconds": 39.0},
                                         "link_binary": {"rss_start_kb": 3_000_000,
                                                         "rss_end_kb": 2_000_000,
                                                         "increment_kb": -1_000_000,
                                                         "window_peak_kb": 2_341_344,
                                                         "samples": 4, "seconds": 1.0}}},
                        "cgu16-t1": {"maxrss_kb": 5_020_400, "phases": {
                            "codegen_crate": {"rss_start_kb": 3_181_392,
                                              "rss_end_kb": 5_020_400,
                                              "increment_kb": 1_839_008},
                            "codegen_to_LLVM_IR": {"rss_start_kb": 3_181_392,
                                                   "rss_end_kb": 5_020_400,
                                                   "increment_kb": 1_839_008}}},
                        "cgu64-t4": {"maxrss_kb": 5_094_700},
                        "cgu256-t4": {"maxrss_kb": 5_255_700},
                        "cgu1-t1": {"maxrss_kb": 3_789_900,
                                    "phases": {
                                        "codegen_crate": {"rss_start_kb": 2_900_000,
                                                          "rss_end_kb": 3_789_900,
                                                          "increment_kb": 889_900},
                                        "codegen_to_LLVM_IR": {"rss_start_kb": 2_900_000,
                                                               "rss_end_kb": 3_789_900,
                                                               "increment_kb": 889_900}}},
                        "floor": {"maxrss_kb": 52_000},
                    },
                },
            },
        }
        mod = _driver()
        for tier, parts in payload["tiers"].items():
            parts["split"] = mod.split_block(parts["arms"])
            parts["shape"] = mod.shape_block(parts["arms"])
            parts["duplication"] = mod._duplication(parts["arms"])
            del parts["arms"]["floor"]
            parts["split"] = mod.split_block(parts["arms"])
            parts["shape"] = mod.shape_block(parts["arms"])
            parts["duplication"] = mod._duplication(parts["arms"])
        with open(self.artifact, "w") as f:
            json.dump(payload, f)
        self.plain = {"tier": "1m", "lines": 1000000,
                      "host": {"nproc": 2, "rustc": "rustc 1.96.1"},
                      "fingerprint": {"lines": 1000000, "files": 8570, "sha256": "abc"},
                      "median_by_threads_mb": {"4": 8_521.55},
                      "rows": []}
        self.control = os.path.join(self.tmp, "plain-1m.json")
        with open(self.control, "w") as f:
            json.dump(self.plain, f)
        self.readme = os.path.join(self.tmp, "README.md")
        rendered = mod.render_claims(payload)
        with open(self.readme, "w") as f:
            control = _driver().render_control(self.plain, payload)
            f.write("# t\n\n<!-- codegen-split:claims (rendered from the evidence artifacts by "
                    "scripts/codegen_split.py; re-derived and compared by "
                    "scripts/check_codegen_claims.py) -->\n" + rendered +
                    "<!-- /codegen-split:claims -->\n\n"
                    "<!-- codegen-split:control (rendered from evidence/plain-1m.json and "
                    "evidence/1m.json by scripts/codegen_split.py) -->\n" + control +
                    "<!-- /codegen-split:control -->\n")

    def check(self):
        res = subprocess.run([sys.executable, os.path.join(ROOT, "scripts", "check_codegen_claims.py"),
                              "--artifact", self.artifact, "--readme", self.readme,
                              "--control", self.control, "--text"],
                             capture_output=True, text=True)
        return res.returncode, res.stdout

    def test_a_clean_block_passes(self):
        code, out = self.check()
        self.assertEqual(code, 0, out)

    def test_one_edited_number_fails_with_a_diff(self):
        with open(self.readme) as f:
            text = f.read()
        self.assertIn("1881.0 MB", text)
        with open(self.readme, "w") as f:
            f.write(text.replace("1881.0 MB", "1871.0 MB", 1))
        code, out = self.check()
        self.assertEqual(code, 2)
        self.assertIn("1871.0 MB", out)

    def test_an_edited_duplication_row_fails_the_self_check(self):
        """The CGU-split column renders from `duplication`; mutating it must fail."""
        with open(self.artifact) as f:
            data = json.load(f)
        data["tiers"]["500k"]["duplication"]["split_cost_kb"] += 1024
        with open(self.artifact, "w") as f:
            json.dump(data, f)
        code, out = self.check()
        self.assertEqual(code, 2, out)
        self.assertIn("duplication", out)

    def test_an_edited_duplication_percentage_in_the_prose_fails(self):
        with open(self.readme) as f:
            text = f.read()
        import re
        m = re.search(r"\| (\d+\.\d) MB of (\d+\.\d) MB \((\d+\.\d)%\) \|", text)
        self.assertIsNotNone(m, text)
        pct = m.group(3)
        with open(self.readme, "w") as f:
            f.write(text.replace(f"({pct}%)", f"({float(pct) + 1:.1f}%)", 1))
        code, out = self.check()
        self.assertEqual(code, 2, out)

    def test_the_share_prints_the_denominator_it_was_computed_against(self):
        """D-14: the share divides `cgu16-t1`'s increment, not the four-worker one."""
        with open(self.readme) as f:
            text = f.read()
        with open(self.artifact) as f:
            tier = json.load(f)["tiers"]["500k"]
        dup, split = tier["duplication"], tier["split"]
        row = next(l for l in text.splitlines() if l.startswith("| 500k |"))
        self.assertIn(f"{dup['split_cost_mb']} MB of "
                      f"{dup['cgu16_ir_increment_kb'] / 1024:.1f} MB "
                      f"({dup['share_of_cgu16_increment_pct']}%)", row)
        self.assertNotIn(f"of {split['ir_build_increment_kb'] / 1024:.1f} MB", row,
                         "the share's denominator drifted onto the four-worker "
                         "increment in the column beside it")

    def test_an_edited_artifact_fails_the_self_check(self):
        with open(self.artifact) as f:
            data = json.load(f)
        data["tiers"]["500k"]["split"]["ir_build_increment_kb"] += 1024
        with open(self.artifact, "w") as f:
            json.dump(data, f)
        code, out = self.check()
        self.assertEqual(code, 2, out)
        self.assertIn("stored", out)


class PublishedProseTest(unittest.TestCase):
    """The sentence beside the block is typed, so the check reads it back.

    D-14 lived in that sentence, not in the block: the percentage was right
    against one arm's increment and the parenthetical named another's. A gate on
    the block alone would have passed it.
    """

    README = os.path.join(ROOT, "experiments", "codegen-1m", "README.md")

    def _check(self, path):
        return subprocess.run([sys.executable, os.path.join(
            ROOT, "scripts", "check_codegen_claims.py"), "--readme", path, "--text"],
            capture_output=True, text=True)

    def test_the_published_page_re_derives(self):
        res = self._check(self.README)
        self.assertEqual(res.returncode, 0, res.stdout)

    def test_a_moved_prose_denominator_fails(self):
        import tempfile
        with open(self.README) as f:
            text = f.read()
        self.assertIn("1,955.8 MB of **3,685.5 MB**", text)
        moved = text.replace("1,955.8 MB of **3,685.5 MB**",
                             "1,955.8 MB of **3,574.6 MB**")
        path = os.path.join(tempfile.mkdtemp(prefix="cg-prose-"), "README.md")
        with open(path, "w") as f:
            f.write(moved)
        res = self._check(path)
        self.assertEqual(res.returncode, 2, res.stdout)
        self.assertIn("3,685.5 MB", res.stdout)


class PerWorkerSignTest(unittest.TestCase):
    """A negative marginal is a reading, never a per-worker cost."""

    def arms(self, t4, t1, spread=(999_000, 1_000_000)):
        return {"cgu16-t4": {"maxrss_kb": t4, "per_rep_maxrss_kb": list(spread)},
                "cgu16-t1": {"maxrss_kb": t1},
                "cgu64-t4": {"maxrss_kb": t4}, "cgu256-t4": {"maxrss_kb": t4}}

    def test_a_negative_marginal_is_not_claimable(self):
        shape = _driver().shape_block(self.arms(990_000, 1_010_000, (989_000, 990_000)))
        self.assertLess(shape["per_worker_kb"], 0)
        self.assertFalse(shape["per_worker_above_noise"])
        self.assertIn("negative", shape["per_worker_sign"])

    def test_a_positive_marginal_inside_the_spread_is_not_claimable(self):
        shape = _driver().shape_block(self.arms(1_010_000, 1_000_000, (990_000, 1_030_000)))
        self.assertGreater(shape["per_worker_kb"], 0)
        self.assertFalse(shape["per_worker_above_noise"])

    def test_a_positive_marginal_wider_than_the_spread_is_claimable(self):
        shape = _driver().shape_block(self.arms(1_100_000, 900_000, (1_090_000, 1_100_000)))
        self.assertTrue(shape["per_worker_above_noise"])


class EmptyRungTest(unittest.TestCase):
    """A rung that produced no arm is a failure, not a zero-row table."""

    def test_a_requested_rung_with_no_arms_exits_2(self):
        import tempfile
        tmp = tempfile.mkdtemp(prefix="cg-empty-")
        artifact = os.path.join(tmp, "a.json")
        with open(artifact, "w") as f:
            json.dump({"tool": "codegen-split", "tiers": {"100k": {
                "lines": 100000, "arms": {"cgu16-t4": {"maxrss_kb": 1_000_000}},
                "fingerprint": {"lines": 100000, "files": 1, "sha256": "x"}}},
                "gate": {"ok": True, "failures": []}}, f)
        out = os.path.join(tmp, "out")
        res = subprocess.run([sys.executable, DRIVER, "--tiers", "500k", "--out", out,
                              "--no-generate", "--merge", artifact, "--run", "/dev/null"],
                             capture_output=True, text=True)
        self.assertEqual(res.returncode, 2, res.stderr[-800:])
        payload = json.load(open(os.path.join(out, "codegen-split.json")))
        self.assertFalse(payload["gate"]["ok"])
        self.assertTrue(any("500k" in f for f in payload["gate"]["failures"]))


class ControlBlockTest(unittest.TestCase):
    """The instrument's own price is a published block, and it is checked."""

    def test_a_moved_control_row_fails(self):
        import tempfile
        tmp = tempfile.mkdtemp(prefix="cg-control-")
        plain = {"tier": "1m", "lines": 1000000,
                 "fingerprint": {"sha256": "abc", "files": 8570, "lines": 1000000},
                 "median_by_threads_mb": {"4": 8_521.55}, "rows": []}
        instrumented = {"tiers": {"1m": {"lines": 1000000, "arms": {
            "cgu16-t4": {"maxrss_mb": 9_655.2}, "cgu16-t1": {"maxrss_mb": 9_909.8}},
            "fingerprint": {"sha256": "abc"}}}}
        rendered = _driver().render_control(plain, instrumented)
        self.assertIn("+1133.7 MB", rendered)
        self.assertIn("Unmatched", rendered)
        control = os.path.join(tmp, "plain.json")
        with open(control, "w") as f:
            json.dump(plain, f)
        artifact = os.path.join(tmp, "evidence.json")
        with open(artifact, "w") as f:
            json.dump(instrumented, f)
        readme = os.path.join(tmp, "README.md")
        with open(readme, "w") as f:
            f.write("<!-- codegen-split:control (rendered from evidence/plain-1m.json and "
                    "evidence/1m.json by scripts/codegen_split.py) -->\n" +
                    rendered.replace("+1133.7 MB", "+1233.7 MB") +
                    "<!-- /codegen-split:control -->\n")
        res = subprocess.run([sys.executable, os.path.join(ROOT, "scripts",
                                                           "check_codegen_claims.py"),
                              "--artifact", artifact, "--readme", readme,
                              "--control", control, "--text"],
                             capture_output=True, text=True)
        self.assertEqual(res.returncode, 2, res.stdout)
        self.assertIn("control block", res.stdout)
