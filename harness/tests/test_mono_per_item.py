"""`docs/mono-per-item.md` is rendered from five artifacts, so it is checked like one.

The page answers what the 451.09 MB no-instance window is a walk over and what a
per-item pipeline would still hold. Every figure on it is interpolated by
`experiments/mono-window/scripts/per_item_doc.py`, and this file re-renders the
whole page from the artifacts and compares it character for character — a number
that moves in an arm, a split or a prototype's peak and not on the page fails here.

It also pins the two ways the page could go quietly wrong:

* a mutation test per artifact class, because a render that cannot move is not a
  check (the 1M census, the 12,000-root arms, and the split's own rows);
* the empty-census gate: an arm that reports zero mono items is a red measurement,
  and the page must refuse to render rather than print a rate over nothing.

Run with the other self-checks: ./busty selftest
"""

import importlib.util
import json
import os
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "mono-window")
PAGE = os.path.join(ROOT, "docs", "mono-per-item.md")


def _module():
    spec = importlib.util.spec_from_file_location(
        "per_item_doc", os.path.join(EXP, "scripts", "per_item_doc.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _page():
    with open(PAGE) as f:
        return f.read()


class MonoPerItemDocTest(unittest.TestCase):
    def test_the_page_rederives_from_the_artifacts(self):
        mod = _module()
        self.assertEqual(mod.page(mod.inputs()), _page())

    def test_moving_a_twelve_k_root_arm_moves_the_page(self):
        mod = _module()
        art = mod.inputs()
        for rep in art["body"]["cells"][1]["reps"]:
            rep["ledger"]["window_kb"] += 10000
        self.assertNotEqual(mod.page(art), _page())

    def test_moving_the_one_million_census_moves_the_page(self):
        """The per-item rate is window over census: a census that moves moves it."""
        mod = _module()
        art = mod.inputs()
        art["tier"]["arms"]["nongen"]["count"]["mono_items_total"] += 1000
        self.assertNotEqual(mod.page(art), _page())

    def test_moving_the_split_moves_the_page(self):
        mod = _module()
        art = mod.inputs()
        art["split"]["tiers"]["1000000"]["set_mb"] += 1.0
        self.assertNotEqual(mod.page(art), _page())

    def test_moving_the_prototype_index_moves_the_page(self):
        mod = _module()
        art = mod.inputs()
        one_m = [r for r in art["shape"]["summary"]["per_rung"] if r["tier"] == "1m"][0]
        one_m["index_bytes"] += 1000000
        self.assertNotEqual(mod.page(art), _page())

    def test_moving_the_llvm_feed_slope_moves_the_page(self):
        mod = _module()
        art = mod.inputs()
        art["feed"]["summary"]["slopes"]["feed"]["mib_per_kitem"] *= 2
        self.assertNotEqual(mod.page(art), _page())

    def test_moving_the_store_type_arena_moves_the_page(self):
        mod = _module()
        art = mod.inputs()
        art["store"]["point"]["type_arena_bytes"] += 1000000
        self.assertNotEqual(mod.page(art), _page())

    def test_a_control_that_is_not_the_sweep_tree_is_refused(self):
        mod = _module()
        real = mod._load

        def fake(*parts):
            if parts[-1] == "cells-12k.json":
                art = json.loads(json.dumps(real(*parts)))
                for cell in art["cells"]:
                    cell["fixture"]["tree_digest"] = "0" * 64
                return art
            return real(*parts)

        mod._load = fake
        try:
            with self.assertRaises(mod.Refused):
                mod.inputs()
        finally:
            mod._load = real

    def test_an_empty_census_is_refused(self):
        """A job that measures nothing is red: the page must not render a rate over 0."""
        mod = _module()
        real = mod._load

        def fake(*parts):
            if parts[-1] == "cells-tier-1000000.json":
                art = json.loads(json.dumps(real(*parts)))
                art["arms"]["nongen"]["count"]["mono_items_total"] = 0
                return art
            return real(*parts)

        mod._load = fake
        try:
            with self.assertRaises(mod.Refused):
                mod.inputs()
        finally:
            mod._load = real

    def test_every_rung_is_named_on_the_page(self):
        """A number without its rung is the defect this crew keeps catching."""
        page = _page()
        for rung in ("1,000,000 lines", "12,000 roots", "100k and 250k"):
            self.assertIn(rung, page)


if __name__ == "__main__":
    unittest.main()
