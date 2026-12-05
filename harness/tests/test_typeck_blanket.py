"""`experiments/typeck-blanket` publishes numbers, so they are checked like published ones.

The experiment prices the one case `docs/typeck-per-item.md` §2 named and could not measure: a
crate whose trait has a blanket impl, so that every concrete impl of it is paired with the
blanket impl and E0119's cross-product is not zero. Its artifact (`artifact.json`) and its
README block are rendered from the committed cells by `scripts/build.py`; this module re-derives
both and fails when either moves.

It also checks the things that make the ladder mean anything:

* the three arms at a rung are the same crate except for the blanket impl -- same line count,
  same concrete impl count -- so a delta between them is a delta between pairings;
* `nb` has no pairs and `bl`/`blx` have exactly one per concrete impl;
* `blx` emitted one E0119 per concrete impl in every round, which is the whole point of that
  arm and a condition `sweep.py` also enforces at measurement time;
* the paired delta the block prints is the median of the per-round deltas the cells hold, not
  the difference of two medians;
* an edited figure in the block fails.

Run with the other self-checks: ./busty selftest
"""

import importlib.util
import json
import os
import re
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "typeck-blanket")
ARTIFACT = os.path.join(EXP, "artifact.json")
README = os.path.join(EXP, "README.md")
CELLS = os.path.join(EXP, "cells")


def _build():
    spec = importlib.util.spec_from_file_location("tb_build", os.path.join(EXP, "scripts",
                                                                          "build.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


BUILD = _build()


def load(path):
    with open(path) as f:
        return json.load(f)


def readme():
    with open(README) as f:
        return f.read()


def block(doc):
    head = doc.split(BUILD.BEGIN)
    if len(head) != 2:
        raise AssertionError("README.md has no claims marker")
    return BUILD.BEGIN + head[1].split(BUILD.END)[0] + BUILD.END


class TypeckBlanketTest(unittest.TestCase):
    def test_the_artifact_rederives_from_the_cells(self):
        committed = load(ARTIFACT)
        self.assertEqual(committed, json.loads(json.dumps(BUILD.build(CELLS))))

    def test_the_readme_block_is_the_rendered_one(self):
        doc = readme()
        self.assertEqual(block(doc), BUILD.readme_block(load(ARTIFACT)))

    def test_one_edited_figure_fails_the_check(self):
        doc = readme()
        good = block(doc)
        rendered = BUILD.readme_block(load(ARTIFACT))
        self.assertEqual(good, rendered)
        cells = re.findall(r"\|[^|\n]*\|", good)
        self.assertGreater(len(cells), 10)
        ladder = load(ARTIFACT)["ladder"]
        for rung in ladder:
            mutated = rendered.replace(
                "| %d |" % rung["lines"], "| %d |" % (rung["lines"] + 1), 1)
            self.assertNotEqual(mutated, rendered)
            self.assertNotEqual(mutated, good)
        # one cell of the ladder, edited by 0.01 MiB, must change the block
        first = "%.2f" % ladder[0]["nb_mib"]
        mutated = rendered.replace(first, "%.2f" % (ladder[0]["nb_mib"] + 0.01), 1)
        self.assertNotEqual(mutated, rendered)

    def test_the_arms_at_a_rung_are_one_crate_but_the_prelude(self):
        """Same lines, same concrete impls, same tree but the one file: the delta is the pairing."""
        art = load(ARTIFACT)
        for rung in art["ladder"]:
            arms = [c for c in art["cells"] if c["lines"] == rung["lines"]]
            self.assertGreaterEqual(len(arms), 2)
            self.assertIn("nb", [a["arm"] for a in arms])
            self.assertIn("bl", [a["arm"] for a in arms])
            for key in ("lines", "concrete_impls"):
                self.assertEqual(len({a[key] for a in arms}), 1, "%s differs at %d" % (key, rung["lines"]))
            self.assertEqual(len({a["tree_digest"] for a in arms}), len(arms))
            self.assertEqual(len({a["prelude_sha256"] for a in arms}), len(arms))
            # the crate with its prelude removed is the same bytes in all three: the arms
            # differ in `src/prelude.rs` and nowhere else
            self.assertEqual(len({a["code_sha256"] for a in arms}), 1)

    def test_the_pair_counts_are_the_crate_s_impls(self):
        art = load(ARTIFACT)
        for rung in art["ladder"]:
            self.assertEqual(rung["pairs"], rung["concrete_impls"])
            arms = {c["arm"]: c for c in art["cells"] if c["lines"] == rung["lines"]}
            # `blanket_impls` is the tested trait's: `nb`'s blanket impl is for `Marker`
            self.assertEqual(arms["nb"]["pairs"], 0)
            self.assertEqual(arms["nb"]["blanket_impls"], 0)
            self.assertEqual(arms["bl"]["blanket_impls"], 1)

    def test_blx_emitted_one_e0119_per_concrete_impl_every_round(self):
        art = load(ARTIFACT)
        seen = 0
        for cell in art["cells"]:
            want = cell["concrete_impls"] if cell["arm"] == "blx" else 0
            for got in cell["e0119"]:
                self.assertEqual(got, want, "%s round: %r" % (cell["cell"], cell["e0119"]))
            seen += 1
        self.assertGreater(seen, 0)

    def test_the_published_delta_is_the_median_of_the_paired_rounds(self):
        art = load(ARTIFACT)
        for rung in art["ladder"]:
            deltas = rung["pair_deltas_mib"]
            self.assertEqual(len(deltas), rung["rounds"])
            med = sorted(deltas)[len(deltas) // 2] if len(deltas) % 2 else \
                (sorted(deltas)[len(deltas) // 2 - 1] + sorted(deltas)[len(deltas) // 2]) / 2.0
            self.assertAlmostEqual(rung["pair_term_mib"], round(med, 4), places=4)
            self.assertEqual(rung["kb_per_pair"],
                             round(rung["pair_term_mib"] * 1024.0 / rung["pairs"], 3))

    def test_the_pair_term_does_not_track_the_pair_count(self):
        """The directory's headline: a per-pair rate would make the term rise with the pairs.

        The check is the one the prose makes: the largest rung has more pairs than the smallest
        and a smaller pair term. If a future re-measurement made that false, the block's
        sentence and this test would have to move together.
        """
        art = load(ARTIFACT)
        device = [r for r in art["ladder"] if r["host"] == art["ladder"][0]["host"]]
        self.assertGreaterEqual(len(device), 2)
        low, high = device[0], device[-1]
        self.assertGreater(high["pairs"], low["pairs"])
        self.assertLess(high["pair_term_mib"], low["pair_term_mib"])

    def test_an_empty_cell_set_is_not_a_measurement(self):
        with self.assertRaises(SystemExit):
            BUILD.build(os.path.join(ROOT, "experiments", "does-not-exist"))

    def test_the_pair_term_is_not_called_fixed(self):
        """Five rungs whose term swings 6.5-14.5 MiB do not support the word "fixed"."""
        flat = " ".join(readme().split())
        for phrase in ("a fixed few megabytes", "fixed few megabytes"):
            self.assertNotIn(phrase, flat)
        self.assertIn("bounded, not proportional to the pairs", flat)

    def test_the_block_carries_its_basis(self):
        text = block(readme())
        for word in ("measured", "judgement", "derived"):
            self.assertIn(word, text, word)


if __name__ == "__main__":
    unittest.main()
