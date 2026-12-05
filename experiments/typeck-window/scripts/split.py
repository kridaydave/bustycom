#!/usr/bin/env python3
"""Turn the typeck-window cells into the split, and re-derive it on demand.

The window is `type_check_crate`'s start boundary to its end boundary, and the
first thing the arithmetic does is split what the map calls one window into the
two passes that share it: `coherence_checking` runs immediately before type
checking inside the same boundary pair, and its growth is not type checking. What
is left after that -- `proper` -- is what the crates in the knob family move.

The split of `proper` is assembled from three instruments and each row says which:

* `coherence` and `proper` come from the pass table's own rows, per rep.
* the per-unit costs (per statement, per distinct instantiation, per generic
  call, per impl-selecting call) come from the paired arms at one rung: every
  arm has the same items, the same line count and the same node count except for
  the one dimension it changes, and `pad` proves that the line count alone moves
  nothing (a comment is not a node).
* `TypeckResults` comes from the tier's own node counts times the per-entry
  container cost `m3-typeck-residency.md` measured on this compiler.

Whatever the arms do not explain stays a residual and is printed as one, per
body. The body axis (`gen_shape.py` crates at a fixed statement count) is the
cross-check on that residual: it is what a body costs before any of its content
is priced.

  ./split.py --cells ~/tw/out --out . --check
"""

import argparse
import glob
import json
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))

MAP = os.path.join(ROOT, "experiments", "frontend-1m", "map.json")
STORE = os.path.join(ROOT, "experiments", "frontend-1m", "store-1m.json")

MB = 1024.0

# The `TypeckResults` per-entry costs measured on this compiler by M3: node_types
# 36 B, node_span 28 B, node_args 36 B (generic nodes only), adjustments 70 B
# (adjusted nodes only). 73 B/node is the weighted figure that file publishes.
TYCKRES_BYTES_PER_NODE = 73

def load_cells(path):
    """Every committed cell file under a directory, keyed by its label."""
    cells = {}
    for pattern in ("cells/%s-*.json",):
        for f in sorted(glob.glob(os.path.join(path, pattern % "*"))):
            with open(f) as fh:
                cell = json.load(fh)
            cell["_file"] = os.path.relpath(f, ROOT)
            # Keyed by rung and label: `base` is a name at more than one rung, and
            # keying by label alone silently kept the last rung generated.
            cells["%d:%s" % (cell["fixture"]["lines"], cell["label"])] = cell
            cells["label:" + cell["label"]] = cell
    return cells


def pass_growth(rep, name):
    """A named pass's own growth in MB, from its `rss_start`/`rss_end` row."""
    for row in rep["pass_table"]:
        if row["pass"] == name:
            return (row["rss_end_kb"] - row["rss_start_kb"]) / MB
    return None


def parts(rep):
    """The window split by pass, from one rep's table: coherence + proper."""
    rows = {r["pass"]: r for r in rep["pass_table"]}
    tc = rows.get("type_check_crate")
    coh = rows.get("coherence_checking")
    if tc is None:
        return {"window_mb": None, "coherence_mb": None, "proper_mb": None}
    window = (tc["rss_end_kb"] - tc["rss_start_kb"]) / MB
    if coh is None:
        return {"window_mb": window, "coherence_mb": None, "proper_mb": window}
    coh_mb = (coh["rss_end_kb"] - coh["rss_start_kb"]) / MB
    proper = (tc["rss_end_kb"] - coh["rss_end_kb"]) / MB
    return {"window_mb": window, "coherence_mb": coh_mb, "proper_mb": proper}


def median(values):
    vals = sorted(v for v in values if v is not None)
    if not vals:
        return None
    mid = len(vals) // 2
    return vals[mid] if len(vals) % 2 else (vals[mid - 1] + vals[mid]) / 2.0


def summarize(cell):
    """One cell as it is published: its dimensions, its counts and its window."""
    reps = []
    for rep in cell["reps"]:
        p = parts(rep)
        p.update({
            "nodes": rep["input_stats"]["nodes_expr_pat_local"],
            "mir_mb": (rep["windows"]["window_kb"].get("mir") or 0) / MB,
            "peak_mb": (rep["ru_maxrss_kb"] or 0) / MB,
            "residual_mb": (rep["inside_typeck"].get("residual_kb") or 0) / MB,
            "exit_code": rep["exit_code"],
        })
        reps.append(p)
    counts = (cell.get("gen") or {}).get("counts") or {}
    return {
        "label": cell["label"], "knob": cell.get("knob"), "k": cell.get("k") or 0,
        "allocator": cell.get("allocator") or "default",
        "lines": cell["fixture"]["lines"], "bodies": cell.get("bodies") or counts.get("bodies"),
        "tree_digest": cell["fixture"]["tree_digest"],
        "statements": counts.get("statements"), "calls": counts.get("generic_calls"),
        "instantiations": counts.get("instantiated_types"),
        "sinks": counts.get("sink_calls"),
        "reps": reps,
        "window_mb": median([r["window_mb"] for r in reps]),
        "coherence_mb": median([r["coherence_mb"] for r in reps]),
        "proper_mb": median([r["proper_mb"] for r in reps]),
        "nodes": median([r["nodes"] for r in reps]),
        "spread_mb": ((max(r["window_mb"] for r in reps) - min(r["window_mb"] for r in reps))
                      if len(reps) > 1 else 0.0),
        "proper_spread_mb": ((max(r["proper_mb"] for r in reps)
                              - min(r["proper_mb"] for r in reps)) if len(reps) > 1 else 0.0),
        "rep_count": len(reps),
    }


def cell_of(cells, label):
    for key in (label, label + "-nt"):
        if key in cells:
            return cells[key]
    raise SystemExit("split: no cell %r and no %r-nt" % (label, label))


def delta(a, b, field):
    """`a` minus `b` on one field, or None if either is missing."""
    if a.get(field) is None or b.get(field) is None:
        return None
    return a[field] - b[field]


def per_unit(a, b, field, unit, unit_field):
    """A paired arm's delta divided by the units that arm added."""
    d = delta(a, b, field)
    du = (a.get(unit_field) or 0) - (b.get(unit_field) or 0)
    if d is None or not du:
        return {"mb": None, "units": du, "kb_per_unit": None}
    return {"mb": d, "units": du, "kb_per_unit": d * 1024.0 / du, "unit": unit}


def kb_per_unit(d, units):
    if d is None or not units:
        return None
    return d * 1024.0 / units


def fit_ols(xs, ys):
    """Least squares y = a + b x, with the residual of each point."""
    n = len(xs)
    if n < 2:
        return None
    mx, my = sum(xs) / n, sum(ys) / n
    denom = sum((x - mx) ** 2 for x in xs)
    if denom == 0:
        return None
    b = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / denom
    a = my - b * mx
    resid = [y - (a + b * x) for x, y in zip(xs, ys)]
    return {"intercept_mb": a, "slope_mb_per_unit": b, "residuals_mb": resid,
            "max_abs_residual_mb": max(abs(r) for r in resid)}


def build(args):
    cells = load_cells(args.cells)
    with open(args.map) as f:
        fmap = json.load(f)
    with open(args.store) as f:
        store = json.load(f)

    summary = {}
    for key, cell in cells.items():
        summary[key] = summarize(cell)

    trim = {k: s for k, s in summary.items() if s["allocator"] == "default"}
    nt = {k: s for k, s in summary.items() if s["allocator"] == "no-trim"}

    rung = args.rung

    def pick(label, table=nt):
        # The stub arm is a shorter crate, so it is not keyed by the rung's line count.
        return table.get("%d:%s" % (rung, label)) or table.get("label:" + label)

    base_nt = pick("base-nt")
    ctrl_nt = pick("ctrl-k16-nt")
    pad_nt = pick("pad-k16-nt")
    types_nt = pick("types-k16-nt")
    infer_nt = pick("infer-k16-nt")
    obl_nt = pick("obl-k16-nt")
    loans_nt = pick("loans-nt")

    if not (base_nt and ctrl_nt and pad_nt and types_nt and infer_nt and obl_nt):
        raise SystemExit("split: the no-trim family is incomplete")

    # ---- per-unit costs, every one a paired difference at one rung ----------
    per_node = per_unit(ctrl_nt, pad_nt, "proper_mb", "HIR node", "nodes")
    per_inst = per_unit(types_nt, ctrl_nt, "proper_mb", "distinct instantiation",
                        "instantiations")
    # `types` is not one dimension: every added instantiation arrives inside a
    # `Cell::<..>::filled(..).total()` statement, so the arm adds two generic calls
    # per instantiation as well. The call cost is priced by its own arm and taken
    # out here, or the instantiation row would be paid for twice.
    per_inst_raw = dict(per_inst)
    calls_in_types = (types_nt.get("calls") or 0) - (ctrl_nt.get("calls") or 0)
    per_call = per_unit(infer_nt, ctrl_nt, "proper_mb", "generic call", "calls")
    per_sink = per_unit(obl_nt, ctrl_nt, "proper_mb", "impl-selecting call", "sinks")
    per_node["band_mb"] = max(abs(per_node["mb"] or 0.0), ctrl_nt["proper_spread_mb"] or 0.0)
    call_cost_in_types_mb = calls_in_types * (per_call["kb_per_unit"] or 0) / 1024.0
    if per_inst["mb"] is not None and per_inst["units"]:
        per_inst["mb"] = per_inst["mb"] - call_cost_in_types_mb
        per_inst["kb_per_unit"] = per_inst["mb"] * 1024.0 / per_inst["units"]
        per_inst["corrected_for"] = {"calls_in_arm": calls_in_types,
                                     "call_cost_mb": round(call_cost_in_types_mb, 2),
                                     "raw_mb": per_inst_raw["mb"],
                                     "raw_kb_per_unit": per_inst_raw["kb_per_unit"]}
    loans_delta = delta(base_nt, loans_nt, "proper_mb") if loans_nt else None

    # ---- the body axis, cross-check ---------------------------------------
    axis, seen = [], set()
    for key, s in sorted(summary.items()):
        if s["label"].startswith("bodies-") and s["bodies"] and s["label"] not in seen:
            seen.add(s["label"])
            axis.append({"bodies": s["bodies"], "proper_mb": s["proper_mb"],
                         "window_mb": s["window_mb"], "nodes": s["nodes"],
                         "rep_count": s["rep_count"], "label": s["label"],
                         "spread_mb": s["spread_mb"]})
    axis.sort(key=lambda r: r["bodies"])
    # A cell whose own two reps disagree by more than a megabyte is not a point on
    # an axis of this size: it is reported as measured and left out of the fit.
    usable = [r for r in axis if (r.get("spread_mb") or 0) <= 1.0]
    dropped = [r for r in axis if r not in usable]
    axis_fit = fit_ols([r["bodies"] for r in usable],
                       [r["proper_mb"] for r in usable]) if len(usable) >= 2 else None
    if axis_fit:
        axis_fit["fit_bodies"] = [r["bodies"] for r in usable]
        axis_fit["excluded"] = [{"bodies": r["bodies"], "spread_mb": round(r["spread_mb"], 2)}
                                for r in dropped]
        axis_fit["kb_per_body"] = round(axis_fit["slope_mb_per_unit"] * 1024.0, 3)

    # ---- the tier's own counts at the rung it was measured at -------------
    items_100k = base_nt["bodies"]
    per_item = {
        "nodes": base_nt["nodes"] / items_100k if items_100k else None,
        "instantiations": (base_nt["instantiations"] or 0) / items_100k if items_100k else None,
        "calls": (base_nt["calls"] or 0) / items_100k if items_100k else None,
        "proper_mb": base_nt["proper_mb"] / items_100k if items_100k else None,
        "coherence_mb": base_nt["coherence_mb"] / items_100k if items_100k else None,
    }

    # ---- the composition at the rung the family was run at ----------------
    # Nested differences, each between two arms measured in the same session: the
    # two passes that share the boundary pair, then the items/bodies line from the
    # stub arm, then what the bodies' own content costs from the three knobs.
    stub_nt = pick("stub-nt")
    window = base_nt["window_mb"]
    coherence = base_nt["coherence_mb"]
    proper = base_nt["proper_mb"]
    bodies_proper = proper - stub_nt["proper_mb"]
    per_inst_mb = (base_nt["instantiations"] or 0) * (per_inst["kb_per_unit"] or 0) / 1024.0
    per_call_mb = (base_nt["calls"] or 0) * (per_call["kb_per_unit"] or 0) / 1024.0
    region_mb = loans_delta if loans_delta is not None else 0.0  # base minus loans
    # The per-node arm's own answer is negative (adding nodes does not grow the
    # window at this density), so its row publishes the *band* rather than a
    # floored zero, and the residual is taken against the arm's own sign: a clamp
    # here would make the composition close by construction.
    node_raw_mb = (base_nt["nodes"] or 0) * (per_node["kb_per_unit"] or 0) / 1024.0
    node_mb = max(0.0, node_raw_mb)
    node_band_mb = max(abs(per_node["mb"] or 0.0), ctrl_nt["proper_spread_mb"] or 0.0)
    body_residual = bodies_proper - per_inst_mb - region_mb - per_call_mb
    tyckres_mb = (base_nt["nodes"] or 0) * TYCKRES_BYTES_PER_NODE / (1024.0 * 1024.0)

    def row(component, mb, basis, how, droppable):
        return {"component": component, "mb": round(mb, 2),
                "share_of_window": round(100.0 * mb / window, 1) if window else None,
                "basis": basis, "how": how, "droppable_after_check": droppable}

    composition = [
        row("impl coherence, inside the same boundary pair", coherence,
            "measured (its own pass row)",
            "`coherence_checking`'s `rss_start`..`rss_end`, every rep of every arm", "no"),
        row("the type checker on items and signatures", stub_nt["proper_mb"],
            "measured (stub arm)",
            "the same crate with every `probe_*` body replaced by `unimplemented!()`", "no"),
        row("the type checker on bodies", bodies_proper,
            "measured (base - stub)", "the two rows above, subtracted", "partly"),
        row("of which distinct generic instantiations", per_inst_mb,
            "measured (paired arm)",
            "%d instantiations x %.2f kB, `types` minus `ctrl`"
            % (base_nt["instantiations"], per_inst["kb_per_unit"] or 0), "no"),
        row("of which region and borrowing state", region_mb,
            "measured (paired crate)", "`base` minus `loans=False`, same items", "partly"),
        row("of which generic calls (inference, substitution)", per_call_mb,
            "measured (paired arm)",
            "%d calls x %.2f kB, `infer` minus `ctrl`"
            % (base_nt["calls"], per_call["kb_per_unit"] or 0), "yes"),
        row("of which per-node `TypeckResults` tables", node_mb,
            "not resolvable on `proper` (band %.1f MB)" % node_band_mb,
            "%d nodes: `ctrl` minus `pad` is %.1f MB on the type checker's own part (`proper`) "
            "over %d added nodes against a %.1f MB rep spread, so the band includes zero; the "
            "layout arithmetic gives %.1f MB"
            % (base_nt["nodes"], per_node["mb"] or 0.0, per_node["units"] or 0,
               ctrl_nt["proper_spread_mb"] or 0.0, tyckres_mb),
            "yes"),
        row("of which unattributed", body_residual,
            "residual (band %.1f MB)" % node_band_mb,
            "what the three knobs leave; the per-node arm's own band is the size of it, so no "
            "instrument here separates the two", "no"),
    ]
    total_window = window
    droppable_mb = per_call_mb + node_mb

    # ---- the 1M answer: each component's share of the map's own window -----
    window_1m = fmap["slopes"]["type checking: `Ty` interner, inference tables, "
                             "`TypeckResults`"]["mb_by_lines"]["1000000"]
    attribution = {
        "window_mb_1m": window_1m,
        "source": "experiments/frontend-1m/map.json, the no-profile ledger arm",
        "basis": ("shares measured at %d lines with paired arms, applied to the 1M total: a "
                  "composition, not an independent 1M measurement" % base_nt["lines"]),
        "parts": [{"component": r["component"],
                   "mb": round(window_1m * r["share_of_window"] / 100.0, 1),
                   "share_of_window": r["share_of_window"], "basis": r["basis"],
                   "droppable_after_check": r["droppable_after_check"]}
                  for r in composition],
        "droppable_measured_mb": round(window_1m * droppable_mb / window, 1),
        "droppable_arithmetic_mb": round(window_1m * (per_call_mb + tyckres_mb) / window, 1),
        "typeckresults_mb_at_rung": round(tyckres_mb, 1),
        "typeckresults_note": ("%d B/node x %d nodes at %d lines; the same per-node cost at "
                               "the tier's 1M node count would be %.1f MB"
                               % (TYCKRES_BYTES_PER_NODE, base_nt["nodes"], base_nt["lines"],
                                  tyckres_mb * 10)),
        # The one term with two readings at 1M. Both are carried: the rung's
        # 20.3 MB, scaled either by the window's own growth (the basis every
        # other part of this attribution uses) or by the crate's node count
        # growing with its lines. They disagree by the ratio printed here, and
        # the arithmetic ceiling uses the first, so the second is published
        # beside it rather than dropped.
        "typeckresults_1m_window_scaled_mb": round(window_1m * round(tyckres_mb, 1) / window, 1),
        "typeckresults_1m_node_scaled_mb": round(tyckres_mb * 10, 1),
        "typeckresults_1m_disagreement": round(
            (tyckres_mb * 10) / (window_1m * tyckres_mb / window), 2),
        "droppable_arithmetic_node_scaled_mb": round(
            window_1m * per_call_mb / window + tyckres_mb * 10, 1),
    }


    # ---- the ladder: what this directory measured, and the map's rungs -----
    # A rung this directory measured is quoted from its own cells, with the
    # allocator basis and the host on the row; a rung it did not measure is quoted
    # from the map and labelled as the map's. Per-Mloc is a density, never a slope.
    measured = {}
    for key, c in sorted(summary.items()):
        if c["knob"] == "base" and c["rep_count"] >= 1:
            # one row per rung: the trim-on arm where both exist, so a rung is quoted
            # on one basis and the row says which
            if c["lines"] not in measured or c["allocator"] == "default":
                measured[c["lines"]] = c
    ladder = []
    for line in sorted(set(list(measured) + [int(k) for k in fmap["rungs"]])):
        if line in measured:
            c = measured[line]
            ladder.append({"lines": line, "window_mb": round(c["window_mb"], 2),
                           "source": "this directory (device, %s, %d rep%s)"
                                     % (c["allocator"], c["rep_count"],
                                        "" if c["rep_count"] == 1 else "s"),
                           "window_repeatability_mb": round(c["spread_mb"], 2),
                           "reps": c["rep_count"]})
        else:
            mb = fmap["slopes"]["type checking: `Ty` interner, inference tables, "
                                 "`TypeckResults`"]["mb_by_lines"][str(line)]
            row = fmap["rungs"][str(line)]
            ladder.append({"lines": line, "window_mb": mb,
                           "source": "map.json (Colab, trim on, one rep per arm)",
                           "window_repeatability_mb":
                           abs(row["repeatability"]["window_diffs_mb"]["typeck"]),
                           "reps": 1})
    map_key = ("type checking: `Ty` interner, inference tables, `TypeckResults`")
    for row in ladder:
        row["mb_per_mloc"] = round(row["window_mb"] / (row["lines"] / 1e6), 1)
        if str(row["lines"]) in fmap["slopes"][map_key]["mb_by_lines"]:
            row["map_mb"] = fmap["slopes"][map_key]["mb_by_lines"][str(row["lines"])]

    # ---- the slope: the fit, its model, and the residual beside it ---------
    # A fit never carries a gate here. The row is the model, the held-out point,
    # the residual, and the rungs this directory actually measured.
    def fit_holdout(rows):
        if len(rows) < 3:
            return None
        train, hold = rows[:-1], rows[-1]
        fit = fit_ols([r["lines"] for r in train], [r["window_mb"] for r in train])
        if not fit:
            return None
        pred = fit["intercept_mb"] + fit["slope_mb_per_unit"] * hold["lines"]
        return {"model": "least squares on %s" % "/".join(str(r["lines"]) for r in train),
                "fit_rungs": [r["lines"] for r in train],
                "fit_intercept_mb": round(fit["intercept_mb"], 2),
                "fit_mb_per_mline": round(fit["slope_mb_per_unit"] * 1e6, 2),
                "hold_out_lines": hold["lines"],
                "predicted_mb": round(pred, 2),
                "measured_mb": hold["window_mb"],
                "residual_mb": round(hold["window_mb"] - pred, 2),
                "residual_pct": round(100.0 * (hold["window_mb"] - pred) / pred, 2)}

    here = [r for r in ladder if r["source"].startswith("this directory")]
    own_fit = fit_holdout(here) if len(here) >= 3 else None
    # the map's own series, read from the map: a fit that mixed this host's rung into
    # the map's would be a fit of two hosts
    mrows = [{"lines": int(k), "window_mb": v,
              "window_repeatability_mb": abs(
                  fmap["rungs"][k]["repeatability"]["window_diffs_mb"]["typeck"])}
             for k, v in sorted(fmap["slopes"][map_key]["mb_by_lines"].items(),
                                key=lambda kv: int(kv[0]))]
    fit2 = fit_ols([r["lines"] for r in mrows[:2]], [r["window_mb"] for r in mrows[:2]])
    pred_1m = fit2["intercept_mb"] + fit2["slope_mb_per_unit"] * 1000000
    measured_1m = [r for r in mrows if r["lines"] == 1000000][0]["window_mb"]
    slope = {
        "verdict": ("not settled at this head: this directory measured %s lines on the device "
                    "and no rung above them, and the map's own 1M rung cannot be re-measured "
                    "here (Colab refused, CI cannot hold it, the device holds it with difficulty)"
                    % (" and ".join("%s" % r["lines"] for r in here) if here else "no rung")),
        "measured_here": [{"lines": r["lines"], "window_mb": r["window_mb"], "reps": r["reps"],
                           "repeatability_mb": r["window_repeatability_mb"]} for r in here],
        "own_fit": own_fit,
        "map_fit": {"rungs": [250000, 500000],
                    "intercept_mb": round(fit2["intercept_mb"], 2),
                    "mb_per_mline": round(fit2["slope_mb_per_unit"] * 1e6, 2),
                    "predicted_1m_mb": round(pred_1m, 2),
                    "measured_1m_mb": measured_1m,
                    "excess_mb": round(measured_1m - pred_1m, 2),
                    "excess_pct": round(100.0 * (measured_1m - pred_1m) / pred_1m, 2),
                    "window_repeatability_1m_mb": [r for r in mrows
                                                   if r["lines"] == 1000000][0]
                    ["window_repeatability_mb"]},
        "two_rung_fit": {"rungs": [250000, 500000],
                         "intercept_mb": round(fit2["intercept_mb"], 2),
                         "mb_per_mline": round(fit2["slope_mb_per_unit"] * 1e6, 2)},
        "predicted_1m_mb": round(pred_1m, 2),
        "measured_1m_mb": measured_1m,
        "excess_mb": round(measured_1m - pred_1m, 2),
        "excess_pct": round(100.0 * (measured_1m - pred_1m) / pred_1m, 2),
        "window_repeatability_1m_mb": [r for r in mrows
                                       if r["lines"] == 1000000][0]["window_repeatability_mb"],
        "excess_over_repeatability": round(
            (measured_1m - pred_1m)
            / [r for r in mrows if r["lines"] == 1000000][0]["window_repeatability_mb"], 2),
    }

    live = []
    for label in ("base-nt", "ctrl-k16-nt", "types-k16-nt", "stub-nt"):
        s = pick(label)
        if not s:
            continue
        live.append({"label": s["label"], "window_mb": round(s["window_mb"], 2),
                     "residual_mb": round(median([r["residual_mb"] for r in s["reps"]]), 2),
                     "rep_count": s["rep_count"], "allocator": s["allocator"]})

    return {
        "inputs": {"cells": os.path.relpath(os.path.join(HERE, "..", "cells"), ROOT),
                   "map": os.path.relpath(args.map, ROOT),
                   "store": os.path.relpath(args.store, ROOT)},
        "rung": base_nt["lines"],
        "basis": {"unit": "MB = kB/1024 (MiB); window = type_check_crate start..end boundary",
                  "allocator": "no-trim for the family (glibc trim disabled); the map's rungs are trim on",
                  "rustc": cells["%d:base-nt" % rung]["rustc"]["verbose"],
                  "node_counts": "-Zinput-stats, Expr+Pat+Local"},
        "cells": [summary[k] for k in sorted(summary)],
        "family_rung": rung,
        "fingerprints": dict(
            # the rungs the map measured: its own fixture digests, so a ladder arm
            # generated here is checked against the crate the map's number is on
            {str(int(k)): v["fixture"]["tree_digest"] for k, v in fmap["rungs"].items()},
            **{str(c["lines"]): c["tree_digest"]
               for c in summary.values() if c["knob"] == "base"}),
        "per_item": ({k: (None if v is None else round(v, 3)) for k, v in per_item.items()}),
        "per_unit": {"per_node": per_node, "per_instantiation": per_inst,
                     "per_generic_call": per_call, "per_sink_call": per_sink,
                     "regions_mb": None if loans_delta is None else round(loans_delta, 2)},
        "body_axis": {"cells": axis, "fit": axis_fit},
        "composition": composition,
        "composition_total_mb": round(total_window, 2),
        "attribution_1m": attribution,
        "ladder": ladder,
        "slope": slope,
        "live_vs_retained": live,
    }


BEGIN = ("<!-- typeck-window:claims (rendered from split.json by "
         "experiments/typeck-window/scripts/split.py; re-derived and compared by the same file) -->")
END = "<!-- /typeck-window:claims -->"


def block(text):
    a = text.find(BEGIN)
    b = text.find(END)
    if a < 0 or b < 0:
        return None
    return text[a + len(BEGIN):b].strip("\n")


def render(split):
    """The published block: the two tables, the per-body residual, the 1M sentence.

    Every number this README publishes is inside this block, every row names the
    instrument it came from, and every ratio prints both operands in one unit,
    because this text is the only place the figures are published.
    """
    base = [c for c in split["cells"]
            if c["label"] == "base-nt" and c["lines"] == split["family_rung"]][0]
    un = [r for r in split["composition"] if r["component"].startswith("of which unattributed")][0]
    out = ["| component | MB of the %d-line window | share | basis |" % split["family_rung"],
           "|---|---:|---:|---|"]
    for row in split["composition"]:
        name = row["component"]
        if name.startswith("of which "):
            name = "&nbsp;&nbsp;&nbsp;&nbsp;" + name
        out.append("| %s | %s | %s%% | %s |" % (name, row["mb"], row["share_of_window"],
                                                row["basis"]))
    out.append("| **the window the map calls type checking** | **%s** | **100.0%%** | "
               "measured (pass boundaries, all reps) |" % split["composition_total_mb"])
    out.append("")
    arms = ("base", "pad", "ctrl", "infer", "types", "obl", "loans", "stub")
    spreads = ", ".join(
        "%s %.2f" % (c["label"].replace("-nt", ""), c["spread_mb"])
        for name in arms
        for c in [next((x for x in split["cells"]
                        if x["label"].replace("-nt", "").split("-k")[0] == name
                        and x["rep_count"] > 1 and x["allocator"] == "no-trim"), None)]
        if c)
    out.append("Rep-to-rep spread of the window (max minus min over reps, MB): %s." % spreads)
    out.append("")
    out.append("| per-unit cost | cost per unit | measured from |")
    out.append("|---|---|---|")
    pu = split["per_unit"]
    out.append("| one HIR node | not resolvable on `proper`: %.1f MB over %d added nodes, "
               "band %.1f MB (the arm's own rep spread) | `ctrl` minus `pad`; the layout "
               "arithmetic for `TypeckResults` is 73 B/node |"
               % (pu["per_node"]["mb"], pu["per_node"]["units"], pu["per_node"]["band_mb"]))
    corr = pu["per_instantiation"].get("corrected_for") or {}
    out.append("| one distinct generic instantiation | %s kB (%.1f kB before taking out the "
               "%d calls the arm also adds, %s MB) | `types` minus `ctrl`, %d instantiations, "
               "%.1f MB |" % (round(pu["per_instantiation"]["kb_per_unit"] or 0, 2),
                              round(corr.get("raw_kb_per_unit") or 0, 2),
                              corr.get("calls_in_arm") or 0, corr.get("call_cost_mb") or 0,
                              pu["per_instantiation"]["units"], pu["per_instantiation"]["mb"]))
    out.append("| one generic call | %s kB | `infer` minus `ctrl`, %d calls, %.1f MB |"
               % (round(pu["per_generic_call"]["kb_per_unit"] or 0, 2),
                  pu["per_generic_call"]["units"], pu["per_generic_call"]["mb"]))
    out.append("| one impl-selecting call with a projection | %s kB | `obl` minus `ctrl`, "
               "%d calls, %.1f MB |" % (round(pu["per_sink_call"]["kb_per_unit"] or 0, 2),
                                         pu["per_sink_call"]["units"], pu["per_sink_call"]["mb"]))
    out.append("")
    fit = split["body_axis"]["fit"]
    plain_kb = fit["kb_per_body"]
    tier_kb = split["composition"][2]["mb"] * 1024.0 / base["bodies"]
    out.append("")
    out.append("A body with no generic content costs %s kB (body axis: %s bodies, largest "
               "residual %s MB); the tier's own bodies cost %s kB each, %sx that, so the "
               "difference is their generic content and not their size."
               % (plain_kb, "/".join(str(b) for b in fit["fit_bodies"]),
                  round(fit["max_abs_residual_mb"], 2), round(tier_kb, 2),
                  round(tier_kb / plain_kb, 1)))
    out.append("Unattributed per body: %s kB (%s MB over %d bodies)."
               % (round(1000.0 * un["mb"] / base["bodies"], 2), un["mb"], base["bodies"]))
    out.append("")
    out.append("| lines | window | the map's own reading of the same crate | MB per Mloc | basis |")
    out.append("|---|---:|---:|---:|---|")
    for row in split["ladder"]:
        out.append("| %d | %s MB | %s | %s | %s |"
                   % (row["lines"], row["window_mb"],
                      ("%s MB" % row["map_mb"]) if row.get("map_mb") else "not measured there",
                      row["mb_per_mloc"], row["source"]))
    out.append("")
    a = split["attribution_1m"]
    top = [p for p in a["parts"] if not p["component"].startswith("of which")]
    nested = [p for p in a["parts"] if p["component"].startswith("of which")]
    bodies_mb = [p for p in top if "on bodies" in p["component"]][0]["mb"]
    out.append("At 1M, by that composition: %s, %s, and %s of which %s." % (
        "%s %.1f MB" % (top[0]["component"], top[0]["mb"]),
        "%s %.1f MB" % (top[1]["component"], top[1]["mb"]),
        "%s %.1f MB" % (top[2]["component"], bodies_mb),
        ", ".join("%s %.1f MB" % (p["component"].replace("of which ", ""), p["mb"])
                  for p in nested)))
    sl = split["slope"]
    out.append("")
    out.append("| slope | MB |")
    out.append("|---|---:|")
    mf = sl["map_fit"]
    out.append("| model: least squares through the map's %s rungs (%s MB per Mline, intercept "
               "%s MB) | predicted at 1M: %s |"
               % ("/".join(str(r) for r in mf["rungs"]), mf["mb_per_mline"],
                  mf["intercept_mb"], mf["predicted_1m_mb"]))
    out.append("| held out: 1M measured | %s |" % mf["measured_1m_mb"])
    out.append("| the fit's residual at that point | %s (%s%%) |"
               % (mf["excess_mb"], mf["excess_pct"]))
    out.append("| that residual against the window's published repeatability at 1M (%s MB) | %sx |"
               % (mf["window_repeatability_1m_mb"], sl["excess_over_repeatability"]))
    out.append("| **verdict** | **%s** |" % sl["verdict"])
    if sl["own_fit"]:
        of = sl["own_fit"]
        out.append("")
        out.append("This directory's own rungs, fitted and held out the same way: model "
                   "least squares on %s, held out at %d, predicted %s MB against %s MB measured "
                   "(%s MB, %s%%)."
                   % ("/".join(str(r) for r in of["fit_rungs"]), of["hold_out_lines"],
                      of["predicted_mb"], of["measured_mb"], of["residual_mb"],
                      of["residual_pct"]))
    call = [p for p in split["composition"]
            if p["component"].startswith("of which generic calls")][0]
    out.append("Droppable when a function's check completes: **%s MB** of the map's **%s MB** 1M "
               "window (%s%%), **carried** from the %s-line rung — where the inference and "
               "substitution share is %s MB of a %s MB window, measured — onto that window by the "
               "measured share, not measured there."
               % (a["droppable_measured_mb"], a["window_mb_1m"],
                  round(100.0 * a["droppable_measured_mb"] / a["window_mb_1m"], 1),
                  "{:,}".format(split["family_rung"]), call["mb"],
                  split["composition_total_mb"]))
    out.append("Its ceiling, adding `TypeckResults` to the same carried share, is **%s MB** (%s%%), "
               "and `TypeckResults` is the one term with two 1M readings, %sx apart: **%s MB** "
               "window-scaled (the rung's %s MB carried by the window's own growth) against "
               "**%s MB** node-scaled (%d B per node over the rung's node count ten times over). "
               "This line uses the window-scaled reading, because every other part of this "
               "attribution is a rung share carried by the window's measured growth and a "
               "node-scaled term would not sum with them; on the node-scaled reading the ceiling "
               "is **%s MB** (%s%%)."
               % (a["droppable_arithmetic_mb"],
                  round(100.0 * a["droppable_arithmetic_mb"] / a["window_mb_1m"], 1),
                  a["typeckresults_1m_disagreement"],
                  a["typeckresults_1m_window_scaled_mb"], a["typeckresults_mb_at_rung"],
                  a["typeckresults_1m_node_scaled_mb"], TYCKRES_BYTES_PER_NODE,
                  a["droppable_arithmetic_node_scaled_mb"],
                  round(100.0 * a["droppable_arithmetic_node_scaled_mb"] / a["window_mb_1m"], 1)))
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="split", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cells", required=True, help="directory holding cells/")
    ap.add_argument("--rung", type=int, default=100000,
                    help="the rung the family was run at (default 100000)")
    ap.add_argument("--map", default=MAP)
    ap.add_argument("--store", default=STORE)
    ap.add_argument("--out", default=HERE + "/..")
    ap.add_argument("--check", action="store_true",
                    help="re-derive and compare against the committed artifact and README")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    built = build(args)
    out_path = os.path.join(args.out, "split.json")
    if args.check:
        try:
            with open(out_path) as f:
                committed = json.load(f)
        except OSError as exc:
            print(json.dumps({"error": "cannot read %s: %s" % (out_path, exc)}))
            return 2
        if committed != json.loads(json.dumps(built)):
            more = []
            for key in sorted(set(built) | set(committed)):
                if built.get(key) != committed.get(key):
                    more.append(key)
            print(json.dumps({"error": "split.json differs from the cells on: %s" % more}))
            return 2
        readme = os.path.join(args.out, "README.md")
        with open(readme) as f:
            text = f.read()
        got = block(text)
        if got is None:
            print(json.dumps({"error": "README carries no rendered block"}))
            return 2
        if got != render(committed):
            print(json.dumps({"error": "the README block is not the one split.json renders"}))
            return 2
        print(json.dumps({"ok": True, "split": out_path}))
        return 0

    os.makedirs(args.out, exist_ok=True)
    with open(out_path, "w") as f:
        json.dump(built, f, indent=1)
        f.write("\n")
    print(json.dumps({"ok": True, "split": out_path,
                      "rows": len(built["composition"]), "window_mb": built["composition_total_mb"]}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
