#!/usr/bin/env python3
"""What the collector's walk pays per item if no instance exists at all.

`mono-window` prices the 1M window as three parts by removing instantiations, and
451.09 MB of it survives with no instance in the crate (`cells-tier-*`, the
`nongen` arm). That arm is one number; it does not say whether the bytes are a
per-item *record* the walk keeps for every item it visits, or the *body work* it
does for each — the optimized MIR `instance_mir` hands back
(`rustc_middle/src/ty/mod.rs`, `InstanceKind::Item` -> `optimized_mir`) and which
the query cache then holds for codegen.

This script moves the two axes separately at the sweep's own 12,000-root rung,
with every root plain so there is no instance, no instance set and no clone:

  --stmts S    statements per body. If the window is body work, it grows about
               S worth of MIR per root; if it is a per-item record, it is flat.
  -Zmir-opt-level=0   the same crate with the optimizer's passes off. `optimized_mir`
               still runs and still interns a body, so this subtracts the
               optimizer's *output* and leaves the copy.

Both axes are read off the same rung in one run, reps interleaved across arms, so
a busy host moves every arm together. `derive()` reduces the arms into the slopes
this experiment publishes; `cells-body.json` carries both the arms and the
reduction, and `--check` re-derives the reduction from the committed arms.

  ./walk_shape.py --out ~/.capy/work/mono/body --reps 2 --expect-arms 6

One JSON object on stdout; exit 2 on bad input or an arm that did not produce a
window, 3 when the plan resolves to no arm or to fewer arms than expected.
"""

import argparse
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, HERE)

import arms as MONO_ARMS  # noqa: E402

GEN = os.path.join(HERE, "gen_cell.py")
ARTIFACT = os.path.join(os.path.dirname(HERE), "cells-body.json")

ROOTS = 12000

# label -> (statements per body, extra rustc flags)
SHAPE = [
    ("p12000-s1", 1, []),
    ("p12000-s2", 2, []),
    ("p12000-s8", 8, []),
    ("p12000-s32", 32, []),
    ("p12000-s2-mir0", 2, ["-Zmir-opt-level=0"]),
    ("p12000-s32-mir0", 32, ["-Zmir-opt-level=0"]),
]


def generate(label, stmts, work):
    tree = os.path.join(work, "trees", label)
    p = subprocess.run([sys.executable, GEN, "--instances", "0", "--plain", str(ROOTS),
                        "--stmts", str(stmts), "--out", tree],
                       capture_output=True, text=True)
    if p.returncode != 0:
        raise SystemExit(p.stdout or p.stderr)
    return tree, json.loads(p.stdout)


def _mean(xs):
    return sum(xs) / float(len(xs)) if xs else None


def _fit(xs, ys):
    """Least squares y = a + b x over points that all exist."""
    n = len(xs)
    mx, my = _mean(xs), _mean(ys)
    sxx = sum((x - mx) ** 2 for x in xs)
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    b = sxy / sxx if sxx else None
    return (my - b * mx if b is not None else None), b


def derive(cells):
    """The published reduction: slopes, a fixed per-item term, and the mir0 share.

    Every number is a difference of two arms' own means in kB, and every row says
    whether the difference clears the wider of the two arms' own rep spreads
    (`clears`), which is the only bar this host lets a difference over.
    """
    by = {}
    for cell in cells:
        windows = [r["ledger"]["window_kb"] for r in cell["reps"]
                   if r["ledger"]["window_kb"] is not None]
        spread = (max(windows) - min(windows)) if windows else None
        by[cell["label"]] = {
            "stmts": cell["desc"]["stmts"],
            "flags": cell.get("flags", []),
            "window_kb": _mean(windows),
            "spread_kb": spread,
            "reps": len(windows),
            "items": (cell.get("count") or {}).get("mono_items_total"),
            "peaks_mib": [r["ru_maxrss_kb"] / 1024.0 for r in cell["reps"] if r["ru_maxrss_kb"]],
        }
    for row in by.values():
        row["per_item_kb"] = (row["window_kb"] / row["items"]
                              if row["window_kb"] is not None and row["items"] else None)
        row["per_root_kb"] = (row["window_kb"] / ROOTS if row["window_kb"] is not None else None)
        row["peak_mib"] = _mean(row["peaks_mib"]) if row["peaks_mib"] else None

    def pair(a, b):
        """Per-statement cost between two plain arms, and whether it clears."""
        if not (a in by and b in by):
            return None
        wa, wb = by[a]["window_kb"], by[b]["window_kb"]
        ds = by[b]["stmts"] - by[a]["stmts"]
        if wa is None or wb is None or not ds:
            return None
        delta = wb - wa
        spread = max(by[a]["spread_kb"] or 0, by[b]["spread_kb"] or 0)
        return {"from": a, "to": b, "delta_kb": delta,
                "per_statement_per_root_kb": delta / float(ds * ROOTS),
                "spread_kb": spread, "clears": abs(delta) > spread}

    plain = [lab for lab, _, flags in SHAPE if not flags and lab in by
             and by[lab]["window_kb"] is not None]
    xs = [by[lab]["stmts"] for lab in plain]
    ys = [by[lab]["window_kb"] for lab in plain]
    fit = {"points": plain, "per_statement_per_root_kb": None,
           "intercept_kb": None, "holdout_kb": None}
    if len(plain) >= 3:
        # Fit on everything but the smallest body, and predict it: the held-out
        # residual is the only thing that says the line describes these rungs.
        held = plain[0]
        hx = [by[lab]["stmts"] for lab in plain[1:]]
        hy = [by[lab]["window_kb"] for lab in plain[1:]]
        a, b = _fit(hx, hy)
        fit["per_statement_per_root_kb"] = b / ROOTS if b is not None else None
        fit["intercept_kb"] = a
        fit["held_out"] = held
        fit["predicted_kb"] = a + b * by[held]["stmts"] if b is not None else None
        fit["holdout_kb"] = (by[held]["window_kb"] - fit["predicted_kb"]
                             if b is not None else None)
        fit["holdout_pct"] = (100.0 * fit["holdout_kb"] / by[held]["window_kb"]
                              if b is not None and by[held]["window_kb"] else None)
        fit["intercept_per_item_kb"] = (a / by[held]["items"]
                                        if by[held]["items"] else None)
    shares = {}
    for stmts in sorted({s for _, s, f in SHAPE if not f}):
        base = "p12000-s%d" % stmts
        off = "p12000-s%d-mir0" % stmts
        if base in by and off in by and by[base]["window_kb"] and by[off]["window_kb"] is not None:
            d = by[base]["window_kb"] - by[off]["window_kb"]
            spread = max(by[base]["spread_kb"] or 0, by[off]["spread_kb"] or 0)
            shares[base] = {"base_kb": by[base]["window_kb"], "mir0_kb": by[off]["window_kb"],
                            "delta_kb": d, "share_pct": 100.0 * d / by[base]["window_kb"],
                            "spread_kb": spread, "clears": abs(d) > spread}
    return {
        "rung": {"roots": ROOTS, "plain": ROOTS},
        "arms": by,
        "statement_pairs": [p for p in (pair("p12000-s1", "p12000-s2"),
                                        pair("p12000-s2", "p12000-s8"),
                                        pair("p12000-s8", "p12000-s32"),
                                        pair("p12000-s2", "p12000-s32")) if p],
        "fit": fit,
        "mir0": shares,
        "kept_kb": (by["p12000-s2-mir0"]["window_kb"] if "p12000-s2-mir0" in by
                    and by["p12000-s2-mir0"]["window_kb"] is not None else None),
    }


def main(argv=None):
    ap = argparse.ArgumentParser(prog="walk_shape", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=".")
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--only", help="restrict to these labels (comma separated)")
    ap.add_argument("--expect-arms", type=int,
                    help="refuse (exit 3) unless exactly this many arms ran")
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--timeout", type=float, default=3600)
    ap.add_argument("--check", action="store_true",
                    help="re-derive the reduction from the committed artifact and compare")
    ap.add_argument("--agrees", metavar="ARTIFACT",
                    help="compare a fresh run against a committed artifact, within each arm's own rep spread")
    args = ap.parse_args(argv)

    if args.check:
        with open(ARTIFACT) as f:
            committed = json.load(f)
        again = derive(committed["cells"])
        if again != committed["derived"]:
            print(json.dumps({"error": "committed reduction does not re-derive",
                              "committed": committed["derived"], "derived": again}))
            return 2
        print(json.dumps({"ok": True, "artifact": ARTIFACT,
                          "arms": len(committed["cells"])}))
        return 0

    if args.agrees:
        # A fresh run is compared at the noise the host can hold, never for equality:
        # two reps of one arm differ by up to their own spread, so a re-measurement
        # inside the wider of the two spreads agrees and one outside it fails.
        with open(args.agrees) as f:
            committed = derive(json.load(f)["cells"])["arms"]
        fresh = derive(json.load(open(os.path.join(args.out, "cells-body.json")))["cells"])["arms"]
        moved = []
        for lab, row in fresh.items():
            old = committed.get(lab)
            if not old or old["window_kb"] is None or row["window_kb"] is None:
                moved.append({"arm": lab, "why": "no window on one side"})
                continue
            delta = row["window_kb"] - old["window_kb"]
            spread = max(row["spread_kb"] or 0, old["spread_kb"] or 0)
            if abs(delta) > spread:
                moved.append({"arm": lab, "fresh_kb": row["window_kb"],
                              "record_kb": old["window_kb"], "delta_kb": delta,
                              "spread_kb": spread})
        if moved:
            print(json.dumps({"error": "the fresh run does not reproduce the record",
                              "arms": moved}))
            return 2
        print(json.dumps({"ok": True, "arms": len(fresh), "agrees": args.agrees}))
        return 0

    want = [c.strip() for c in args.only.split(",")] if args.only else None
    plan = [(lab, st, fl) for lab, st, fl in SHAPE if want is None or lab in want]
    if not plan:
        print(json.dumps({"error": "no arm matches --only"}))
        return 3
    if args.expect_arms is not None and len(plan) != args.expect_arms:
        print(json.dumps({"error": "planned %d arms, expected %d"
                          % (len(plan), args.expect_arms)}))
        return 3

    trees, gens = {}, {}
    for lab, st, _ in plan:
        trees[lab], gens[lab] = generate(lab, st, args.out)

    cells = {}
    for lab, st, fl in plan:
        cells[lab] = {"label": lab,
                      "desc": {"instances": 0, "plain": ROOTS, "stmts": st},
                      "flags": fl, "fixture": gens[lab], "reps": [], "count": None}

    for rep in range(1, args.reps + 1):
        for lab, st, fl in plan:
            cell = MONO_ARMS.run_cell(lab, cells[lab]["desc"], trees[lab], args.out,
                                 reps=1, rustc=args.rustc, do_count=False,
                                 extra_flags=fl, timeout=args.timeout,
                                 rep_tag="rep%d" % rep)
            for row in cell["reps"]:
                row["rep"] = rep
            cells[lab]["reps"].extend(cell["reps"])
            cells[lab]["runtime"] = cell["runtime"]
            cells[lab]["runtime_noise"] = cell["runtime_noise"]
            cells[lab]["rustc"] = cell["rustc"]

    for lab, st, fl in plan:
        cell = MONO_ARMS.run_cell(lab, cells[lab]["desc"], trees[lab], args.out,
                             reps=0, rustc=args.rustc, do_count=True,
                             extra_flags=fl, timeout=args.timeout)
        cells[lab]["count"] = cell["count"]

    out = {"rung": "12k", "cells": [cells[lab] for lab, _, _ in plan]}
    out["derived"] = derive(out["cells"])

    # The gate: an arm with no window, a non-zero exit, or a census of zero is a
    # red result and never a zero to be averaged away. The census is part of the
    # measurement -- every per-item rate on the page divides by it.
    bad = []
    for c in out["cells"]:
        if any(r["exit_code"] != 0 for r in c["reps"]):
            bad.append({"arm": c["label"], "why": "a window rep exited non-zero"})
        elif not any(r["ledger"]["window_kb"] is not None for r in c["reps"]):
            bad.append({"arm": c["label"], "why": "no window in any rep"})
        elif (c.get("count") or {}).get("exit_code") != 0:
            bad.append({"arm": c["label"], "why": "the count arm exited non-zero"})
        elif not (c.get("count") or {}).get("mono_items_total"):
            bad.append({"arm": c["label"], "why": "the census is zero"})
    if bad:
        out["failed_arms"] = bad
        print(json.dumps({"error": "an arm did not measure", "arms": bad}))
        return 2

    path = os.path.join(args.out, "cells-body.json")
    with open(path, "w") as f:
        json.dump(out, f, indent=1)
        f.write("\n")
    print(json.dumps({"rung": "12k", "arms": len(plan), "out": path, "failed": bad}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
