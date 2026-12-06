"""The claim ledger's live rows, re-derived from the artifacts they mirror.

The ledger is the programme's map of every published number, and §1-§12 quote the
artifacts directly. Re-rendering a page moves the ledger row that mirrors it, and
nothing caught that four times in one day: the pages are gated, the ledger is not.
This module is the missing half. It pins the rows that quote a *live* artifact —
the flat store's rows, the store's own process, the composed arm, and the
compiler architecture's budget — and fails when a row stops carrying the figure
its artifact now reads.

It deliberately does not police the historical rows: a row that says "was X before
§12" is quoting a past reading on purpose, and a check that demanded the current
number there would be a check nobody can satisfy. What it does police is that the
row's *current* figure equals the artifact's, and it fails on a mutation, so a
row edited by hand is caught the same way a page edited by hand is.

Run with the other self-checks: python3 -m unittest harness.tests.test_ledger_current
"""

import json
import os
import re
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "scripts"))

LEDGER = os.path.join(ROOT, "docs", "claim-ledger.md")
STORE_PEAK = os.path.join(ROOT, "experiments", "store-peak", "peak.json")
CLAIMS = os.path.join(ROOT, "harness", "tests", "fixtures", "claims", "real-source.json")
ARCHITECTURE = os.path.join(ROOT, "docs", "busty-compiler-architecture.md")


def load(path):
    with open(path) as f:
        return json.load(f)


def ledger_rows(text):
    """The ledger's rows by id, as their joined cell text."""
    rows = {}
    for line in text.splitlines():
        if not line.startswith("| "):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if cells and cells[0] and cells[0] not in ("#", "Section", "Check"):
            rows[cells[0]] = cells
    return rows


def claim_text(rows, key):
    """Only the row's "Claim as worded" cell.

    Matching the whole row let an artifact citation shadow the claim it backs:
    SP-1's artifact cell prints the two-rep range `201.680–201.867`, which
    contains the `201.8` the claim states, so a claim edited to `999.8` still
    matched and the mutation test passed. A figure is checked against the cell
    that words it and nothing else.
    """
    # PG-6 states its claim in the wording cell and its two operands in the
    # derivation cell beside it; every other row keeps its figures in one cell.
    cells = (1, 2) if key == "PG-6" else (1,)
    return " | ".join(rows[key][i] for i in cells)


def fmt(value, places):
    return ("%." + str(places) + "f") % value


def expected():
    """What each live ledger row must carry, computed from its artifact.

    Two bases are in play and the rows say which they mean: the flat store's tier
    point is published on decimal MB, path-per-node (`reserved_bytes`) and scaled
    (`reserved_bytes - hir_arena_bytes + hir_arena_bytes_scaled`), while the
    pipeline and the architecture page are MiB. Every figure below is read on the
    basis the row it belongs to is written in.
    """
    peak = load(STORE_PEAK)["summary"]
    ratios = {r["shape"]: r for r in peak["ratios"]["rows"]}
    per_rung = {r["shape"]: r for r in peak["per_rung"] if r["lines"] == 1000000}
    slope = peak["slope"]
    claims = load(CLAIMS)
    point = next(p for p in claims["points"] if p["label"] == "1m")
    tiers = claims["verdict"]["fits"]["tier"]
    # The page sums the seven rows after rounding each to two decimals, so the
    # total is the sum of what is printed, not the raw bytes over 10^6.
    scaled_rows = {k: round(v["reserved_bytes"] / 1e6, 2)
                   for k, v in point["reserved_by_row"].items()}
    scaled_rows["hir"] = round(point["hir_arena_bytes_scaled"] / 1e6, 2)
    scaled_total = round(sum(scaled_rows.values()), 2) * 1e6
    out = {}
    out["FS-6"] = sorted({fmt(e["total_mb"], 2)
                          for entries in tiers.values() for e in entries})
    out["FS-9"] = [fmt(scaled_total / 1e6, 2), fmt(point["hir_arena_bytes_scaled"] / 1e6, 2)]
    out["FS-10"] = [fmt(point["hir_arena_bytes_scaled"] / 1e6, 2)]
    out["SP-1"] = [fmt(per_rung["path-row"]["process_peak_mib"], 1),
                   fmt(per_rung["folded"]["process_peak_mib"], 2)]
    out["SP-2"] = ["%.1f–%.1f" % tuple(ratios["path-row"]["peak_basis_ratio"]),
                   "%.1f–%.1f" % tuple(ratios["folded"]["peak_basis_ratio"])]
    out["SP-3"] = [fmt(per_rung["path-row"]["overhead_mib"], 1),
                   fmt(per_rung["folded"]["overhead_mib"], 1)]
    out["SP-4"] = ["%.2f–%.2f" % (831.9 / per_rung["path-row"]["process_peak_mib"],
                                  851.0 / per_rung["path-row"]["process_peak_mib"]),
                   "%.2f–%.2f" % (831.9 / per_rung["folded"]["process_peak_mib"],
                                  851.0 / per_rung["folded"]["process_peak_mib"])]
    out["SP-5"] = ["%+.2f%%" % slope["path-row"]["held_out"]["residual_pct"],
                   "%+.2f%%" % slope["folded"]["held_out"]["residual_pct"]]
    out["PG-6"] = [fmt(per_rung["path-row"]["process_peak_mib"], 3),
                   fmt(per_rung["folded"]["process_peak_mib"], 3)]
    out["C2-1"] = [fmt(sum(scaled_rows.values()), 2)]
    out["C2-2"] = [fmt(point["hir_arena_bytes_scaled"] / 1e6, 2)]
    return out


def architecture_figures():
    """The figures the compiler-architecture block publishes for its own rows."""
    text = open(ARCHITECTURE).read()
    start = text.index("<!-- budget:compiler")
    end = text.index("<!-- /budget:compiler -->")
    block = text[start:end]
    out = {}
    for line in block.splitlines():
        if line.startswith("| **peak** |"):
            out["peak"] = line.split("|")[2].strip().strip("*")
        if line.startswith("| ingest (parse"):
            out["ingest"] = line.split("|")[2].strip()
        if line.startswith("| type check and MIR |"):
            out["typeck"] = line.split("|")[2].strip()
        if line.startswith("| codegen |"):
            out["codegen"] = line.split("|")[2].strip()
        peak = re.match(r"\| \*\*peak\*\* \| \*\*([\d.]+) MiB = ([\d.]+) MB\*\*", line)
        if peak:
            out["peak_mib"], out["peak_mb"] = peak.group(1), peak.group(2)
        store = re.match(r"\| the flat store, every arena reserved \| ([\d.]+) \|[^|]*?([\d.]+) MB", line)
        if store:
            out["store_mib"], out["store_mb"] = store.group(1), store.group(2)
        if line.startswith("| one item's IR, one module"):
            out["item_mib"] = line.split("|")[2].strip()
        if line.startswith("| one module over an empty context"):
            out["module_mib"] = line.split("|")[2].strip()
        if line.startswith("| the internal target"):
            out["target_reading"] = line.split("|")[3].strip().rstrip("%").split()[-1]
        if line.startswith("| with both levers"):
            out["levers_reading"] = line.split("|")[3].strip().rstrip("%").split()[-1]
    return out


def wanted():
    """Every gated row and the figures it must word.

    The AB-* rows quantify the architecture page rather than an artifact of their
    own, so they are read from that page's rendered budget block — which is
    itself gated against the pipeline artifact by `check_compiler_budget.py
    --mutate` and `scripts/test_check_compiler_budget.py`.
    """
    want = expected()
    arch = architecture_figures()
    want["AB-1"] = [arch["peak_mib"], arch["peak_mb"]]
    want["AB-2"] = [arch["store_mib"], arch["store_mb"]]
    want["AB-5"] = [arch["item_mib"], arch["module_mib"]]
    want["AB-8"] = [arch["ingest"], arch["typeck"], arch["codegen"]]
    want["AB-6"] = [arch["target_reading"].split()[-1], arch["levers_reading"].split()[-1]]
    return want


def problems(text):
    rows = ledger_rows(text)
    want = wanted()
    out = []
    for key, figures in sorted(want.items()):
        if key not in rows:
            out.append("the ledger has no %s row" % key)
            continue
        body = claim_text(rows, key)
        for figure in figures:
            if figure and figure not in body:
                out.append("%s does not carry %r (its artifact's value)" % (key, figure))
    return out


class TheLedgerMirrorsItsArtifacts(unittest.TestCase):
    def test_every_live_row_carries_its_artifact_figure(self):
        with open(LEDGER) as f:
            text = f.read()
        self.assertEqual(problems(text), [])

    def test_a_row_edited_by_hand_fails(self):
        with open(LEDGER) as f:
            text = f.read()
        rows = wanted()
        figure = rows["AB-1"][0]
        moved = text.replace("**%s MiB = " % figure, "**999.999 MiB = ", 1)
        self.assertNotEqual(moved, text, "the ledger no longer prints the design's peak")
        named = [p for p in problems(moved) if p.startswith("AB-1 ")]
        self.assertTrue(named, "an edited AB-1 passed the check")

    def test_a_store_row_edited_by_hand_fails(self):
        with open(LEDGER) as f:
            text = f.read()
        rows = wanted()
        figure = rows["SP-1"][0]
        moved = text.replace("%s MiB (path row)" % figure, "999.8 MiB (path row)", 1)
        self.assertNotEqual(moved, text, "the ledger no longer prints the store peak")
        named = [p for p in problems(moved) if p.startswith("SP-1 ")]
        self.assertTrue(named, "an edited SP-1 passed the check")


if __name__ == "__main__":
    unittest.main()
