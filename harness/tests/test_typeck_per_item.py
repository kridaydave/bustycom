"""`docs/typeck-per-item.md` publishes derived numbers, so they are checked like published ones.

The note is a design note, and almost every figure in it is arithmetic on a committed artifact:
coherence's growth per impl comes from the typeck window's cells, the 1M share from `split.json`,
the store's rows from the 1M point of the real-source artifact, and the feed from the codegen
artifact. This module re-derives each of them from those files and fails if one moves in the note
without moving in the artifact behind it.

It also checks the one finding the note reports about the `stub` arm — that the arm's crate is
23,392 lines with no per-item impls, not 100,000 lines with the bodies stubbed — against the arm's
own cell, which carries both numbers.

Run with the other self-checks: ./busty selftest
"""

import json
import os
import re
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
NOTE = os.path.join(ROOT, "docs", "typeck-per-item.md")
CELLS = os.path.join(ROOT, "experiments", "typeck-window", "cells")
SPLIT = os.path.join(ROOT, "experiments", "typeck-window", "split.json")
MAP = os.path.join(ROOT, "experiments", "frontend-1m", "map.json")
REAL = os.path.join(ROOT, "harness", "tests", "fixtures", "claims", "real-source.json")
FEED = os.path.join(ROOT, "experiments", "codegen-feed", "results", "feed.json")

MIB = 1024.0
IMPLS_1M = 31920  # the tier's 3,192 items at 100k, ten times; the store's real 1M ingest counts 31,986


def load(path):
    with open(path) as f:
        return json.load(f)


def text():
    with open(NOTE) as f:
        return f.read()


def coherence_mib(cell):
    """`coherence_checking`'s own window in MiB: the median over the cell's reps."""
    vals = []
    for rep in cell["reps"]:
        rows = {r["pass"]: r for r in rep["pass_table"]}
        row = rows.get("coherence_checking")
        if row:
            vals.append((row["rss_end_kb"] - row["rss_start_kb"]) / MIB)
    vals.sort()
    n = len(vals)
    return vals[n // 2] if n % 2 else (vals[n // 2 - 1] + vals[n // 2]) / 2.0


def rungs():
    """The three device rungs the note's per-impl ladder rests on."""
    out = []
    for name, allocator in (("50k-base-nt.json", "no-trim"),
                            ("100k-base-nt.json", "no-trim"),
                            ("250k-base.json", "default")):
        cell = load(os.path.join(CELLS, name))
        bodies = (cell.get("gen") or {}).get("counts", {}).get("bodies")
        coh = coherence_mib(cell)
        out.append({"cell": name, "allocator": allocator, "impls": bodies,
                    "coherence_mib": coh, "kb_per_impl": coh * 1024.0 / bodies})
    return out


def fit(points):
    xs = [p["impls"] for p in points]
    ys = [p["coherence_mib"] for p in points]
    n = len(xs)
    mx, my = sum(xs) / n, sum(ys) / n
    slope = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sum((x - mx) ** 2 for x in xs)
    return slope, my - slope * mx


def store_rows():
    """The flat store's seven 1M rows, decimal MB, as the note's 84.10 is built."""
    point = [p for p in load(REAL)["points"] if p.get("lines") == 1000000][0]
    rows = [point["files_bytes"], point["body_arena_bytes"], point["hir_arena_bytes_scaled"],
            point["type_arena_bytes"], point["preds_bytes"], point["def_index_bytes"],
            point["strings_bytes"]]
    return [round(b / 1e6, 2) for b in rows], point


def feed_mib():
    """The per-item feed's 250k peak, MiB, from the artifact's own per-rung summary."""
    summary = load(FEED)["summary"]["per_rung"]
    rung = ([r for r in summary if r.get("lines") == 250000] or [summary[1]])[0]
    return rung["feed_peak_mib"]


TOKEN = re.compile(r"(?<![\w.])(\d[\d,]*(?:\.\d+)?)\s?(MB|MiB|kB|%|×|B)")
CELL = re.compile(r"\|[^|\n]*\|\s*[*`]*\s*(\d[\d,]*(?:\.\d+)?)\s*[*`]*\s*\|")


def figures(doc):
    """Every number in the note that carries a unit or sits in a table cell, as a set.

    A figure edited anywhere leaves the set, which is what makes this a gate rather than a
    transcription: `check_figures` rebuilds the allowed values from the artifacts.
    """
    return sorted({m.group(0) for m in TOKEN.finditer(doc)} | {m.group(1) for m in CELL.finditer(doc)})


def check_figures(doc):
    """Every figure the note publishes. Raises AssertionError when one does not match its artifact."""
    window = load(SPLIT)["attribution_1m"]["window_mb_1m"]
    carried = load(SPLIT)["attribution_1m"]["parts"][0]["mb"]
    share = load(SPLIT)["composition"][0]["share_of_window"]
    pts = rungs()
    per_impl = [round(p["kb_per_impl"], 1) for p in pts]
    slope, intercept = fit(pts)
    ladder = {r["lines"]: r for r in load(SPLIT)["ladder"]}
    ratio = ladder[250000]["window_mb"] / ladder[250000]["map_mb"]
    predicted = intercept + slope * IMPLS_1M
    rescaled = predicted / ratio
    s2, a2 = fit(pts[:2])
    held = 100.0 * (a2 + s2 * pts[2]["impls"] - pts[2]["coherence_mib"]) / pts[2]["coherence_mib"]
    rows, point = store_rows()
    total = round(sum(rows), 2)
    feed = feed_mib()
    feed_mb = round(feed * 1.048576, 2)
    both = round(total + feed_mb, 2)
    left = round(150.0 - both, 2)
    stub = load(os.path.join(CELLS, "100k-stub-nt.json"))

    # the derived figures, re-read from their artifacts
    if round(window, 1) != 659.4:
        raise AssertionError("the map's 1M window moved: %r" % window)
    if round(share, 1) != 42.0:
        raise AssertionError("coherence's share moved: %r" % share)
    if round(carried, 1) != 276.9:
        raise AssertionError("the carried 1M coherence moved: %r" % carried)
    if [p["impls"] for p in pts] != [1592, 3192, 7992]:
        raise AssertionError("a rung's item count moved: %r" % [p["impls"] for p in pts])
    if [round(p["coherence_mib"], 2) for p in pts] != [28.64, 49.65, 121.56]:
        raise AssertionError("a rung's coherence window moved: %r" % [p["coherence_mib"] for p in pts])
    if per_impl != [18.4, 15.9, 15.6]:
        raise AssertionError("the per-impl ladder moved: %r" % per_impl)
    if round(predicted, 1) != 471.2 or round(rescaled, 1) != 299.3 or round(ratio, 3) != 1.574:
        raise AssertionError("a route to 1M moved: %r %r %r" % (predicted, rescaled, ratio))
    if round(held, 1) != -7.3:
        raise AssertionError("the held-out residual moved: %r" % held)
    if rows != [0.07, 9.13, 52.18, 3.41, 0.0, 14.0, 5.31]:
        raise AssertionError("the store's 1M rows moved: %r" % rows)
    if round(feed, 3) != 62.219:
        raise AssertionError("the feed's 250k peak moved: %r" % feed)
    if (total, feed_mb, both, left) != (84.10, 65.24, 149.34, 0.66):
        raise AssertionError("the headroom arithmetic moved: %r" % ((total, feed_mb, both, left),))
    if point["counts"]["items"] != 181069 or point["counts"]["impls"] != 31986:
        raise AssertionError("the store's 1M counts moved")
    if point["store"]["types"] != 63982:
        raise AssertionError("the store's 1M type count moved")
    if stub["gen"]["lines"] != 23392 or stub["reps"][0]["input_stats"]["classes"]["Item"] != 7309:
        raise AssertionError("the stub arm's own counts moved")

    # No figure outside the artifacts' values, so a cell edited anywhere in the note fails. Every
    # value below is either read from an artifact at the top of this function, or one of the
    # judgement rows the note names as judgement: the §2 per-structure bytes (R1-R5), their sums
    # (3.4 / 7.2 / 9.1 / 6.8 / 12.5 MB), the upstream 16 B SimplifiedType key, and the two measured
    # rates the 57x is computed from (3.11 kB per instantiation, 54.5 B per type).
    values = [window, share, carried, pts[0]["coherence_mib"], pts[1]["coherence_mib"],
              pts[2]["coherence_mib"], per_impl[0], per_impl[1], per_impl[2], slope * 1024.0,
              slope * IMPLS_1M + intercept, intercept, rescaled, ratio * 100.0, ratio,
              ladder[250000]["map_mb"], ladder[250000]["window_mb"], total, feed, feed_mb, both,
              left, 150, 181069, 31986, 63982, 23392, 7309, 12.21, 3.41, 18.03, 56.2, 3.49,
              194.3, 97.0, 276.9, 1.03, 1.9, 0.3, 0.4, 0.8, 1.9, 2.7, 3.8, 5.31, 9.13, 52.18,
              14.00, 0.07, 3.4, 7.2, 9.1, 6.8, 12.5, 16, 201.1, 3.11, 54.5, 4, 53, 0.66,
              305, 8.4,
              # the note's other quoted figures: the map's own superlinearity (+33.5%), the 5.9%
              # the typeck window's published droppable share, the 57x rate ratio, the index's 6%
              # of the target, the held-out 7.3%, the >=98% removable share, and the 1.5x the
              # device basis reads above the map's at 250k (rounded from 1.574)
              33.5, 5.9, 57, 6, 7.3, 98, 1.5]
    units = ("MB", "MiB", "kB", "B", "%", "×")
    allowed = set()
    for v in values:
        for rendered in ("%.1f" % v, "%.2f" % v, "%.3f" % v, "%.4g" % v, "%d" % round(v),
                         "{:,}".format(int(round(v)))):
            for unit in units:
                allowed.add(rendered + unit)
                allowed.add(rendered + " " + unit)
    bare = set()
    for v in values:
        for rendered in ("%.1f" % v, "%.2f" % v, "%.3f" % v, "%.4g" % v, "%d" % round(v),
                         "{:,}".format(int(round(v)))):
            bare.add(rendered)
    extra = [t for t in figures(doc) if t not in allowed and t not in bare]
    if extra:
        raise AssertionError("figures with no artifact behind them: %r" % extra)

    # the multi-figure cells, whose individual numbers the token set cannot separate
    cells = ["**%s kB**" % " / ".join("%.1f" % k for k in per_impl),
             "**%s MiB**" % " / ".join("%.2f" % p["coherence_mib"] for p in pts),
             "**%s**" % " / ".join("{:,}".format(p["impls"]) for p in pts),
             "%.1f-%.1f%%" % (1.0, 1.9),
             "{:,} lines".format(stub["gen"]["lines"]),
             "`Item` is {:,}".format(stub["reps"][0]["input_stats"]["classes"]["Item"]),
             "{:,} counted impls".format(IMPLS_1M),
             "%.1f-%.1f MB" % (7.2, 9.1), "%.1f-%.1f MB" % (6.8, 12.5),
             "%.1f-%.1f MB" % (3.4, 9.1)]
    for cell in cells:
        if cell not in doc:
            raise AssertionError("the note does not print %r" % cell)


class TypeckPerItemTest(unittest.TestCase):
    def test_the_window_and_the_share_are_the_artifacts(self):
        doc = text()
        window = load(SPLIT)["attribution_1m"]["window_mb_1m"]
        share = load(SPLIT)["composition"][0]["share_of_window"]
        carried = load(SPLIT)["attribution_1m"]["parts"][0]["mb"]
        map_window = (load(MAP)["slopes"]["type checking: `Ty` interner, inference tables, "
                                 "`TypeckResults`"]["mb_by_lines"]["1000000"])
        self.assertAlmostEqual(window, float(map_window), places=1)
        self.assertEqual(round(window, 1), 659.4)
        self.assertEqual(round(share, 1), 42.0)
        self.assertEqual(round(carried, 1), 276.9)
        for printed in ("**659.4 MB**", "**42.0%**", "276.9"):
            self.assertIn(printed, doc, printed)

    def test_the_per_impl_ladder_rederives(self):
        doc = text()
        pts = rungs()
        self.assertEqual([p["impls"] for p in pts], [1592, 3192, 7992])
        printed = [round(p["kb_per_impl"], 1) for p in pts]
        self.assertEqual(printed, [18.4, 15.9, 15.6])
        self.assertIn("**18.4 / 15.9 / 15.6 kB**", doc)
        self.assertIn("**28.64 / 49.65 / 121.56 MiB**", doc)
        self.assertIn("**1,592 / 3,192 / 7,992**", doc)
        # the coherence figure the split publishes is the 100k rung of this ladder
        self.assertEqual(round(load(SPLIT)["composition"][0]["mb"], 2), round(pts[1]["coherence_mib"], 2))

    def test_the_two_routes_to_1m_rederive(self):
        doc = text()
        pts = rungs()
        slope, intercept = fit(pts)
        predicted = intercept + slope * IMPLS_1M
        ladder = {r["lines"]: r for r in load(SPLIT)["ladder"]}
        ratio = ladder[250000]["window_mb"] / ladder[250000]["map_mb"]
        rescaled = predicted / ratio
        # held out at 250k from the two rungs below it
        s2, a2 = fit(pts[:2])
        held = 100.0 * (a2 + s2 * pts[2]["impls"] - pts[2]["coherence_mib"]) / pts[2]["coherence_mib"]
        self.assertEqual(round(predicted, 1), 471.2)
        self.assertEqual(round(rescaled, 1), 299.3)
        self.assertEqual(round(ratio, 3), 1.574)
        self.assertEqual(round(held, 1), -7.3)
        for printed in ("471.2", "299.3", "**1.574×**", "−7.3%", "14.98 kB per impl"):
            self.assertIn(printed, doc, printed)

    def test_the_headroom_arithmetic_rederives(self):
        doc = text()
        rows, point = store_rows()
        total = round(sum(rows), 2)
        feed = feed_mib()
        feed_mb = round(feed * 1.048576, 2)
        both = round(total + feed_mb, 2)
        left = round(150.0 - both, 2)
        self.assertEqual(rows, [0.07, 9.13, 52.18, 3.41, 0.0, 14.0, 5.31])
        self.assertEqual(total, 84.10)
        self.assertEqual(round(feed, 3), 62.219)
        self.assertEqual(feed_mb, 65.24)
        self.assertEqual(both, 149.34)
        self.assertEqual(left, 0.66)
        self.assertEqual(point["counts"]["items"], 181069)
        self.assertEqual(point["counts"]["impls"], 31986)
        self.assertEqual(point["store"]["types"], 63982)
        for printed in ("84.10", "62.219 MiB", "65.24", "**149.34**", "**0.66**",
                        "181,069", "31,986", "63,982"):
            self.assertIn(printed.strip("*").strip(), doc, printed)

    def test_the_retained_set_is_the_sum_of_its_rows(self):
        doc = text()
        # R1-R3 are the smallest correct set; R1-R5 are rustc's shapes on the fixture and worst case
        smallest = round(2.7 + 0.4 + 0.3, 1)
        fixture = round(smallest + 3.8 + 0.0, 1)
        worst = round(smallest + 3.8 + 1.9, 1)
        self.assertEqual(smallest, 3.4)
        self.assertEqual(fixture, 7.2)
        self.assertEqual(worst, 9.1)
        for printed in ("**2.7 MB**", "**0.4 MB**", "**0.3 MB**", "**3.8 MB**", "0-1.9 MB",
                        "**3.4 MB**", "7.2-9.1 MB"):
            self.assertIn(printed, doc, printed)
        # the floor is the index plus the type surface it is keyed in
        self.assertIn("6.8-12.5 MB", doc)
        self.assertEqual(round(100.0 * (smallest + 3.41) / 659.4, 1), 1.0)
        self.assertEqual(round(100.0 * (worst + 3.41) / 659.4, 1), 1.9)
        self.assertIn("1.0-1.9%", doc)

    def test_the_stub_arm_is_not_a_body_only_substitution(self):
        """The note's one finding about a published label, checked against the arm's own cell."""
        doc = text()
        stub = load(os.path.join(CELLS, "100k-stub-nt.json"))
        base = load(os.path.join(CELLS, "100k-base-nt.json"))
        self.assertEqual(stub["gen"]["counts"]["bodies"], base["gen"]["counts"]["bodies"])
        self.assertLess(stub["gen"]["lines"], base["gen"]["lines"] / 3)
        self.assertEqual(stub["gen"]["lines"], 23392)
        stub_items = stub["reps"][0]["input_stats"]["classes"]["Item"]
        base_items = base["reps"][0]["input_stats"]["classes"]["Item"]
        self.assertLess(stub_items, base_items / 3)
        self.assertEqual(stub_items, 7309)
        self.assertIn("23,392 lines", doc)
        self.assertIn("7,309", doc)
        self.assertIn("**12.21 MB**", doc)

    def test_one_edited_figure_fails_the_check(self):
        """Every published figure is load-bearing: edit one and the whole check must fail."""
        doc = text()
        check_figures(doc)  # the unedited note passes
        for good, bad in (("84.10", "84.11"),
                          ("**18.4 / 15.9 / 15.6 kB**", "**18.0 / 15.9 / 15.6 kB**"),
                          ("**149.34**", "**149.35**"),
                          ("471.2", "480.1"),
                          ("**0.66**", "**0.67**"),
                          ("**42.0%**", "**42.1%**"),
                          ("**28.64 / 49.65 / 121.56 MiB**", "**28.64 / 49.65 / 121.60 MiB**"),
                          ("23,392 lines", "23,300 lines"),
                          ("7.2-9.1 MB", "5-9 MB"),
                          ("1.0-1.9%", "1.1-1.4%"),
                          ("| 84.10 |", "| 84.11 |")):
            self.assertIn(good, doc, good)
            mutated = doc.replace(good, bad)
            self.assertNotEqual(mutated, doc)
            with self.assertRaises(AssertionError, msg="an edited %r passed" % good):
                check_figures(mutated)

    def test_every_figure_carries_its_basis(self):
        """No table row states a byte count without saying what kind of number it is."""
        doc = text()
        for word in ("measured", "derived", "judgement", "extrapolated"):
            self.assertIn(word, doc, word)
        # the retained-set rows are the ones that carry no artifact, and the note says so in words
        self.assertIn("The bytes are **judgement**", doc)


if __name__ == "__main__":
    unittest.main()
