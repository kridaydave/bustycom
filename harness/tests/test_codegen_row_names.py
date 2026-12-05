"""Three counts of codegen rows, three names, three pattern sets.

D-13 was one name for two counts inside `experiments/frontend-1m`; D-17 was a
third count wearing the map's name inside the memory tier artifact. This test is
the thing that stops a fourth: it reads each producer's own set and asserts the
sets differ, that the counts they yield on one table differ, and that the names
they publish are distinct.

Run with the other self-checks: ./busty selftest
"""

import importlib.util
import json
import os
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXP = os.path.join(ROOT, "experiments", "frontend-1m")
sys.path.insert(0, ROOT)

from harness.core import probes  # noqa: E402


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _row(name):
    return 'time: {"pass": "%s", "time": 0.1, "rss_start": 1, "rss_end": 2}' % name


class CodegenRowNamesTest(unittest.TestCase):
    def test_the_producers_carry_the_same_sets(self):
        arms = _load("fe_arms", os.path.join(EXP, "scripts", "arms.py"))
        cut = _load("capture_cut", os.path.join(EXP, "scripts", "capture_cut.py"))
        self.assertEqual(tuple(arms.CODEGEN_ROWS_IN_TABLE),
                         tuple(probes.CODEGEN_ROWS_IN_TABLE),
                         "the front-end arms count a different set from the harness")
        self.assertEqual(tuple(cut.CODEGEN_ROWS_IN_TABLE),
                         tuple(probes.CODEGEN_ROWS_IN_TABLE),
                         "the capture control counts a different set from the map")
        self.assertEqual(tuple(cut.BOUNDARY_ROWS),
                         tuple(probes.CODEGEN_BOUNDARY_ROWS))

    def test_the_three_sets_are_distinct(self):
        table = set(probes.CODEGEN_ROWS_IN_TABLE)
        boundary = set(probes.CODEGEN_BOUNDARY_ROWS)
        crate = {probes.CODEGEN_CRATE_ROW}
        self.assertLess(boundary, table, "the boundary rows must be part of the table set")
        self.assertLess(crate, boundary, "the single row must be one of the boundaries")
        self.assertEqual(len(table - boundary), 3,
                         "the five-name set and the two-row set collapsed into one")
        self.assertEqual(len(boundary - crate), 1)

    def test_one_table_reads_three_different_counts(self):
        cut = _load("capture_cut", os.path.join(EXP, "scripts", "capture_cut.py"))
        table = "\n".join(_row(n) for n in probes.CODEGEN_ROWS_IN_TABLE) + "\n" + _row("total")
        counts = cut.parse(table)
        self.assertEqual(counts["codegen_rows_in_table"], 5)
        self.assertEqual(counts["codegen_boundary_rows"], 2)
        crate_rows = sum(1 for name in probes.CODEGEN_ROWS_IN_TABLE
                         if name == probes.CODEGEN_CRATE_ROW)
        self.assertEqual(crate_rows, 1)
        # The memory probe records exactly that one row per table, so its count is
        # the single-row one and its field must not wear the map's name.
        with open(os.path.join(ROOT, "scripts", "memory_tiers.py")) as f:
            source = f.read()
        self.assertIn('"codegen_crate_rows_in_table"', source)
        self.assertNotIn('"codegen_rows_in_table"', source,
                         "the memory tier artifact publishes the map's field name for a "
                         "single-row count")
        with open(os.path.join(ROOT, "harness", "core", "runner.py")) as f:
            runner = f.read()
        self.assertIn('"codegen_crate_rows":', runner,
                      "the probe records its rows under a name that says which they are")
        self.assertNotIn('"codegen_rows":', runner,
                         "a bare `codegen_rows` key in the probe is the D-17 defect again")

    def test_the_map_artifact_carries_the_name_it_means(self):
        with open(os.path.join(EXP, "capture-cut-500k.json")) as f:
            art = json.load(f)
        self.assertEqual(sorted(art["patterns"]["codegen_rows_in_table"]),
                         sorted(probes.CODEGEN_ROWS_IN_TABLE))
        self.assertEqual(sorted(art["patterns"]["codegen_boundary_rows"]),
                         sorted(probes.CODEGEN_BOUNDARY_ROWS))


if __name__ == "__main__":
    unittest.main()
