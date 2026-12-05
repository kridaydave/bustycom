"""The AST window's split is a published block, so it is checked like one.

`experiments/ast-window/split.json` is re-derived here from the committed arms,
and the README's block is re-rendered from it. A number that moves in the arms
without moving in the artifact fails, and a number that moves in the artifact
without moving in the README fails. Every ratio the block prints is recomputed
from its two operands, so a hand-typed share cannot pass.

Run with the other self-checks: ./busty selftest
"""

import argparse
import importlib.util
import json
import os
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "ast-window")


def _module():
    spec = importlib.util.spec_from_file_location(
        "ast_window_split", os.path.join(EXP, "scripts", "split.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _arms(rung, rep=False):
    path = os.path.join(EXP, "rep" if rep else "", "arms-%d.json" % rung)
    return "%d=%s" % (rung, path)


def _build(rungs=("100000", "250000", "500000")):
    mod = _module()
    args = argparse.Namespace(
        arms=[_arms(int(r)) for r in rungs],
        rep=[_arms(int(r), rep=True) for r in rungs if r == "100000"],
        anchor=os.path.join(ROOT, "experiments", "frontend-1m", "arms-1000000.json"),
        census_1m=os.path.join(EXP, "census-1000000.json"),
        out=EXP, check=False)
    return mod.build(args)


def _committed():
    with open(os.path.join(EXP, "split.json")) as f:
        return json.load(f)


class AstWindowTest(unittest.TestCase):
    def test_split_rederives_from_the_arms(self):
        self.assertEqual(json.loads(json.dumps(_build())), _committed())

    def test_a_moved_window_fails_the_check(self):
        with open(os.path.join(EXP, "arms-100000.json")) as f:
            arms = json.load(f)
        table = arms["cells"]["base"]["passes"]["rows"]
        moved = False
        for row in table:
            if row["pass"] == "macro_expand_crate":
                row["rss_end_kb"] += 8192
                moved = True
        self.assertTrue(moved, "no expand boundary to move")
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(arms, f)
            path = f.name
        try:
            mod = _module()
            args = argparse.Namespace(
                arms=["100000=%s" % path] + [_arms(int(r)) for r in ("250000", "500000")],
                rep=[_arms(100000, rep=True)], anchor=os.path.join(
                    ROOT, "experiments", "frontend-1m", "arms-1000000.json"),
                census_1m=os.path.join(EXP, "census-1000000.json"), out=EXP, check=False)
            self.assertNotEqual(json.loads(json.dumps(mod.build(args))), _committed())
        finally:
            os.unlink(path)

    def test_an_empty_grid_is_not_a_measurement(self):
        mod = _module()
        args = argparse.Namespace(arms=[], rep=[], anchor="", census_1m="", out=EXP,
                                  check=False)
        with self.assertRaises(SystemExit) as ctx:
            mod.build(args)
        self.assertIn("empty grid", str(ctx.exception.code))

    def test_a_missing_cell_fails(self):
        with open(os.path.join(EXP, "arms-100000.json")) as f:
            arms = json.load(f)
        del arms["cells"]["pad"]
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            json.dump(arms, f)
            path = f.name
        try:
            mod = _module()
            args = argparse.Namespace(
                arms=["100000=%s" % path] + [_arms(int(r)) for r in ("250000", "500000")],
                rep=[_arms(100000, rep=True)], anchor=os.path.join(
                    ROOT, "experiments", "frontend-1m", "arms-1000000.json"),
                census_1m=os.path.join(EXP, "census-1000000.json"), out=EXP, check=False)
            with self.assertRaises(SystemExit) as ctx:
                mod.build(args)
            self.assertIn("pad", str(ctx.exception.code))
        finally:
            os.unlink(path)

    def test_every_readme_block_is_rendered_from_the_artifact(self):
        mod = _module()
        committed = _committed()
        with open(os.path.join(EXP, "README.md")) as f:
            readme = f.read()
        for name, render in (("composition", mod.render_composition),
                             ("levers", mod.render_levers),
                             ("controls", mod.render_controls),
                             ("residency", mod.render_residency)):
            rendered = render(committed).strip()
            self.assertTrue(rendered, "the %s renderer produced nothing" % name)
            self.assertIn(rendered, readme,
                          "the README's %s block is not split.json's %s block" % (name, name))

    def test_a_moved_component_fails_the_render(self):
        mod = _module()
        committed = _committed()
        moved = json.loads(json.dumps(committed))
        moved["window_1m"]["rows"][0]["mb"] += 1.0
        self.assertNotIn(mod.render_composition(moved).strip(),
                         mod.render_composition(committed).strip())

    def test_a_moved_allocator_row_fails_the_check(self):
        # The allocator table is inside the claims block; a moved number there has
        # to fail the gate CI actually runs, not only split.py --check.
        mod = _module()
        committed = _committed()
        self.assertIn("against `base`", mod.render_controls(committed))
        moved = json.loads(json.dumps(committed))
        rung = sorted(moved["rungs"])[0]
        self.assertIn("malloc-trim", moved["rungs"][rung]["cells"])
        moved["rungs"][rung]["cells"]["malloc-trim"]["window_mb"] -= 0.5
        self.assertNotIn(mod.render_controls(moved).strip(),
                         mod.render_controls(committed).strip())

    def test_a_count_denominator_is_not_printed_as_bytes(self):
        # A count of names, attribute nodes, expansions or nodes is not a byte.
        mod = _module()
        rendered = mod.render_levers(_committed())
        for row in rendered.splitlines():
            if not row.startswith("| "):
                continue
            cells = [c.strip() for c in row.strip("|").split("|")]
            if len(cells) < 4 or cells[1] in ("rung", "---"):
                continue
            self.assertRegex(cells[3], r"^[\d,]+ (attribute nodes|distinct names|"
                                       r"distinct-text bytes|expansions|nodes|"
                                       r"source bytes)$",
                             "a denominator carries a unit that is not what it counts: %r"
                             % cells[3])

    def test_every_published_share_is_the_two_operands_on_the_row(self):
        # Every row prints a value and a share, and the share is the value over
        # the window in the same unit. A range row prints both ends, so a reader
        # can redo the division without asking which number was used.
        mod = _module()
        committed = _committed()
        window = committed["window_1m"]["window_mb"]
        rendered = mod.render_composition(committed)
        for row in committed["window_1m"]["rows"]:
            if "mb_low" in row:
                self.assertLessEqual(row["mb_low"], row["mb_high"])
                share = "%.1f-%.1f%%" % (100.0 * row["mb_low"] / window,
                                         100.0 * row["mb_high"] / window)
                self.assertIn(share, rendered,
                              "the %s row prints a share its own operands do not give"
                              % row["component"].strip())
            else:
                self.assertIn("%.1f%%" % (100.0 * row["mb"] / window), rendered)

    def test_every_rung_names_its_noise(self):
        for rung in ("100000", "250000", "500000"):
            run = _committed()["rungs"][rung]
            self.assertIn("level", run["noise"])
            self.assertIn("claimable", run["noise"])
            self.assertTrue(run["cells"], "rung %s measured nothing" % rung)
            for name, cell in run["cells"].items():
                self.assertIsNotNone(cell["node_count"], "%s/%s has no node count" % (rung, name))
                self.assertGreater(cell["window_mb"], cell["nodes_mb"],
                                   "%s/%s: the window is smaller than its node row" % (rung, name))

    def test_the_composition_reconciles_to_the_window(self):
        # Nodes + source + names + attributes + backing must be the window at both
        # ends of the attribute range: a split that does not close is not a split.
        comp = _committed()["window_1m"]
        rows = {r["component"].strip(): r for r in comp["rows"]}
        nodes = rows["AST node structs"]["mb"]
        source = rows["source text resident in the window"]["mb"]
        names = rows["interned identifier and attribute text"]["mb"]
        attrs = rows["attribute token streams"]
        backing = rows["container and allocator backing for those nodes"]
        self.assertAlmostEqual(nodes + source + names + attrs["mb_low"] + backing["mb_high"],
                               comp["window_mb"], delta=0.5,
                               msg="the low attribute end does not close to the window")
        self.assertAlmostEqual(nodes + source + names + attrs["mb_high"] + backing["mb_low"],
                               comp["window_mb"], delta=0.5,
                               msg="the high attribute end does not close to the window")

    def test_the_1m_anchor_is_the_front_end_maps_own_row(self):
        with open(os.path.join(ROOT, "experiments", "frontend-1m", "arms-1000000.json")) as f:
            arms = json.load(f)
        stats = arms["arms"]["frontend_no_profile"]["input_stats"]["ast_post"]
        comp = _committed()["window_1m"]["anchor"]
        self.assertAlmostEqual(comp["nodes_mb"], round(stats["total_bytes"] / 1048576.0, 2),
                               places=2)
        self.assertEqual(comp["node_count"], stats["total_items"])

    def test_the_spread_is_recorded_where_a_delta_is_claimed(self):
        committed = _committed()
        self.assertIn("100000", committed["spreads"])
        for cell, movement in committed["spreads"]["100000"].items():
            self.assertGreaterEqual(movement, 0.0)
        lever = committed["levers"]["nesting_shape"]
        self.assertIn("repeat_spread_mb", lever)
        self.assertIn(lever["status"], ("measured", "at_noise"))


if __name__ == "__main__":
    unittest.main()
