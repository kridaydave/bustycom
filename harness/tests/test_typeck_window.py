"""The typeck split is a published block, so it is checked like one.

`experiments/typeck-window/split.json` is re-derived here from the committed
cells, and the block the README prints is re-rendered from it. A number that
moves in a cell without moving in the artifact fails, a number that moves in the
artifact without moving in the README fails, and a number printed outside the
rendered block fails because no check reads those.

The generator is checked too, because the split is only a split of the crate the
repository's own fixture defines: `base` must be the fixture byte for byte, every
knob must land exactly once per body, and `pad` must add lines without adding a
node.

Run with the other self-checks: ./busty selftest
"""

import argparse
import contextlib
import importlib.util
import io
import json
import os
import re
import shutil
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "typeck-window")
SCRIPTS = os.path.join(EXP, "scripts")
CELLS = EXP
CELL_DIR = os.path.join(EXP, "cells")

# Every number this README is not allowed to publish outside the block: digits or
# number words, then up to two words, then a unit, a ratio or a fraction. Case
# insensitive, because "Twenty MB" opens a sentence and is the same number.
NUMBER_PATTERN = re.compile(
    r"(?:\d[\d,.]*|\b(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|"
    r"thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|"
    r"fifty|sixty|seventy|eighty|ninety|hundred|thousand|dozen)\b)"
    r"\s*(?:[A-Za-z]+\s+){0,2}"
    r"(?:MB|kB|GB|B/node|%|percent|per cent|times|fold|x|quarters?|thirds?|fifths?|"
    r"halves?|tenths?)", re.IGNORECASE)


def _quiet(fn, *a, **kw):
    """The generators print one JSON object per run; a selftest run keeps stdout clean."""
    with contextlib.redirect_stdout(io.StringIO()):
        return fn(*a, **kw)


def _module(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(SCRIPTS, name + ".py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _build(cells=CELLS):
    mod = _module("split")
    args = argparse.Namespace(cells=cells, map=mod.MAP, store=mod.STORE, out=EXP,
                              rung=100000, check=False, text=False)
    return mod.build(args)


def _committed():
    with open(os.path.join(EXP, "split.json")) as f:
        return json.load(f)


class TypeckWindowTest(unittest.TestCase):
    def test_split_rederives_from_the_committed_cells(self):
        self.assertEqual(_build(), _committed())

    def test_a_moved_window_changes_the_split(self):
        # The composition is built from differences, so a moved arm has to move a
        # component: this edits the `types` arm, which the interning row is made of.
        target = os.path.join(CELL_DIR, "100k-types-k16-nt.json")
        if not os.path.exists(target):
            self.skipTest("no no-trim types arm committed")
        with open(target) as f:
            cell = json.load(f)
        for rep in cell["reps"]:
            for row in rep["pass_table"]:
                if row["pass"] == "type_check_crate":
                    row["rss_end_kb"] += 40 * 1024
        with tempfile.TemporaryDirectory() as tmp:
            os.makedirs(os.path.join(tmp, "cells"))
            for name in os.listdir(CELL_DIR):
                if name.endswith(".json"):
                    with open(os.path.join(CELL_DIR, name)) as f:
                        data = json.load(f)
                    if data["label"] == cell["label"]:
                        data = cell
                    with open(os.path.join(tmp, "cells", name), "w") as f:
                        json.dump(data, f)
            changed = _build(tmp)
        key = "of which distinct generic instantiations"
        moved = [r for r in changed["composition"] if r["component"] == key]
        before = [r for r in _committed()["composition"] if r["component"] == key]
        self.assertEqual(len(moved), 1, "the interning row has to be in the composition")
        self.assertNotEqual(moved[0]["mb"], before[0]["mb"])

    def test_every_readme_block_is_rendered_from_the_artifact(self):
        mod = _module("split")
        with open(os.path.join(EXP, "README.md")) as f:
            want = mod.block(f.read())
        self.assertIsNotNone(want, "README has no rendered block")
        self.assertEqual(want, mod.render(_committed()))

    def test_no_published_number_sits_outside_the_block(self):
        # A claims check over part of a document is greener than the truth: every
        # number this README publishes has to be inside the block that is checked.
        # The scan is case-insensitive because a sentence-initial "Twenty MB" is the
        # same number as "twenty MB", and the units are case-bearing on their own.
        mod = _module("split")
        with open(os.path.join(EXP, "README.md")) as f:
            text = f.read()
        got = mod.block(text)
        self.assertIsNotNone(got)
        outside = text.replace(got, "")
        outside = re.sub(r"```.*?```", "", outside, flags=re.S)
        outside = re.sub(r"`[^`]*`", "", outside)
        outside = re.sub(r"\[[^\]]*\]\([^)]*\)", "", outside)
        bad = NUMBER_PATTERN.findall(outside)
        self.assertEqual(bad, [], "numbers published outside the rendered block: %r" % bad)
        for probe in ("Twenty MB", "Four times", "Three quarters", "One and a third",
                      "The arm adds 5 kB", "4 GB", "73 B/node", "12.5 MB", "42.0%",
                      "Forty percent", "Seventeen kB per body", "19.3x"):
            self.assertRegex("A line. %s of the window." % probe, NUMBER_PATTERN,
                             "the gate misses a number: %s" % probe)

    def test_one_edited_published_number_fails_the_check(self):
        mod = _module("split")
        committed = _committed()
        with open(os.path.join(EXP, "README.md")) as f:
            text = f.read()
        got = mod.block(text)
        printed = "%s" % committed["composition"][0]["mb"]
        self.assertIn(printed, got, "the block does not print the first component")
        edited = text.replace(printed, "999.9", 1)
        self.assertNotEqual(edited, text)
        self.assertNotEqual(mod.block(edited), mod.render(committed))
        with tempfile.TemporaryDirectory() as tmp:
            with open(os.path.join(tmp, "README.md"), "w") as f:
                f.write(edited)
            with open(os.path.join(tmp, "split.json"), "w") as f:
                json.dump(committed, f)
            import contextlib
            import io
            with contextlib.redirect_stdout(io.StringIO()):
                rc = mod.main(["--cells", CELLS, "--out", tmp, "--check"])
            self.assertEqual(rc, 2)

    def test_the_composition_accounts_for_the_whole_window(self):
        committed = _committed()
        # the `of which` rows are nested inside `the type checker on bodies`
        parts = sum(r["mb"] for r in committed["composition"]
                    if not r["component"].startswith("of which"))
        self.assertAlmostEqual(parts, committed["composition_total_mb"], delta=0.1)
        shares = sum(r["share_of_window"] for r in committed["composition"]
                     if not r["component"].startswith("of which"))
        self.assertAlmostEqual(shares, 100.0, places=0)

    def test_the_attribution_names_the_artifact_it_read(self):
        committed = _committed()
        for path in committed["inputs"].values():
            self.assertTrue(os.path.exists(os.path.join(ROOT, path)), path)
        with open(os.path.join(ROOT, committed["inputs"]["map"])) as f:
            fmap = json.load(f)
        key = [k for k in fmap["slopes"] if k.startswith("type checking")][0]
        self.assertEqual(committed["attribution_1m"]["window_mb_1m"],
                         fmap["slopes"][key]["mb_by_lines"]["1000000"])
        # every rung of the map's typeck series is in the published ladder
        for rung in fmap["slopes"][key]["mb_by_lines"]:
            self.assertIn(int(rung), [r["lines"] for r in committed["ladder"]])

    def test_the_base_arm_is_the_repository_fixture_byte_for_byte(self):
        mod = _module("gen_variant")
        sys.path.insert(0, ROOT)
        from harness.core import fixture
        with tempfile.TemporaryDirectory() as tmp:
            here = os.path.join(tmp, "gen")
            there = os.path.join(tmp, "fixture")
            _quiet(mod.main, ["--lines", "20000", "--knob", "base", "--out", here])
            _quiet(fixture.generate, ROOT, None, lines=20000, dest_dir=there, leaf_items=8)
            self.assertEqual(mod.tree_digest(here), mod.tree_digest(there))

    def test_every_knob_lands_exactly_once_per_body(self):
        mod = _module("gen_variant")
        with tempfile.TemporaryDirectory() as tmp:
            for knob, k in (("pad", 4), ("ctrl", 4), ("infer", 4), ("types", 4), ("obl", 4)):
                tree = os.path.join(tmp, knob)
                _quiet(mod.main, ["--lines", "2000", "--knob", knob, "--k", str(k),
                                  "--out", tree])
                base = os.path.join(tmp, knob + "-base")
                _quiet(mod.main, ["--lines", "2000", "--knob", "base", "--out", base])
                bodies = mod.body_count(base)
                counted = mod.counts_of(tree)
                self.assertEqual(counted["bodies"], bodies)
                delta = mod.lines_of(tree) - mod.lines_of(base)
                # `obl` also writes its trait into the shared prelude, once.
                extra = len(mod.OBL_PRELUDE.splitlines()) if knob == "obl" else 0
                self.assertEqual(delta, k * bodies + extra,
                                 "%s added %d lines over %d bodies" % (knob, delta, bodies))
                if knob == "pad":
                    self.assertEqual(counted["statements"], mod.counts_of(base)["statements"])
            stub = os.path.join(tmp, "stub")
            _quiet(mod.main, ["--lines", "2000", "--knob", "stub", "--out", stub])
            self.assertEqual(mod.counts_of(stub)["bodies"], mod.body_count(stub))
            stubbed = 0
            for dirpath, _dirnames, filenames in os.walk(stub):
                for name in filenames:
                    if name.endswith(".rs"):
                        with open(os.path.join(dirpath, name)) as f:
                            stubbed += f.read().count("unimplemented!()")
            self.assertEqual(stubbed, mod.body_count(stub),
                             "every probe body has to be stubbed")

    def test_the_fingerprints_are_the_measured_crates(self):
        committed = _committed()
        for cell in committed["cells"]:
            if cell["knob"] == "base" and str(cell["lines"]) in committed["fingerprints"]:
                self.assertEqual(cell["tree_digest"],
                                 committed["fingerprints"][str(cell["lines"])])


if __name__ == "__main__":
    unittest.main()
