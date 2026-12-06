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

import importlib.util
import json
import os
import re
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
NOTE = os.path.join(ROOT, "docs", "typeck-per-item.md")
CELLS = os.path.join(ROOT, "experiments", "typeck-window", "cells")
SPLIT = os.path.join(ROOT, "experiments", "typeck-window", "split.json")
MAP = os.path.join(ROOT, "experiments", "frontend-1m", "map.json")
REAL = os.path.join(ROOT, "harness", "tests", "fixtures", "claims", "real-source.json")
FEED = os.path.join(ROOT, "experiments", "codegen-feed", "results", "feed.json")
BLANKET = os.path.join(ROOT, "experiments", "typeck-blanket", "artifact.json")
SHAPE = os.path.join(ROOT, "experiments", "target-shape", "results", "peak.json")
PIPELINE = os.path.join(ROOT, "experiments", "pipeline", "results", "pipeline.json")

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


def stub_geometry():
    """The stub arm's line arithmetic, from the generator's own templates.

    `_ITEM` is what `stub_bodies` matches and `STUB` is what it puts in its place, so the arm's
    crate is `base - items x (len(_ITEM) - len(STUB))` lines. The note prints 26, 3 and 24.
    """
    spec = importlib.util.spec_from_file_location(
        "gen_variant", os.path.join(ROOT, "experiments", "typeck-window", "scripts", "gen_variant.py"))
    gv = importlib.util.module_from_spec(spec)
    sys.modules["gen_variant"] = gv
    spec.loader.exec_module(gv)
    sys.path.insert(0, ROOT)
    from harness.core import fixture
    item = fixture._ITEM.format(index=1, constant=fixture._constant(20261203, 1))
    stub_text = gv.STUB.format(index=1)
    item_lines = len(item.splitlines())
    stub_lines = len(stub_text.splitlines())
    cell = load(os.path.join(CELLS, "100k-stub-nt.json"))
    base = load(os.path.join(CELLS, "100k-base-nt.json"))
    return {"item_lines": item_lines, "stub_lines": stub_lines,
            "removed": len(item.split("\n")) - len(stub_text.split("\n")),
            "items": cell["gen"]["counts"]["bodies"],
            "drop": base["gen"]["lines"] - cell["gen"]["lines"],
            "stub_total": cell["gen"]["lines"]}


def store_rows():
    """The flat store's seven 1M rows, decimal MB, as the note's 84.10 is built."""
    point = [p for p in load(REAL)["points"] if p.get("lines") == 1000000][0]
    rows = [point["files_bytes"], point["body_arena_bytes"], point["hir_arena_bytes_scaled"],
            point["type_arena_bytes"], point["preds_bytes"], point["def_index_bytes"],
            point["strings_bytes"]]
    return [round(b / 1e6, 2) for b in rows], point


def blanket():
    """The blanket-impl ladder: its claimable pair terms and the index arithmetic behind them."""
    art = load(BLANKET)
    claimable = [r for r in art["ladder"] if r.get("claimable") and r["pair_term_mib"] is not None]
    terms = [r["pair_term_mib"] for r in claimable]
    pairs = [r["pairs"] for r in art["ladder"]]
    return {
        "low_mib": min(terms), "high_mib": max(terms),
        "pairs_low": min(pairs),
        "pairs_high": max(r["pairs"] for r in claimable),
        "pairs_high_all": max(pairs),
        "rungs": len(art["ladder"]),
        "key_table_mb": art["index"]["key_table_1_5x_1m"],
        "sorted_list_mb": art["index"]["per_trait_sorted_list_1m"],
        "prunes": art["index"]["blanket_pairs_pruned_by_head"],
        "low_kb_per_pair": min(r["kb_per_pair"] for r in claimable),
        "high_kb_per_pair": max(r["kb_per_pair"] for r in claimable),
    }


def shape_front_mib():
    """`target-shape`'s own front half at 1M, MiB: carried on a different host, no LLVM linked."""
    rung = [r for r in load(SHAPE)["summary"]["per_rung"] if r["tier"] == "1m"][0]
    return rung["stages_mib"]["front-stream"]


def pipeline_ingest_mib():
    """The composed pipeline's ingest+lower at 1M, MiB: the term the target table starts from."""
    rung = [r for r in load(PIPELINE)["summary"]["per_rung"] if r["lines"] == 1000000][0]
    return rung["arms"]["join"]["ingest_mib"]


def composed_1m():
    """The composed pipeline's 1M peak, MiB, for the reused and fresh context arms."""
    rung = [r for r in load(PIPELINE)["summary"]["per_rung"] if r["lines"] == 1000000][0]
    return (rung["arms"]["join"]["composed_mib"],
            rung["arms"]["join-fresh"]["composed_mib"])


def feed_mib():
    """The per-item feed's 250k peak, MiB, from the artifact's own per-rung summary."""
    summary = load(FEED)["summary"]["per_rung"]
    rung = ([r for r in summary if r.get("lines") == 250000] or [summary[1]])[0]
    return rung["feed_peak_mib"]


TOKEN = re.compile(r"(?<![\w.])(\d[\d,]*(?:\.\d+)?)\s?(GB|MB|MiB|kB|%|×|B)")
CELL = re.compile(r"\|[^|\n]*\|\s*[*`]*\s*(\d[\d,]*(?:\.\d+)?)\s*[*`]*\s*\|")


def mutate(doc, good, bad):
    """Replace a phrase in the note, tolerating the line breaks a markdown wrap puts inside it."""
    pattern = re.escape(good).replace(r"\ ", r"\s+")
    return re.sub(pattern, lambda m: bad, doc)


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
    shape_front = shape_front_mib()
    front = pipeline_ingest_mib()
    front_mb = round(front * 1.048576, 2)
    left = round(150.0 - front_mb, 2)
    join_mib, fresh_mib = composed_1m()
    join_mb = round(join_mib * 1.048576, 2)
    fresh_mb = round(fresh_mib * 1.048576, 2)
    join_over = round(join_mb - 150.0, 2)
    fresh_over = round(fresh_mb - 150.0, 2)
    # What the HIR row's packed node saved at 1M: four bytes a node over the
    # nodes the store holds, from the artifact's own arena count.
    hir_saved = round(load(PIPELINE)["summary"]["per_rung"]
                      [-1]["arms"]["join"]["store_arenas"]["hir"]["entries"] * 4 / 1e6, 2)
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
    if rows != [0.07, 9.13, 39.14, 3.41, 0.0, 14.0, 5.31]:
        raise AssertionError("the store's 1M rows moved: %r" % rows)
    if round(feed, 3) != 62.219:
        raise AssertionError("the feed's 250k peak moved: %r" % feed)
    bl = blanket()
    if round(bl["low_mib"], 1) != 6.5 or round(bl["high_mib"], 1) != 14.5:
        raise AssertionError("the blanket ladder's pair-term band moved: %r" % bl)
    if (bl["pairs_low"], bl["pairs_high"], bl["pairs_high_all"], bl["rungs"]) != (4336, 43312, 86632, 6):
        raise AssertionError("the blanket ladder's rungs moved: %r" % bl)
    if round(bl["key_table_mb"], 2) != 1.15 or round(bl["sorted_list_mb"], 2) != 0.26:
        raise AssertionError("the blanket index arithmetic moved: %r" % bl)
    if bl["prunes"] != 0:
        raise AssertionError("a head index now prunes a blanket pair: %r" % bl)
    # the two ends of the ladder's pair range carry no unit, so they are checked by name
    for printed in ("{:,}".format(bl["pairs_low"]), "{:,}".format(bl["pairs_high"]),
                    "**+%.1f MiB and +%.1f MiB**" % (bl["low_mib"], bl["high_mib"])):
        if " ".join(printed.split()) not in " ".join(doc.split()):
            raise AssertionError("the note does not print %r" % printed)
    if (total, front_mb, left) != (71.06, 106.06, 43.94):
        raise AssertionError("the headroom arithmetic moved: %r" % ((total, front_mb, left),))
    if (join_mb, fresh_mb, join_over, fresh_over) != (166.97, 139.60, 16.97, -10.40):
        raise AssertionError("the composed 1M readings moved: %r"
                             % ((join_mb, fresh_mb, join_over, fresh_over),))
    if point["counts"]["items"] != 181069 or point["counts"]["impls"] != 31986:
        raise AssertionError("the store's 1M counts moved")
    if point["store"]["types"] != 63982:
        raise AssertionError("the store's 1M type count moved")
    if stub["gen"]["lines"] != 23392 or stub["reps"][0]["input_stats"]["classes"]["Item"] != 7309:
        raise AssertionError("the stub arm's own counts moved")

    # the stub arm's own arithmetic: the two templates the generator matches and substitutes
    geo = stub_geometry()
    if (geo["item_lines"], geo["stub_lines"]) != (26, 3):
        raise AssertionError("the stub arm's templates moved: %r" % (geo,))
    if geo["items"] * geo["removed"] != geo["drop"]:
        raise AssertionError("the stub arm's line arithmetic no longer closes: %r" % (geo,))
    for printed in ("26 lines of text", "3-line", "%d lines gone per item" % geo["removed"],
                    "{:,} lines".format(geo["stub_total"])):
        if printed not in doc:
            raise AssertionError("the note does not print %r" % printed)

    # the retained rows are judgement, and they are recomputable from the bytes per impl the note
    # publishes beside each one
    per_impl_bytes = {"R1": 84, "R2": 12, "R3": 8, "R4": 120, "R5": 60}
    for row, b in per_impl_bytes.items():
        if "%d B/impl" % b not in doc:
            raise AssertionError("%s does not publish its bytes per impl (%d B)" % (row, b))
    mb = {row: IMPLS_1M * b / 1e6 for row, b in per_impl_bytes.items()}
    smallest = mb["R1"] + mb["R2"] + mb["R3"]
    fixture_shapes = smallest + mb["R4"]
    worst_shapes = fixture_shapes + mb["R5"]
    if (round(mb["R1"], 1), round(mb["R2"], 1), round(mb["R3"], 1), round(mb["R4"], 1),
            round(mb["R5"], 1)) != (2.7, 0.4, 0.3, 3.8, 1.9):
        raise AssertionError("a retained row moved: %r" % mb)
    if (round(smallest, 1), round(fixture_shapes, 1), round(worst_shapes, 1)) != (3.3, 7.2, 9.1):
        raise AssertionError("the retained-set sums moved: %r"
                             % (smallest, fixture_shapes, worst_shapes))
    for printed in ("**84 B/impl → 2.7 MB**", "**12 B/impl → 0.4 MB**", "**8 B/impl → 0.3 MB**",
                    "**120 B/impl → 3.8 MB**", "**60 B/impl → 0-1.9 MB**", "3.3 MB", "7.2-9.1 MB"):
        if printed not in doc:
            raise AssertionError("the note does not print %r" % printed)

    # every judgement figure says so in the paragraph that carries it
    paragraphs = [p for p in re.split(r"\n\s*\n", doc)]
    for figure in ("3.3 MB", "7.2-9.1 MB", "6.7-12.5 MB", "18.2 MB"):
        hits = [p for p in paragraphs if figure in p]
        if not hits:
            raise AssertionError("no paragraph carries %r" % figure)
        for p in hits:
            if "judgement" not in p:
                raise AssertionError("%r is stated without the word judgement in one of its "
                                     "paragraphs" % figure)
    for word in ("estimate", "estimates", "approximate", "roughly"):
        if re.search(r"\b%s\b" % word, doc):
            raise AssertionError("a basis word outside the four is used: %r" % word)
    for word in ("measured", "derived", "extrapolated", "judgement", "carried", "argument"):
        if word not in doc:
            raise AssertionError("the note never uses the basis word %r" % word)

    # No figure outside the artifacts' values, so a cell edited anywhere in the note fails. Every
    # value below is either read from an artifact at the top of this function, or one of the
    # judgement rows the note names as judgement: the §2 per-structure bytes (R1-R5), their sums
    # (3.4 / 7.2 / 9.1 / 6.8 / 12.5 MB), the upstream 16 B SimplifiedType key, and the two measured
    # rates the 57x is computed from (3.11 kB per instantiation, 54.5 B per type).
    values = [window, share, carried, pts[0]["coherence_mib"], pts[1]["coherence_mib"],
              pts[2]["coherence_mib"], per_impl[0], per_impl[1], per_impl[2], slope * 1024.0,
              slope * IMPLS_1M + intercept, intercept, rescaled, ratio * 100.0, ratio,
              ladder[250000]["map_mb"], ladder[250000]["window_mb"], total, feed,
              shape_front, front, front_mb, left, join_mib, fresh_mib, join_mb, fresh_mb,
              join_over, fresh_over, abs(fresh_over), hir_saved, 1.048576, 150, 181069, 31986,
              63982, 23392, 7309, 12.21, 3.41,
              18.03, 56.2, 3.49,
              194.3, 97.0, 276.9, 1.03, 1.9, 0.3, 0.4, 0.8, 1.9, 2.7, 3.8, 5.31, 9.13, 39.14,
              14.00, 0.07, 7.2, 9.1, 6.7, 12.5, 16, 201.1, 3.11, 54.5, 4, 53, 0.66,
              8.4, 6.6, 18.2, 21.6, 96.7, 98.0, 99.0, 17.5, 2.6, 5.9,
              # the retained rows' bytes per impl (R1-R5) and the two sums they close to
              84, 12, 8, 120, 60, 3.3,
              # the note's other quoted figures: the map's own superlinearity (+33.5%), the 5.9%
              # the typeck window's published droppable share, the 57x rate ratio, the index's 6%
              # of the target, the held-out 7.3%, the >=98% removable share, and the 1.5x the
              # device basis reads above the map's at 250k (rounded from 1.574)
              33.5, 5.9, 57, 6, 7.3, 98, 1.5, 6072, 12975, 2.56, 0.26, 43312,
              pts[0]["impls"], pts[1]["impls"], pts[2]["impls"], 76608,
              # the blanket ladder: the pair-term band, its rung range and its index arithmetic
              bl["low_mib"], bl["high_mib"], bl["pairs_low"], bl["pairs_high"],
              bl["key_table_mb"], bl["sorted_list_mb"]]
    units = ("GB", "MB", "MiB", "kB", "B", "%", "×")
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
    # The conversion constant the note states in full, which no percentage render
    # reaches: 1 MiB = 1.048576 MB exactly.
    allowed.add("1.048576 MB")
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
             "%.1f-%.1f MB" % (7.2, 9.1), "%.1f-%.1f MB" % (6.7, 12.5),
             "%.1f-%.1f MB" % (3.3, 9.1),
             "**%.2f MB**" % (point["type_arena_bytes"] / 1e6),
             "| crate-wide index (R1-R3) | 3.3 MB | judgement, layout on 31,920 counted impls "
             "(84 + 12 + 8 B) |",
             "| crate-wide index, rustc's shapes (R1-R5) | 7.2-9.1 MB | judgement, same "
             "(adds 120 B + 0-60 B) |",
             "the prelude's single `impl<T: Copy + Kernel, const N: usize> Cell<T, N>` block",
             "| the type surface (R6) | 3.41 MB | measured, store's `types` row at 1M |",
             "the **measured** 3.41 MB type surface",
             "3,192 ADTs and 3,192 impls",
             "**+%.1f MiB and +%.1f MiB**" % (bl["low_mib"], bl["high_mib"]),
             "from %.2f to %.2f kB/pair" % (bl["high_kb_per_pair"], bl["low_kb_per_pair"]),
             "43.94 MB left after the composed front half",
             "71.06 MB of the 150 MB is the flat store's own arenas",
             "the front half that holds them is 106.06 MB before any codegen",
             "removable as a window, and 98.1-99.0% at the centre",
             "at least %.1f%%" % (100.0 - 100.0 * (2 * worst_shapes + 3.41) / window),
             "%.1f-%.1f%%" % (100.0 - 100.0 * (worst_shapes + 3.41) / window,
                              100.0 - 100.0 * (smallest + 3.41) / window)]
    flat = " ".join(doc.split())
    for cell in cells:
        if cell not in flat:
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
        shape_front = shape_front_mib()
        front = pipeline_ingest_mib()
        front_mb = round(front * 1.048576, 2)
        left = round(150.0 - front_mb, 2)
        join_mib, fresh_mib = composed_1m()
        join_mb = round(join_mib * 1.048576, 2)
        fresh_mb = round(fresh_mib * 1.048576, 2)
        self.assertEqual(rows, [0.07, 9.13, 39.14, 3.41, 0.0, 14.0, 5.31])
        self.assertEqual(total, 71.06)
        self.assertEqual(round(feed, 3), 62.219)
        self.assertEqual(round(shape_front, 3), 93.291)
        self.assertEqual(front_mb, 106.06)
        self.assertEqual(left, 43.94)
        self.assertEqual(join_mb, 166.97)
        self.assertEqual(fresh_mb, 139.60)
        self.assertEqual(point["counts"]["items"], 181069)
        self.assertEqual(point["counts"]["impls"], 31986)
        self.assertEqual(point["store"]["types"], 63982)
        for printed in ("71.06", "62.219 MiB", "| 106.06 |", "**43.94**",
                        "**166.97 MB at 1M**", "**139.60 MB**", "16.97 MB over",
                        "10.40 MB under", "13.05 MB",
                        "181,069", "31,986", "63,982"):
            self.assertIn(printed.strip("*").strip(), doc, printed)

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
        for good, bad in (("71.06", "71.07"),
                          ("**18.4 / 15.9 / 15.6 kB**", "**18.0 / 15.9 / 15.6 kB**"),
                          ("471.2", "480.1"),
                          ("**42.0%**", "**42.1%**"),
                          ("**28.64 / 49.65 / 121.56 MiB**", "**28.64 / 49.65 / 121.60 MiB**"),
                          ("23,392 lines", "23,300 lines"),
                          ("7.2-9.1 MB", "5-9 MB"),
                          ("1.0-1.9%", "1.1-1.4%"),
                          ("| 71.06 |", "| 71.07 |"),
                          ("**3.41 MB**", "**3.40 MB**"),
                          ("26 lines of text", "36 lines of text"),
                          ("3-line", "5-line"),
                          ("per-impl bytes are **judgement**", "per-impl bytes are **derived**"),
                          ("**84 B/impl → 2.7 MB**", "**84 B/impl → 2.6 MB**"),
                          ("3.3 MB", "3.4 MB"),
                          ("at least 96.7%", "at least 98%"),
                          ("judgement, layout on 31,920 counted impls (84 + 12 + 8 B)",
                           "derived, layout on 31,920 counted impls (84 + 12 + 8 B)"),
                          ("(84 + 12 + 8 B)", "(84 + 12 + 7 B)"),
                          ("the prelude's single", "the prelude's two"),
                          ("the **measured** 3.41 MB type surface", "the **measured** 3.40 MB type surface"),
                          ("3,192 ADTs and 3,192 impls", "3,193 ADTs and 3,192 impls"),
                          ("| 106.06 |", "| 118.74 |"),
                          ("**43.94**", "**43.95**"),
                          ("**166.97 MB at 1M**", "**167.97 MB at 1M**"),
                          ("**139.60 MB**", "**140.60 MB**"),
                          ("16.97 MB over", "17.97 MB over"),
                          ("98.1-99.0% at the centre", "98.0-99.0% at the centre"),
                          ("**+6.5 MiB and +14.5 MiB**", "**+6.5 MiB and +15.5 MiB**"),
                          ("**+6.5 MiB and +14.5 MiB**", "**+5.5 MiB and +14.5 MiB**"),
                          ("4,336 to 43,312", "4,336 to 43,315"),
                          ("**1.15 MB**", "**1.16 MB**"),
                          ("**0.26 MB**", "**0.27 MB**")):
            mutated = mutate(doc, good, bad)
            if mutated == doc:
                raise AssertionError("the note no longer prints %r" % good)
            mutated = mutate(doc, good, bad)
            self.assertNotEqual(mutated, doc, good)
            with self.assertRaises(AssertionError, msg="an edited %r passed" % good):
                check_figures(mutated)

    def test_the_blanket_term_is_not_called_fixed(self):
        """The ladder's term swings across its rungs, so the word "fixed" is a claim it cannot carry.

        The figures are checked from the artifact; this checks the one phrasing the five rungs
        refute, wherever a later edit puts it back. It is here rather than in the mutation list
        because it is a claim, not a figure: `figures()` only sees numbers.
        """
        flat = " ".join(text().split())
        for phrase in ("a fixed few megabytes", "fixed few megabytes", "a fixed few MB"):
            self.assertNotIn(phrase, flat)
        self.assertIn("bounded, not proportional to the pairs", flat)
        self.assertIn("a few megabytes that do not scale", flat)

    def test_every_figure_carries_its_basis(self):
        """No table row states a byte count without saying what kind of number it is."""
        doc = text()
        for word in ("measured", "derived", "judgement", "extrapolated"):
            self.assertIn(word, doc, word)
        # the retained-set rows are the ones that carry no artifact, and the note says so in words
        flat = " ".join(doc.split())
        self.assertIn("per-impl bytes are **judgement**", flat)


if __name__ == "__main__":
    unittest.main()
