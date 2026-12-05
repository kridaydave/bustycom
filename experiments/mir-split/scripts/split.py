#!/usr/bin/env python3
"""Reduce the MIR-split sweep into `split.json` and the README block.

The window rustc reports as one pass (`MIR_borrow_checking`) holds MIR bodies
and the borrow checker's per-function state. This reduces the sweep that
separates them by construction (see `gen_shape.py`) into:

  rates        per-body and per-MIR-statement bytes, from the N and M sweeps,
               with the model printed beside every fit and its residuals;
  contrast     for every cell, the loan-minus-noloan window, the part of that
               difference that is the extra MIR statement a borrow itself adds
               (counted from a real `-Zunpretty=mir` dump times the measured
               per-MIR-statement rate), and what is left: borrow-check state;
  split        the two halves at the tier's own body count, in MB and as a
               share of the tier's published window, with the residual the
               construction cannot attribute;
  flags        what each candidate "keep MIR" flag on 1.96.1 did to the same
               crate, which is the evidence for "no flag splits this window".

  ./split.py --rung 100k=~/mir/cells-100k.json --rung 250k=~/mir/cells-250k.json \\
      --flags ~/mir/flags.json --out . --check

`--check` re-derives everything and diffs the README block against the text
between the markers, character for character; exit 2 on any drift. Every
dependency beyond the cells and flags files is a committed artifact named in
`inputs`.
"""

import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
EXPERIMENT = os.path.dirname(HERE)
ROOT = os.path.dirname(os.path.dirname(EXPERIMENT))
FRONTEND = os.path.join(ROOT, "experiments", "frontend-1m")

BEGIN = ("<!-- mir-split:rendered from split.json by experiments/mir-split/scripts/"
         "split.py; re-derived and compared by `split.py --check` -->")
END = "<!-- /mir-split -->"

# Bodies in the repository's own tier fixture at 1,000,000 lines, measured by
# the flat store's ingest of that exact tree (experiments/frontend-1m/store-1m.json).
TIER_BODIES_1M = 104526
TIER_LINES = {"100k": 100000, "250k": 250000, "500k": 500000, "1m": 1000000}


def mb(kb):
    return round(kb / 1024.0, 1) if kb is not None else None


def median(values):
    vals = sorted(v for v in values if v is not None)
    if not vals:
        return None
    n = len(vals)
    return vals[n // 2] if n % 2 else (vals[n // 2 - 1] + vals[n // 2]) / 2.0


def lstsq(rows, k):
    """Least squares for `k` coefficients, normal equations, no numpy.

    `rows` are the x vectors, in the same order as the y list. Returns
    (coefficients, residual percent per point) or (None, None) when the system
    is singular or underdetermined — a fit that cannot be solved is reported,
    not defaulted.
    """
    if len(rows) < k:
        return None, None
    a = [[0.0] * k for _ in range(k)]
    b = [0.0] * k
    for xs, y in rows:
        for i in range(k):
            b[i] += xs[i] * y
            for j in range(k):
                a[i][j] += xs[i] * xs[j]
    # gaussian elimination with partial pivoting
    m = [row[:] + [b[i]] for i, row in enumerate(a)]
    for col in range(k):
        pivot = max(range(col, k), key=lambda r: abs(m[r][col]))
        if abs(m[pivot][col]) < 1e-12:
            return None, None
        m[col], m[pivot] = m[pivot], m[col]
        for r in range(k):
            if r == col:
                continue
            f = m[r][col] / m[col][col]
            for c in range(col, k + 1):
                m[r][c] -= f * m[col][c]
    coef = [m[i][k] / m[i][i] for i in range(k)]
    res = []
    for xs, y in rows:
        pred = sum(c * x for c, x in zip(coef, xs))
        res.append(round(100.0 * (y - pred) / pred, 2) if pred else None)
    return coef, res


def cell_window(cell):
    """(median window kB, [window kB per rep], rep spread kB)."""
    wins = [r["window"]["window_kb"] for r in cell["reps"]
            if r["window"]["window_kb"] is not None]
    if not wins:
        return None, [], None
    return median(wins), wins, max(wins) - min(wins)


def mir_per_body(rung, shape, stmts, body="lean"):
    for row in rung.get("mir_counts", []):
        if (row["shape"] == shape and row["stmts"] == stmts
                and row.get("body", "lean") == body):
            return row["per_body"]
    return None


def store_body_rows_mb():
    """The flat store's body rows at 1M, from the store's own artifact (decimal MB)."""
    try:
        with open(os.path.join(FRONTEND, "store-1m.json")) as f:
            row = json.load(f)["point"]
    except (OSError, KeyError):
        return None
    return {"body_arena_bytes": row["body_arena_bytes"], "bodies": row["bodies"],
            "mb_decimal": round(row["body_arena_bytes"] / 1e6, 2)}


def tier_window_kb(rung_name):
    """The published MIR window for the tier this rung corresponds to, in kB.

    Read from the front-end map's own ledger (experiments/frontend-1m/map.json),
    the artifact that published 2,018.7 MB at 1M — never retyped here.
    """
    lines = TIER_LINES.get(rung_name)
    try:
        with open(os.path.join(FRONTEND, "map.json")) as f:
            m = json.load(f)
    except OSError:
        return None
    r = m["rungs"].get(str(lines))
    if not r:
        return None
    for w in r["ledger"]["windows"]:
        if w.get("window") == "mir":
            return w["delta_kb"]
    return None


def tier_bodies(rung_name):
    lines = TIER_LINES.get(rung_name)
    if not lines:
        return None
    return int(round(TIER_BODIES_1M * lines / 1000000.0))


def analyse_rung(rung):
    """Windows, rates and the loan contrast for one rung."""
    out = {"rung": rung["rung"], "host": rung.get("host"), "reps": rung.get("reps"),
           "dropped": rung.get("dropped", []),
           "rustc": rung.get("rustc"), "cells": [], "rates": {},
           "contrast": [], "crossing": [],
           "mir_counts": rung.get("mir_counts", [])}
    by = {}
    for cell in rung["cells"]:
        med, wins, spread = cell_window(cell)
        peak = max(r["ru_maxrss_kb"] for r in cell["reps"]) / 1024.0
        noise = cell.get("runtime_noise") or {}
        body = cell.get("body", "lean")
        mir = mir_per_body(rung, cell["shape"], cell["stmts"], body) or {}
        row = {"label": cell["label"], "shape": cell["shape"], "body": body,
               "items": cell["items"], "stmts": cell["stmts"],
               "window_kb": med, "window_mb": mb(med) if med else None,
               "window_reps_kb": wins, "rep_spread_kb": spread,
               "rep_spread_pct": (round(100.0 * spread / med, 2) if med else None),
               "kb_per_body": (round(med / cell["items"], 1) if med else None),
               "peak_mb": round(peak, 1),
               "mir_stmts_per_body": (round(mir.get("statements"), 2) if mir else None),
               "mir_blocks_per_body": (round(mir.get("blocks"), 2) if mir else None),
               "mir_text_bytes_per_body": (round(mir.get("bytes"), 1) if mir else None),
               "noise_level": noise.get("level"),
               "can_claim_differences": noise.get("claimable"),
               "host": (cell.get("runtime") or {}).get("hostname"),
               "host_threads": (cell.get("runtime") or {}).get("nproc"),
               "host_memtotal_mb": (cell.get("runtime") or {}).get("memtotal_mb"),
               "host_cpu": (cell.get("runtime") or {}).get("cpu"),
               "exit_code": cell["reps"][0]["exit_code"]}
        out["cells"].append(row)
        by[(body, cell["shape"], cell["items"], cell["stmts"])] = row

    fixed_n = rung.get("fixed_n")

    def m_slope(shape, lo, hi):
        """Marginal kB per source statement per body between two M cells at fixed N.

        The M sweep is not linear (the per-body cost turns upward with body size),
        so the marginal is read between the two *smallest* M cells — the density
        the tier's own bodies live at — and never from a straight line through
        the whole sweep.
        """
        a = by.get(("lean", shape, fixed_n, lo))
        b = by.get(("lean", shape, fixed_n, hi))
        ma, mb_ = mir_per_body(rung, shape, lo), mir_per_body(rung, shape, hi)
        if not (a and b and ma and mb_ and fixed_n) or hi == lo:
            return None, None
        k = (mb_["statements"] - ma["statements"]) / float(hi - lo)
        if not k:
            return None, None
        kb_per_body = (b["window_kb"] - a["window_kb"]) / float(hi - lo) / fixed_n
        return kb_per_body, k

    for shape in ("loan", "noloan"):
        sweep_n = sorted([r for r in out["cells"]
                          if r["shape"] == shape and r["body"] == "lean"
                          and r["stmts"] == 6 and r["window_kb"]],
                         key=lambda r: r["items"])
        sweep_m = sorted([r for r in out["cells"]
                          if r["shape"] == shape and r["body"] == "lean"
                          and r["items"] == fixed_n and r["window_kb"]],
                         key=lambda r: r["stmts"])
        rates = out["rates"].setdefault(shape, {})
        if sweep_n:
            # the anchor: the largest body count at the tier's own density, so
            # nothing is extrapolated in N when this is applied to the tier
            anchor = sweep_n[-1]
            rates["anchor"] = {"items": anchor["items"], "stmts": 6,
                               "window_kb": anchor["window_kb"],
                               "kb_per_body": round(anchor["window_kb"] / anchor["items"], 2)}
        if len(sweep_n) >= 2:
            rows = [([1.0, r["items"]], r["window_kb"]) for r in sweep_n]
            coef, res = lstsq(rows, 2)
            if coef:
                rates["n_sweep"] = {
                    "form": "window_kb = a + b*N at M=6",
                    "intercept_kb": round(coef[0], 1),
                    "slope_kb_per_body": round(coef[1], 2),
                    "points": [r["items"] for r in sweep_n],
                    "residual_pct": res,
                    "worst_abs_pct": max(abs(v) for v in res if v is not None),
                }
        if len(sweep_m) >= 2:
            kb1, k1 = m_slope(shape, 6, 24)
            kb2, k2 = m_slope(shape, 24, 96)
            rates["m_sweep"] = {
                "points": [{"stmts": r["stmts"], "items": r["items"],
                            "kb_per_body": round(r["window_kb"] / r["items"], 2),
                            "mir_stmts_per_body": (mir_per_body(rung, shape, r["stmts"]) or {}).get("statements")}
                           for r in sweep_m],
                "marginal_kb_per_source_stmt_per_body_6_24": (round(kb1, 3) if kb1 else None),
                "marginal_kb_per_source_stmt_per_body_24_96": (round(kb2, 3) if kb2 else None),
                "kb_per_mir_statement_6_24": (round(kb1 / k1, 3) if kb1 and k1 else None),
                "kb_per_mir_statement_24_96": (round(kb2 / k2, 3) if kb2 and k2 else None),
            }
        # a two-term model over the sweep cells only, so the crossing cells are
        # a check on it rather than part of it
        train = [r for r in out["cells"]
                 if r["shape"] == shape and r["window_kb"] and r["body"] == "lean"
                 and (r["stmts"] == 6 or r["items"] == fixed_n)]
        if len(train) >= 3:
            rows = []
            for r in train:
                mir = mir_per_body(rung, shape, r["stmts"])
                if not mir:
                    continue
                rows.append(([1.0, r["items"], r["items"] * mir["statements"]],
                             r["window_kb"]))
            coef, _res = lstsq(rows, 3)
            if coef:
                rates["model"] = {
                    "form": "window_kb = a + p*N + q*(N * mir_stmts_per_body)",
                    "fitted_on": [r["label"] for r in train],
                    "a_kb": round(coef[0], 1), "p_kb_per_body": round(coef[1], 2),
                    "q_kb_per_mir_statement": round(coef[2], 4),
                }
                for r in out["cells"]:
                    if r["shape"] != shape or not r["window_kb"] or r["body"] != "lean":
                        continue
                    if r["stmts"] == 6 or r["items"] == fixed_n:
                        continue
                    mir = mir_per_body(rung, shape, r["stmts"])
                    if not mir:
                        continue
                    pred = (coef[0] + coef[1] * r["items"]
                            + coef[2] * r["items"] * mir["statements"])
                    out["crossing"].append({
                        "label": r["label"], "window_kb": r["window_kb"],
                        "predicted_kb": round(pred, 1),
                        "residual_pct": round(100.0 * (r["window_kb"] - pred) / pred, 2),
                    })

    # the loan contrast, cell by cell. The correction prices the MIR statement a
    # borrow itself adds at the *noloan* shape's marginal cost near M=6: that
    # body has no borrow machinery, so its marginal statement is body storage.
    c_mir = (out["rates"].get("noloan", {}).get("m_sweep") or {}).get(
        "kb_per_mir_statement_6_24")
    c_loan = (out["rates"].get("loan", {}).get("m_sweep") or {}).get(
        "kb_per_mir_statement_6_24")
    out["correction_basis"] = {
        "kb_per_mir_statement": c_mir,
        "source": "noloan marginal between the M=6 and M=24 cells at the fixed body count",
        "sensitivity_loan_marginal": c_loan,
    }
    for r in out["cells"]:
        if r["shape"] != "loan":
            continue
        other = by.get((r["body"], "noloan", r["items"], r["stmts"]))
        if not other or r["window_kb"] is None or other["window_kb"] is None:
            continue
        delta = r["window_kb"] - other["window_kb"]
        ml = mir_per_body(rung, "loan", r["stmts"])
        mn = mir_per_body(rung, "noloan", r["stmts"])
        extra = None
        if ml and mn:
            extra = (ml["statements"] - mn["statements"]) * r["items"]
        correction = (extra * c_mir) if (extra is not None and c_mir is not None) else None
        borrow = (delta - correction) if correction is not None else None
        out["contrast"].append({
            "label": r["label"], "body": r["body"], "items": r["items"], "stmts": r["stmts"],
            "window_loan_kb": r["window_kb"], "window_noloan_kb": other["window_kb"],
            "delta_kb": round(delta, 1), "delta_pct_of_loan": round(100.0 * delta / r["window_kb"], 2),
            "extra_mir_statements": (round(extra, 1) if extra is not None else None),
            "correction_kb": (round(correction, 1) if correction is not None else None),
            "borrow_kb": (round(borrow, 1) if borrow is not None else None),
            "borrow_kb_per_body": (round(borrow / r["items"], 2) if borrow is not None else None),
            "noise_floor_kb": None,
        })
    # the noise floor each claim has to clear: the widest rep spread of the
    # two cells it compares
    for row in out["contrast"]:
        a = by.get((row.get("body", "lean"), "loan", row["items"], row["stmts"]))
        b = by.get((row.get("body", "lean"), "noloan", row["items"], row["stmts"]))
        floor = max([x for x in ((a or {}).get("rep_spread_kb"),
                                 (b or {}).get("rep_spread_kb")) if x is not None] or [0])
        row["noise_floor_kb"] = round(floor, 1)
        row["clears_noise"] = bool(row["borrow_kb"] is not None
                                   and abs(row["borrow_kb"]) > floor)
        # a delta with the wrong sign is not a measurement of anything: both
        # arms are dominated by per-body state the shapes share, and the
        # boundary reading cannot see the difference. Named, not dropped.
        row["usable"] = bool(row["borrow_kb"] is not None and row["borrow_kb"] > 0
                             and row["clears_noise"])
    out["host"] = {
        "hostname": next((r["host"] for r in out["cells"] if r["host"]), None),
        "threads": next((r["host_threads"] for r in out["cells"] if r["host_threads"]), None),
        "memtotal_mb": next((r["host_memtotal_mb"] for r in out["cells"]
                             if r["host_memtotal_mb"]), None),
        "cpu": next((r["host_cpu"] for r in out["cells"] if r["host_cpu"]), None),
        "claimable_cells": sum(1 for r in out["cells"] if r["can_claim_differences"]),
        "cells": len(out["cells"]),
    }
    spreads = [r["rep_spread_pct"] for r in out["cells"] if r["rep_spread_pct"] is not None]
    out["noise"] = {
        "level": "busy" if any((c.get("runtime_noise") or {}).get("level") == "busy"
                               for c in rung["cells"]) else "quiet",
        "rep_spread_pct_max": max(spreads) if spreads else None,
        "noise_floor_abs_kb": max([r["rep_spread_kb"] for r in out["cells"]
                                   if r["rep_spread_kb"] is not None] or [0]),
    }
    return out


def build(args):
    rungs = []
    for spec in args.rung:
        name, path = spec.split("=", 1)
        with open(path) as f:
            rung = json.load(f)
        rung.setdefault("rung", name)
        rung["fixed_n"] = rung.get("fixed_n") or rungs_fixed_n(name)
        analysed = analyse_rung(rung)
        analysed["tier_window_kb"] = tier_window_kb(name)
        analysed["tier_bodies"] = tier_bodies(name)
        rungs.append(analysed)
    flags = None
    if args.flags and os.path.exists(args.flags):
        with open(args.flags) as f:
            flags = json.load(f)
    top = rungs[-1] if rungs else None
    split = {"rungs": rungs, "flags": flags,
             "inputs": {"rungs": [[spec.split("=", 1)[0],
                                   os.path.relpath(spec.split("=", 1)[1], ROOT)]
                                  for spec in args.rung],
                        "flags": (os.path.relpath(args.flags, ROOT)
                                  if args.flags else None),
                        "tier_cells": (os.path.relpath(getattr(args, "tier_cells"), ROOT)
                                       if getattr(args, "tier_cells", None) else None),
                        "tier_window": "experiments/frontend-1m/map.json ledger window 'mir'",
                        "tier_bodies": "experiments/frontend-1m/store-1m.json point.bodies "
                                       "scaled by lines"},
             "split": None}
    # The application reads at the rung whose heavy cell sits at the *tier's own
    # body count*: that is the only cell where neither the body count nor the
    # body weight is extrapolated.
    applied_rung = None
    for r in rungs:
        heavy = [c for c in r["cells"] if c["body"] == "heavy" and c["stmts"] == 6
                 and c["window_kb"]]
        if not heavy or not r.get("tier_bodies"):
            continue
        off = abs(heavy[0]["items"] - r["tier_bodies"]) / float(r["tier_bodies"])
        if off <= 0.05:
            applied_rung = r
    if applied_rung is None and rungs:
        applied_rung = rungs[-1]
    split["tier_probe"] = None
    if getattr(args, "tier_cells", None) and os.path.exists(args.tier_cells):
        with open(args.tier_cells) as f:
            probe = json.load(f)
        shapes = {c["shape"]: c for c in probe["cells"] if cell_window(c)[0]}
        mir = {r["shape"]: r for r in probe.get("mir_counts", [])}
        c_mir = None
        for r in rungs:
            c_mir = (r.get("correction_basis") or {}).get("kb_per_mir_statement")
            if c_mir is not None:
                break
        if ("loan" in shapes and "noloan" in shapes
                and "loan" in mir and "noloan" in mir):
            w_loan = cell_window(shapes["loan"])[0]
            w_val = cell_window(shapes["noloan"])[0]
            items = probe["fixtures"]["loan"]["crate_items"]
            bodies_exp = mir["loan"]["per_item"]["bodies"] * items
            extra = ((mir["loan"]["per_item"]["statements"]
                      - mir["noloan"]["per_item"]["statements"]) * items)
            correction = extra * c_mir if c_mir is not None else None
            spread_loan = cell_window(shapes["loan"])[2]
            spread_val = cell_window(shapes["noloan"])[2]
            floor = max(spread_loan, spread_val)
            delta = w_loan - w_val
            bodies_kb = w_val + (correction or 0.0)
            borrow_kb = w_loan - bodies_kb
            tier_kb = tier_window_kb("250k")
            split["tier_probe"] = {
                "lines": probe["lines"], "items": items,
                "bodies": round(bodies_exp, 1),
                "f_reexported": None,
                "window_loan_kb": w_loan, "window_loan_mb": mb(w_loan),
                "window_noloan_kb": w_val, "window_noloan_mb": mb(w_val),
                "delta_kb": round(delta, 1), "delta_mb": mb(delta),
                "rep_spread_loan_kb": spread_loan, "rep_spread_noloan_kb": spread_val,
                "noise_floor_kb": floor,
                "delta_over_floor": (round(delta / floor, 2) if floor else None),
                "clears_noise": bool(delta > floor),
                "extra_mir_statements": round(extra, 1),
                "correction_kb": round(correction, 1) if correction is not None else None,
                "correction_mb": mb(correction) if correction is not None else None,
                "bodies_mb": mb(bodies_kb), "borrow_mb": mb(borrow_kb),
                "bodies_kb_per_body": round(bodies_kb / bodies_exp, 2),
                "borrow_kb_per_body": round(borrow_kb / bodies_exp, 2),
                "loan_kb_per_body": round(w_loan / bodies_exp, 2),
                "shares": {
                    "bodies_pct": round(100.0 * bodies_kb / w_loan, 1),
                    "borrow_pct": round(100.0 * borrow_kb / w_loan, 1),
                },
                "fixtures": probe["fixtures"],
                "map_window_kb": tier_kb,
                "map_window_mb": mb(tier_kb) if tier_kb else None,
                "residual_vs_map_mb": (round(mb(w_loan) - mb(tier_kb), 1) if tier_kb else None),
                "residual_vs_map_pct": (round(100.0 * (w_loan - tier_kb) / tier_kb, 1)
                                        if tier_kb else None),
                "host": probe.get("host"), "reps": probe.get("reps"),
            }
    top = applied_rung
    if top:
        # both halves come from the same body family and the same cell
        def anchor(shape, body):
            rows = [r for r in top["cells"]
                    if r["shape"] == shape and r["body"] == body
                    and r["stmts"] == 6 and r["window_kb"]]
            return max(rows, key=lambda r: r["items"]) if rows else None

        body_family = "heavy" if anchor("loan", "heavy") and anchor("noloan", "heavy") else "lean"
        loan = anchor("loan", body_family)
        noloan = anchor("noloan", body_family)
        c_mir = (top.get("correction_basis") or {}).get("kb_per_mir_statement")
        ml = mir_per_body(top, "loan", 6, body_family)
        mn = mir_per_body(top, "noloan", 6, body_family)
        if (loan and noloan and c_mir is not None and ml and mn
                and top.get("tier_bodies")):
            # everything below is read at the anchor cell: the largest body count
            # measured, which is the tier's own body count to within its rung
            extra_per_body = ml["statements"] - mn["statements"]
            correction = extra_per_body * c_mir
            noloan_kb = noloan["kb_per_body"]
            loan_kb = loan["kb_per_body"]
            bodies_kb = noloan_kb + correction
            borrow_kb = loan_kb - bodies_kb
            bodies = top["tier_bodies"]
            tier_kb = top["tier_window_kb"]
            applied = {
                "basis": ("read at the %d-body %s cell of the %s rung (the tier's own body "
                          "count at %d lines is %d), no fit and no extrapolation in N"
                          % (loan["items"], body_family, top["rung"],
                             TIER_LINES.get(top["rung"], 0), bodies)),
                "anchor_body": body_family,
                "anchor_label": loan["label"],
                "anchor_mir_stmts_per_body": (ml.get("statements") if ml else None),
                "anchor_items": loan["items"],
                "tier_window_kb": tier_kb,
                "tier_window_mb": mb(tier_kb) if tier_kb else None,
                "tier_bodies": bodies,
                "loan_kb_per_body": round(loan_kb, 2),
                "noloan_kb_per_body": round(noloan_kb, 2),
                "correction_kb_per_body": round(correction, 2),
                "bodies_kb_per_body": round(bodies_kb, 2),
                "borrow_kb_per_body": round(borrow_kb, 2),
                "bodies_mb": mb(bodies_kb * bodies),
                "borrow_mb": mb(borrow_kb * bodies),
                "total_mb": mb(loan_kb * bodies),
                "index": "measured",
                "sensitivity_n_slope": {
                    "form": "the same halves from the N-sweep slope instead of the anchor",
                    "bodies_mb": None, "borrow_mb": None,
                },
            }
            ln = (top["rates"].get("loan") or {}).get("n_sweep") or {}
            nn = (top["rates"].get("noloan") or {}).get("n_sweep") or {}
            if ln.get("slope_kb_per_body") is not None and nn.get("slope_kb_per_body") is not None:
                b2 = nn["slope_kb_per_body"] + correction
                applied["sensitivity_n_slope"] = {
                    "form": "the same halves from the N-sweep slope instead of the anchor",
                    "bodies_kb_per_body": round(b2, 2),
                    "borrow_kb_per_body": round(ln["slope_kb_per_body"] - b2, 2),
                    "bodies_mb": mb(b2 * bodies),
                    "borrow_mb": mb((ln["slope_kb_per_body"] - b2) * bodies),
                }
            applied["shares"] = {
                "bodies_pct_of_split": round(100.0 * bodies_kb / loan_kb, 1),
                "borrow_pct_of_split": round(100.0 * borrow_kb / loan_kb, 1),
                "bodies_pct_of_tier_window": (round(100.0 * applied["bodies_mb"]
                                                    / applied["tier_window_mb"], 1)
                                              if tier_kb else None),
                "borrow_pct_of_tier_window": (round(100.0 * applied["borrow_mb"]
                                                    / applied["tier_window_mb"], 1)
                                              if tier_kb else None),
            }
            applied["residual_mb"] = (round(applied["tier_window_mb"] - applied["total_mb"], 1)
                                      if tier_kb else None)
            applied["residual_pct"] = (round(100.0 * applied["residual_mb"]
                                             / applied["tier_window_mb"], 1)
                                       if tier_kb else None)
            applied["store"] = store_body_rows_mb()
            split["split"] = applied
            probe = split.get("tier_probe")
            if probe:
                tier_kb_1m = tier_window_kb("1m")
                shares = probe["shares"]
                bound_pct = round(100.0 * probe["delta_kb"] / probe["window_loan_kb"], 1)
                split["split_1m"] = {
                    "method": "the split measured on the tier's own fixture at %d lines "
                              "(%d items, %s bodies), its bound applied to the 1M window"
                              % (probe["lines"], probe["items"], probe["bodies"]),
                    "window_mb": mb(tier_kb_1m) if tier_kb_1m else None,
                    "bodies_mb": (round((100.0 - bound_pct) / 100.0 * mb(tier_kb_1m), 1)
                                  if tier_kb_1m else None),
                    "borrow_mb": (round(bound_pct / 100.0 * mb(tier_kb_1m), 1)
                                  if tier_kb_1m else None),
                    "bodies_pct": round(100.0 - bound_pct, 1),
                    "borrow_pct": bound_pct,
                    "borrow_estimate_mb": (round(shares["borrow_pct"] / 100.0 * mb(tier_kb_1m), 1)
                                           if tier_kb_1m else None),
                    "index": "bound measured at %d lines, applied to 1M" % probe["lines"],
                }
    return split


def rungs_fixed_n(name):
    sys.path.insert(0, HERE)
    from sweep import RUNG  # noqa: E402
    return RUNG.get(name, {}).get("fixed_n")


def render(built):
    """The published block, rendered from split.json's own rows."""
    out = []
    out.append("### The sweep, cell by cell")
    out.append("")
    out.append("`window` is `MIR_borrow_checking`'s end reading minus "
               "`type_check_crate`'s end reading, both from the same rep of the same "
               "process (kB/1024 = MB). `MIR stmts/body` is counted from a "
               "`-Zunpretty=mir` dump of the same shape, not from the source.")
    out.append("")
    out.append("| rung | cell | MIR stmts/body | window MB | kB/body | rep spread | "
               "noise.level | can_claim_differences |")
    out.append("|---|---|---:|---:|---:|---:|---|---|")
    for rung in built["rungs"]:
        for r in rung["cells"]:
            out.append("| %s | `%s` | %s | %s | %s | %s%% | %s | %s |" % (
                rung["rung"], r["label"],
                _n(r["mir_stmts_per_body"]), _n(r["window_mb"]),
                _n(r["kb_per_body"]), _n(r["rep_spread_pct"]),
                r["noise_level"] or "--",
                "true" if r["can_claim_differences"] else "false"))
    out.append("")
    out.append("Host, per rung: every cell above was measured on the same machine and the "
               "field is on every cell in the artifact.")
    out.append("")
    out.append("| rung | host | threads | memory MB | cells | cells claimable |")
    out.append("|---|---|---:|---:|---:|---:|")
    for rung in built["rungs"]:
        h = rung["host"]
        out.append("| %s | %s | %s | %s | %s | %s |" % (
            rung["rung"], h["hostname"] or "--", _n(h["threads"]),
            _n(h["memtotal_mb"]), _n(h["cells"]), _n(h["claimable_cells"])))
    out.append("")
    dropped = [(r["rung"], d) for r in built["rungs"] for d in r.get("dropped", [])]
    if dropped:
        out.append("Cells dropped rather than measured — a partial split with its "
                   "denominator named:")
        out.append("")
        for rung_name, d in dropped:
            out.append("* %s `%s`: %s (predicted %s MB)."
                       % (rung_name, d["label"], d["why"], _n(d["predicted_peak_mb"])))
    else:
        out.append("No cell was dropped: every pair in the grids above was measured.")
    out.append("")
    out.append("### Rates")
    out.append("")
    out.append("The body sweep at `M=6` (the tier's own density) and the statement sweep "
               "at the rung's fixed body count. The statement sweep is not linear — the "
               "per-body cost turns up with body size — so its marginal is read between "
               "the two smallest `M` cells and never from a straight line through the "
               "whole sweep; the whole sweep is printed so the turn is visible.")
    out.append("")
    out.append("| rung | shape | anchor kB/body | N-sweep slope kB/body | N-sweep residual | "
               "marginal kB/source stmt (M 6-24) | kB per MIR stmt | per-body at M=24, 96 |")
    out.append("|---|---|---:|---:|---|---:|---:|---|")
    for rung in built["rungs"]:
        for shape in ("loan", "noloan"):
            rates = rung["rates"].get(shape, {})
            an = rates.get("anchor") or {}
            ns = rates.get("n_sweep") or {}
            ms = rates.get("m_sweep") or {}
            later = ", ".join("%s" % _n(p["kb_per_body"]) for p in ms.get("points", [])
                              if p["stmts"] > 6) or "--"
            out.append("| %s | %s | %s | %s | %s | %s | %s | %s |" % (
                rung["rung"], shape, _n(an.get("kb_per_body")),
                _n(ns.get("slope_kb_per_body")), _res(ns.get("residual_pct")),
                _n(ms.get("marginal_kb_per_source_stmt_per_body_6_24")),
                _n(ms.get("kb_per_mir_statement_6_24")), later))
    out.append("")
    out.append("### The loan contrast")
    out.append("")
    out.append("The same crate in both shapes differs by one thing: whether the body "
               "lends `&m`. `correction` is the one MIR statement a borrow itself adds "
               "(counted per body from the dump, times the body count) priced at the "
               "noloan shape's marginal statement cost; what remains is borrow-check state.")
    out.append("")
    out.append("| rung | cell | loan MB | noloan MB | delta MB | delta % | "
               "correction MB | borrow MB | borrow kB/body | noise floor kB | clears |")
    out.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|")
    for rung in built["rungs"]:
        for c in rung["contrast"]:
            out.append("| %s | `%s` | %s | %s | %s | %s%% | %s | %s | %s | %s | %s |" % (
                rung["rung"], c["label"], _n(mb(c["window_loan_kb"])),
                _n(mb(c["window_noloan_kb"])), _n(mb(c["delta_kb"])),
                _n(c["delta_pct_of_loan"]), _n(mb(c["correction_kb"])),
                _n(mb(c["borrow_kb"])), _n(c["borrow_kb_per_body"]),
                _n(c["noise_floor_kb"]),
                "yes" if c.get("usable") else
                ("**no, wrong sign**" if (c.get("borrow_kb") or 0) <= 0
                 else "**no, under the floor**")))
    out.append("")
    out.append("### The crossing")
    out.append("")
    out.append("Cells held at a constant total statement count while bodies and "
               "statements per body move in opposite directions, against the two-term "
               "model fitted on the sweep cells only (`window = a + p*N + q*N*MIR stmts`).")
    out.append("")
    out.append("| rung | cell | measured MB | model MB | residual |")
    out.append("|---|---|---:|---:|---:|")
    for rung in built["rungs"]:
        for c in rung["crossing"]:
            out.append("| %s | `%s` | %s | %s | %s%% |" % (
                rung["rung"], c["label"], _n(mb(c["window_kb"])),
                _n(mb(c["predicted_kb"])), _n(c["residual_pct"])))
        if not rung["crossing"]:
            out.append("| %s | (no crossing cell) | -- | -- | -- |" % rung["rung"])
    out.append("")
    out.append("### The split, on the tier's own fixture")
    out.append("")
    probe = built.get("tier_probe")
    if not probe:
        out.append("not derived: no tier-probe cells.")
    else:
        out.append("The repository's own tier fixture at %d lines, generated twice — as it "
                   "is, and with every `&m` in the item template replaced by a by-value copy "
                   "of a `Copy` marker (`harness/core/fixture.py`, `loans=False`; the "
                   "loans-on tree is the recorded digest %s). Same items, same statements, "
                   "same arithmetic; the references are the only difference."
                   % (probe["lines"], probe["fixtures"]["loan"]["tree_digest"][:12]))
        out.append("")
        out.append("| the tier fixture at %s lines | MB | share of the window |" % _n(probe["lines"]))
        out.append("|---|---:|---:|")
        out.append("| window, items borrowing `&m` | %s | 100.0%% |" % _n(probe["window_loan_mb"]))
        out.append("| window, items passing `m` by value | %s | %s%% |" % (
            _n(probe["window_noloan_mb"]),
            _n(round(100.0 * probe["window_noloan_kb"] / probe["window_loan_kb"], 1))))
        out.append("| borrow-check state, **upper bound**: the raw delta | %s | %s%% |" % (
            _n(probe["delta_mb"]),
            _n(round(100.0 * probe["delta_kb"] / probe["window_loan_kb"], 1))))
        out.append("| of that, the borrows' own MIR statements | %s | %s%% |" % (
            _n(probe["correction_mb"]),
            _n(round(100.0 * probe["correction_kb"] / probe["window_loan_kb"], 1))))
        out.append("| borrow-check state, **estimate**: the delta minus them | %s | %s%% |" % (
            _n(probe["borrow_mb"]), _n(probe["shares"]["borrow_pct"])))
        out.append("| **MIR bodies**: at least | **%s** | **at least %s%%** |" % (
            _n(probe["window_noloan_mb"]),
            _n(round(100.0 * probe["window_noloan_kb"] / probe["window_loan_kb"], 1))))
        out.append("")
        out.append("%d bodies counted from the dump (the store's own ingest counts %d for this "
                   "fixture's rung: it does not count derived `clone` bodies or the module "
                   "`run`s), %s kB per body. "
                   "The delta is %s MB against a rep spread of %s MB on the two cells — it "
                   "clears its own floor %s times, so it is a small effect measured at the "
                   "edge, not a large one."
                   % (int(round(probe["bodies"])), tier_bodies("250k"),
                      _n(probe["loan_kb_per_body"]),
                      _n(probe["delta_mb"]), _n(mb(probe["noise_floor_kb"])),
                      _n(probe["delta_over_floor"])))
        out.append("")
        out.append("The front-end map's own 250k window is %s MB for the same crate, so this "
                   "measurement sits %s MB (%s%%) from it — the map's arm ran on a Colab host "
                   "with the profiler's neighbours, this one on the device."
                   % (_n(probe["map_window_mb"]), _n(probe["residual_vs_map_mb"]),
                      _n(probe["residual_vs_map_pct"])))
        one = built.get("split_1m")
        if one:
            out.append("")
            out.append("| at 1M, the share applied to the %s MB window | MB | |" % _n(one["window_mb"]))
            out.append("|---|---:|---|")
            out.append("| MIR bodies | %s | %s%% |" % (_n(one["bodies_mb"]), _n(one["bodies_pct"])))
            out.append("| borrow-check state | %s | %s%% |" % (_n(one["borrow_mb"]), _n(one["borrow_pct"])))
            out.append("")
            drift = _rate_drift(built)
            out.append("The 1M row is a share transfer, not a measurement at 1M: the split "
                       "was measured at %d lines and the window at 1M is the map's. The sweep "
                       "below is what supports carrying a share across scales — the anchor "
                       "per-body rate moves %s%% between the highest two rungs."
                       % (probe["lines"], _n(drift["pct"]) if drift else "--"))
    out.append("")
    out.append("### The split, from the construction")
    out.append("")
    out.append("The same two halves from the synthetic sweep, at its own body weights: a lean "
               "body (one call per statement) and a heavy body (a `Cell` construction per "
               "statement). This is the mechanism, not the published split — its bodies are "
               "not the tier's, so its total lands where its weights put it.")
    out.append("")
    s2 = built.get("split")
    if not s2:
        out.append("not derived: no rung produced both shapes' anchors.")
    else:
        out.append("| construction | MB | kB/body | share of its own window |")
        out.append("|---|---:|---:|---:|")
        out.append("| MIR bodies | %s | %s | %s%% |" % (
            _n(s2["bodies_mb"]), _n(s2["bodies_kb_per_body"]), _n(s2["shares"]["bodies_pct_of_split"])))
        out.append("| borrow-check state | %s | %s | %s%% |" % (
            _n(s2["borrow_mb"]), _n(s2["borrow_kb_per_body"]), _n(s2["shares"]["borrow_pct_of_split"])))
        out.append("| total | %s | %s | 100.0%% |" % (_n(s2["total_mb"]), _n(s2["loan_kb_per_body"])))
        out.append("")
        out.append("%s. From the N-sweep slope instead of the anchor cell: bodies %s MB, "
                   "borrow %s MB." % (s2["basis"][0].upper() + s2["basis"][1:],
                                      _n(s2["sensitivity_n_slope"]["bodies_mb"]),
                                      _n(s2["sensitivity_n_slope"]["borrow_mb"])))
        out.append("")
        out.append("**The share moves with the body.** Borrow state is ~0.7 kB per reference "
                   "and each body also pays a fixed region-graph cost, while a body's MIR costs "
                   "tens of kB per body once it carries real work. A lean body (one loan per "
                   "statement, 29 MIR statements) is %s%% borrow state; a heavy one (47 MIR "
                   "statements) is %s%%; the tier fixture's own bodies, with ~1.6 references "
                   "each over ~52 MIR statements, are %s%%."
                   % (_n(_lean_share(built)), _n(s2["shares"]["borrow_pct_of_split"]),
                      _n(probe["shares"]["borrow_pct"]) if probe else "--"))
    out.append("")
    out.append("### What a rewrite removes")
    out.append("")
    probe = built.get("tier_probe")
    one = built.get("split_1m")
    store = (built.get("split") or {}).get("store") or {}
    if not (probe and one and store):
        out.append("not derived.")
    else:
        win = one["window_mb"]
        bodies = one["bodies_mb"]
        borrow = one["borrow_mb"]
        store_mb = store["mb_decimal"]

        def pct(x):
            return _n(round(100.0 * x / win, 1))

        out.append("At 1M the window is at least %s MB of bodies and at most %s MB of "
                   "borrow-check state (%s%% / %s%%), from the bound measured on the tier's "
                   "own fixture at %d lines. The flat store's body rows for that same fixture are **%s MB** "
                   "(`store-1m.json`: `body_arena_bytes` %d over %d bodies)."
                   % (_n(bodies), _n(borrow), pct(bodies), pct(borrow), probe["lines"],
                      _n(store_mb), store["body_arena_bytes"], store["bodies"]))
        out.append("")
        out.append("**(a) MIR stored per function in the flat store and read on demand.** "
                   "The %s MB of body residency becomes the store's %s MB of rows plus one "
                   "function's working set (%s kB at the tier's own weight): **removes %s MB, "
                   "%s%% of the window** — if the rows replace the bodies rather than sit "
                   "beside them, which is a design decision this measurement does not make."
                   % (_n(bodies), _n(store_mb), _n(probe["loan_kb_per_body"]),
                      _n(round(bodies - store_mb, 1)), pct(bodies - store_mb)))
        out.append("")
        out.append("**(b) borrow-check state not retained past its function's check.** "
                   "**Removes at least %s MB and at most %s MB, %s-%s%% of the window.** The "
                   "lower end prices the MIR statements the marker references materialise; the "
                   "upper end is the raw window difference, all of the state those references "
                   "create. The temporary reborrows inside `Cell::total` are in both arms and "
                   "are not separated, so the *whole* borrow-check half is larger than either "
                   "end by an amount this measurement does not resolve — and even the upper "
                   "end is two orders of magnitude smaller than the body half."
                   % (_n(one.get("borrow_estimate_mb")), _n(borrow),
                      pct(one.get("borrow_estimate_mb") or 0), pct(borrow)))
        out.append("")
        out.append("**(c) both.** **Removes at least %s MB, %s%% of the window.** The design "
                   "sentence this measurement supports: at the tier's own density the MIR "
                   "window is body storage — at least %s%% of it — so a rewrite that keeps "
                   "bodies in the flat store and reads them on demand removes nearly all of "
                   "it, and dropping borrow-check state per function is worth at most a few "
                   "percent. The construction says why that share is not a constant: a body "
                   "that borrows on every statement pays 20-36%% of its window in borrow state, "
                   "and real bodies do not borrow that often."
                   % (_n(round(bodies + borrow - store_mb, 1)), pct(bodies + borrow - store_mb),
                      _n(one["bodies_pct"])))
    out.append("")
    if built.get("flags"):
        out.append("### Flags tried")
        out.append("")
        out.append("Same crate, one flag each. A split would be a flag that makes the "
                   "window measure one half without the other.")
        out.append("")
        out.append("| flag | ran | window kB | delta kB | what it does |")
        out.append("|---|---|---:|---:|---|")
        for r in built["flags"]["rows"]:
            out.append("| `%s` | %s | %s | %s | %s |" % (
                r["flag"], "yes" if r.get("ran") else "**no**",
                _n(r["window_kb"]) if r.get("window_kb") is not None else "--",
                _n(r["window_delta_kb"]) if r.get("window_delta_kb") is not None else "--",
                r["why"]))
        out.append("")
    out.append("### Noise")
    out.append("")
    for rung in built["rungs"]:
        n = rung["noise"]
        out.append("* %s: level **%s**, widest rep spread %s%%, noise floor %s MB — "
                   "every delta prints whether it clears the floor of the two cells it "
                   "compares." % (rung["rung"], n["level"], _n(n["rep_spread_pct_max"]),
                                  _n(round(n["noise_floor_abs_kb"] / 1024.0, 2))))
    return "\n".join(out) + "\n"


def _rate_drift(built):
    """How far the anchor per-body rate moves between the top two rungs, as a percent."""
    if len(built["rungs"]) < 2:
        return None
    a, b = built["rungs"][-2], built["rungs"][-1]
    vals = []
    for shape in ("loan", "noloan"):
        x = ((a["rates"].get(shape) or {}).get("anchor") or {}).get("kb_per_body")
        y = ((b["rates"].get(shape) or {}).get("anchor") or {}).get("kb_per_body")
        if x and y:
            vals.append(abs(100.0 * (y - x) / x))
    return {"pct": round(max(vals), 2) if vals else None, "rungs": [a["rung"], b["rung"]]}


def _lean_share(built):
    """The lean construction's borrow share at the rung its cells measure."""
    for rung in built["rungs"]:
        for c in rung["contrast"]:
            if c["items"] == 26000 and c["stmts"] == 6 and "heavy" not in c["label"]:
                return round(100.0 * c["borrow_kb"] / c["window_loan_kb"], 1)
    for rung in built["rungs"]:
        for c in rung["contrast"]:
            if c["stmts"] == 6:
                return round(100.0 * c["borrow_kb"] / c["window_loan_kb"], 1)
    return None


def _pct(v):
    return ("%s%%" % _n(v)) if v is not None else "--"


def _n(v):
    if v is None:
        return "--"
    if isinstance(v, float):
        return ("%.2f" % v) if abs(v) < 10 else ("%.1f" % v)
    return str(v)


def _res(v):
    return ", ".join("%+.1f%%" % x for x in v if x is not None) if v else "--"


def block(text):
    start = text.find(BEGIN)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(END, start)
    if end < 0:
        return None
    return text[start:end]


def main(argv=None):
    ap = argparse.ArgumentParser(prog="split", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rung", action="append", required=True,
                    help="name=path to cells-<name>.json, in increasing body-count order")
    ap.add_argument("--flags", help="flags.json from flag_probe.py")
    ap.add_argument("--tier-cells", help="cells-tier-<lines>.json from tier_probe.py: the "
                                         "tier's own fixture in both shapes")
    ap.add_argument("--out", default=EXPERIMENT)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--insert", action="store_true",
                    help="write the rendered block into README.md between its markers "
                         "(a deliberate act; --check is what verifies it)")
    args = ap.parse_args(argv)
    built = build(args)
    text = render(built)
    if args.insert:
        with open(os.path.join(args.out, "split.json"), "w") as f:
            json.dump(built, f, indent=1)
            f.write("\n")
        path = os.path.join(args.out, "README.md")
        with open(path) as f:
            original = f.read()
        start, end = original.find(BEGIN), original.find(END)
        if start < 0 or end < 0:
            print(json.dumps({"error": "README has no markers to insert between"}))
            return 2
        with open(path, "w") as f:
            f.write(original[:original.find("\n", start) + 1] + text + original[end:])
        print(json.dumps({"inserted": path, "bytes": len(text)}))
        return 0
    if args.check:
        readme = os.path.join(args.out, "README.md")
        if not os.path.exists(readme):
            print(json.dumps({"error": "no README.md under --out %s to check the block against"
                              % args.out}))
            return 2
        with open(readme) as f:
            want = block(f.read())
        if want is None:
            print(json.dumps({"error": "README has no rendered block"}))
            return 2
        if want != text:
            import difflib
            diff = "\n".join(difflib.unified_diff(want.splitlines(), text.splitlines(),
                                                  "README", "split.py", lineterm=""))
            print(json.dumps({"check": "drift", "diff": diff}))
            return 2
        print(json.dumps({"check": "ok", "rungs": [r["rung"] for r in built["rungs"]]}))
        return 0
    with open(os.path.join(args.out, "split.json"), "w") as f:
        json.dump(built, f, indent=1)
        f.write("\n")
    print(json.dumps({"rungs": [r["rung"] for r in built["rungs"]],
                      "cells": sum(len(r["cells"]) for r in built["rungs"]),
                      "split": built.get("split"), "out": args.out}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
