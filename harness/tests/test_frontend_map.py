"""The front-end 1M map is a published block, so it is checked like one.

`experiments/frontend-1m/map.json` is re-derived here from the committed arms
JSON, and the block the README prints is re-rendered from it. A number that
moves in the arms without moving in the artifact fails, and a number that moves
in the artifact without moving in the README fails: the block is checked against
the artifact it is rendered from, not against itself.

Run with the other self-checks: ./busty selftest
"""

import argparse
import importlib.util
import json
import os
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "frontend-1m")
TIERS = ("250000", "500000", "1000000")
ARMS = {tier: os.path.join(EXP, "arms-%s.json" % tier) for tier in TIERS}
AST_SPLIT = os.path.join(ROOT, "experiments", "ast-window", "split.json")


def _map_module():
    spec = importlib.util.spec_from_file_location(
        "frontend_map", os.path.join(EXP, "scripts", "map.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _args(arms=None, ast_window=None):
    return argparse.Namespace(arms=arms or ["%s=%s" % (tier, ARMS[tier]) for tier in TIERS],
                              store=os.path.join(EXP, "store-1m.json"),
                              baseline_logs=[os.path.join(ROOT, "experiments", "1m-baseline",
                                                          "logs", "04-1m-rlib-rep1.log"),
                                             os.path.join(ROOT, "experiments", "1m-baseline",
                                                          "logs", "04b-1m-rlib-rep2.log")],
                              ast_window=ast_window, out=EXP, check=False)


def _build(arms=None, ast_window=None):
    return _map_module().build(_args(arms, ast_window))


def _committed():
    with open(os.path.join(EXP, "map.json")) as f:
        return json.load(f)


class FrontendMapTest(unittest.TestCase):
    def test_map_rederives_from_the_arms(self):
        self.assertEqual(_build(), _committed())

    def test_a_moved_boundary_fails_the_check(self):
        with open(ARMS["1000000"]) as f:
            arms = json.load(f)
        table = arms["arms"]["frontend_no_profile"]["time_passes"]
        moved = False
        for row in table["rows"]:
            if row["pass"] == "MIR_borrow_checking":
                row["rss_end_kb"] += 65536
                moved = True
        self.assertTrue(moved, "no MIR row to move")
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(arms, f)
            path = f.name
        try:
            changed = _build(arms=["%s=%s" % (t, ARMS[t]) for t in TIERS[:-1]]
                             + ["1000000=%s" % path])
        finally:
            os.unlink(path)
        self.assertNotEqual(changed, _committed())

    def test_a_moved_ast_window_share_renames_the_residual_row(self):
        # The residual row's label is rendered from `experiments/ast-window/`, not
        # typed here: a share that moves there has to move the label, or the two
        # artifacts can disagree while this check stays green.
        with open(AST_SPLIT) as f:
            split = json.load(f)
        moved = False
        for row in split["window_1m"]["rows"]:
            if row["component"].strip() == "attribute token streams":
                row["mb_low"] += 20.0
                row["mb_high"] += 20.0
                moved = True
        self.assertTrue(moved, "no attribute row to move")
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(split, f)
            path = f.name
        try:
            changed = _build(ast_window=path)
        finally:
            os.unlink(path)
        before = [r["class"] for r in _committed()["rungs"]["1000000"]["rows"]]
        after = [r["class"] for r in changed["rungs"]["1000000"]["rows"]]
        self.assertNotEqual(before, after, "a moved ast-window share left the label where it was")

    def test_a_split_of_another_window_fails_the_build(self):
        # A label describing another window is worse than an old one: the build
        # refuses rather than rendering a composition that no longer reconciles
        # to this map's expand window.
        with open(AST_SPLIT) as f:
            split = json.load(f)
        split["window_1m"]["window_mb"] += 300.0
        split["window_1m"]["reconciles_low_mb"] += 300.0
        split["window_1m"]["reconciles_high_mb"] += 300.0
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(split, f)
            path = f.name
        try:
            with self.assertRaises(SystemExit):
                _build(ast_window=path)
        finally:
            os.unlink(path)

    def test_a_map_without_the_1m_arm_still_builds(self):
        # reproduce.sh documents TIERS="250000 500000" for a box that cannot hold
        # the 1M arm: that map renders the same 1M-composition label and cites the
        # same artifact, but has no 1M window of its own to reconcile against, so
        # the gate must not run there.
        built = _build(arms=["%s=%s" % (t, ARMS[t]) for t in TIERS[:2]])
        self.assertEqual(built["tiers"], [250000, 500000])

    def test_every_readme_block_is_rendered_from_the_artifact(self):
        # Three blocks, three renderers: the map, the slopes and the store
        # coverage. A check that re-renders only the first leaves the other two
        # free to drift, which is exactly what happened once.
        mod = _map_module()
        committed = _committed()
        with open(os.path.join(EXP, "README.md")) as f:
            readme = f.read()
        for name, render in (("map", mod.render_table),
                             ("slopes", mod.render_slopes),
                             ("coverage", mod.render_coverage)):
            self.assertIn(render(committed).strip(), readme,
                          "the README's %s block is not map.json's %s block"
                          % (name, name))

    def test_the_block_names_every_artifact_it_is_rendered_from(self):
        with open(os.path.join(EXP, "README.md")) as f:
            readme = f.read()
        for name in ("arms-250000.json", "arms-500000.json", "arms-1000000.json",
                     "store-1m.json", "capture-cut-500k.json", "ast-window/split.json"):
            self.assertIn(name, readme, "the README does not name %s" % name)

    def test_a_moved_slope_or_coverage_number_fails(self):
        committed = _committed()
        mod = _map_module()
        blocks = [mod.render_slopes(committed), mod.render_coverage(committed)]
        self.assertTrue(all(blocks), "a renderer produced nothing")
        moved = json.loads(json.dumps(committed))
        top = moved["slopes"]["MIR build and borrow checking: bodies, CFGs, borrow sets"]
        top["mb_per_mloc"] += 1.0
        self.assertNotIn(mod.render_slopes(moved).strip(), mod.render_slopes(committed).strip())

    def test_the_ledger_reconciles_to_the_peak(self):
        for tier in TIERS:
            run = _committed()["rungs"][tier]
            self.assertAlmostEqual(run["sum_of_live_rows_mb"],
                                   run["pre_codegen_peak_mb"], delta=0.5,
                                   msg="%s: the live rows do not sum to the peak, so a "
                                       "window is missing from the map" % tier)

    def test_the_table_that_decides_this_is_complete(self):
        for tier in TIERS:
            table = _committed()["rungs"][tier]["pass_table"]
            self.assertEqual(table["rows_present"], table["rows_in_file"],
                             "%s: a row in the file was not parsed" % tier)
            self.assertGreater(table["codegen_rows_in_table"], 0,
                               "%s: the table stopped before codegen" % tier)


def _capture_cut_module():
    spec = importlib.util.spec_from_file_location(
        "capture_cut", os.path.join(EXP, "scripts", "capture_cut.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class CaptureCutTest(unittest.TestCase):
    """The capture control's two counts, and the name each one carries.

    D-13: the artifact called the two-row count `codegen_rows` under the same
    name the map spells `codegen_rows_in_table` for a five-name set, so the file
    read 2 where the map read 4. One name per pattern set, asserted here.
    """

    TABLE = "\n".join(
        'time: {"pass": "%s", "time": 0.1, "rss_start": 1, "rss_end": 2}' % name
        for name in ("codegen_crate", "codegen_to_LLVM_IR", "LLVM_passes",
                     "finish_ongoing_codegen", "drop_ast", "total"))

    def test_the_two_counts_are_two_pattern_sets(self):
        counts = _capture_cut_module().parse(self.TABLE)
        self.assertEqual(counts["rows"], 6)
        self.assertEqual(counts["codegen_rows_in_table"], 4)
        self.assertEqual(counts["codegen_boundary_rows"], 2,
                         "a table with LLVM_passes and finish_ongoing_codegen must not "
                         "read the same under both names")

    def test_the_artifact_carries_both_counts(self):
        with open(os.path.join(EXP, "capture-cut-500k.json")) as f:
            art = json.load(f)
        self.assertEqual(art["whole"]["codegen_rows_in_table"], 4)
        self.assertEqual(art["whole"]["codegen_boundary_rows"], 2)
        self.assertEqual(art["captured"]["codegen_rows_in_table"], 0)
        self.assertTrue(art["defect_visible"])
        mod = _capture_cut_module()
        self.assertEqual(sorted(art["patterns"]["codegen_rows_in_table"]),
                         sorted(mod.CODEGEN_ROWS_IN_TABLE))
        self.assertEqual(sorted(art["patterns"]["codegen_boundary_rows"]),
                         sorted(mod.BOUNDARY_ROWS))

    def test_the_same_name_means_the_same_count_in_the_map(self):
        with open(os.path.join(EXP, "capture-cut-500k.json")) as f:
            art = json.load(f)
        self.assertEqual(art["whole"]["codegen_rows_in_table"],
                         _committed()["rungs"]["500000"]["pass_table"]["codegen_rows_in_table"],
                         "the capture control and the map disagree on one 500k table's "
                         "codegen_rows_in_table")

    def test_the_readme_states_each_count_from_the_artifact(self):
        with open(os.path.join(EXP, "capture-cut-500k.json")) as f:
            art = json.load(f)
        with open(os.path.join(EXP, "README.md")) as f:
            readme = f.read()
        whole = art["whole"]
        self.assertIn(f"reads **{whole['codegen_rows_in_table']}** of these", readme,
                      "the README's codegen_rows_in_table count is not the artifact's")
        self.assertIn(f"The whole table reads **{whole['codegen_boundary_rows']}**",
                      readme,
                      "the README's codegen_boundary_rows count is not the artifact's")


if __name__ == "__main__":
    unittest.main()
