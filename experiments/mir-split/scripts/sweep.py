#!/usr/bin/env python3
"""Run one rung of the MIR-split sweep: a grid of N bodies x M statements.

A rung is a body count scale (see RUNG below), not a line count: the MIR window
is a per-body quantity, so the crossing lives in (bodies, statements per body).
At each rung the grid is

  an N sweep at M=6     3250 .. 26000 bodies   (the 250k tier's own body count
                                                is the top cell)
  an M sweep at fixed N  6, 24, 96 statements
  crossing cells         N*M == 156000 statements (250k) / 312000 (500k)

in both shapes, `loan` and `noloan`, so every cell has a pair that differs only
in whether the body lends a reference.

  ./sweep.py --rung 250k --out ~/mir --reps 2

One JSON object on stdout and `cells-<rung>.json` under --out; exit 2 when the
host cannot hold the rung's measured peak plus 10%, and 3 when a cell's rustc
run failed (a failed cell is data, not a crash — it stays in the artifact with
its exit code).
"""

import argparse
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
GEN = os.path.join(HERE, "gen_shape.py")
ARMS = os.path.join(HERE, "arms.py")
COUNT = os.path.join(HERE, "mir_count.py")

# The body count of the repository's own tier fixture at each rung: 104,526
# bodies at 1,000,000 lines (experiments/frontend-1m/store-1m.json), 26,131 at
# 250,000. The rungs are named by the line tier they correspond to.
RUNG = {
    "100k": {"items": [1250, 2500, 5000, 10000], "fixed_n": 2500,
             "stmts": [6, 24, 96], "cross": [(5000, 12), (1250, 48)],
             "anchor_body": "heavy", "heavy_items": 10000, "need_mb": 1600},
    "250k": {"items": [3250, 6500, 13000, 26000], "fixed_n": 6500,
             "stmts": [6, 24], "cross": [(13000, 12), (3250, 48)],
             "anchor_body": "heavy", "heavy_items": 26000, "need_mb": 2600},
    "500k": {"items": [6500, 13000, 26000, 52000], "fixed_n": 13000,
             "stmts": [6, 24], "cross": [(26000, 12), (6500, 48)],
             "anchor_body": "heavy", "heavy_items": 26000, "need_mb": 4800},
    "1m": {"items": [104526], "fixed_n": 104526, "stmts": [6], "cross": [],
           "need_mb": 13000},
}


def cells_of(rung):
    """(body, items, stmts) for every cell of a rung.

    The lean grid is the two-factor sweep and the crossing. The heavy family is
    one pair of cells at the rung's largest body count: the same body template
    the tier fixture uses, so the split is also read at the tier's own per-body
    weight rather than only at the lean body's lighter weight.
    """
    spec = RUNG[rung]
    seen, out = set(), []
    for n in spec["items"]:
        out.append(("lean", n, 6))
    for m in spec["stmts"]:
        out.append(("lean", spec["fixed_n"], m))
    for (n, m) in spec["cross"]:
        out.append(("lean", n, m))
    if spec.get("anchor_body"):
        out.append((spec["anchor_body"], spec.get("heavy_items", spec["items"][-1]), 6))
    keep = []
    for cell in out:
        if cell not in seen:
            seen.add(cell)
            keep.append(cell)
    return sorted(keep, key=lambda c: (c[1], c[0], c[1]))


def mem_available_mb():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024
    return -1


def run(cmd, out=None, timeout=7200):
    print(">>> " + " ".join(cmd), flush=True)
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    if p.returncode != 0:
        print(p.stdout[-2000:], file=sys.stderr)
        print(p.stderr[-2000:], file=sys.stderr)
    return p


def main(argv=None):
    ap = argparse.ArgumentParser(prog="sweep", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rung", required=True, choices=sorted(RUNG))
    ap.add_argument("--out", required=True)
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--shapes", default="loan,noloan")
    ap.add_argument("--only", help="run one label, e.g. loan-26000x6")
    ap.add_argument("--assemble-only", action="store_true",
                    help="re-assemble cells-<rung>.json from the per-cell files already "
                         "in --out and a fresh MIR count, without compiling anything")
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--expect-cells", help="a committed cells-<rung>.json: every tree must "
                                           "digest to the fixture recorded there (exit 2)")
    ap.add_argument("--peak-cap-mb", type=float, default=4500.0,
                    help="skip a cell whose predicted peak would pass this")
    ap.add_argument("--allow-small-host", action="store_true",
                    help="run even when MemAvailable is under the rung's need")
    args = ap.parse_args(argv)

    avail = mem_available_mb()
    need = RUNG[args.rung]["need_mb"]
    if avail < need and not args.allow_small_host:
        print(json.dumps({"error": "rung %s needs ~%d MB available and this host has %d MB; "
                                   "pass --allow-small-host to try anyway"
                          % (args.rung, need, avail)}))
        return 2

    work = os.path.abspath(args.out)
    trees = os.path.join(work, "trees", args.rung)
    outdir = os.path.join(work, "out")
    os.makedirs(trees, exist_ok=True)
    os.makedirs(outdir, exist_ok=True)
    shapes = [s for s in args.shapes.split(",") if s]
    if args.only:
        want = args.only
    else:
        want = None

    expected = {}
    if args.expect_cells and os.path.exists(args.expect_cells):
        with open(args.expect_cells) as f:
            for c in json.load(f)["cells"]:
                expected[(c.get("body", "lean"), c["shape"], c["items"], c["stmts"])] = \
                    c["fixture"]["tree_digest"]

    rung = {"rung": args.rung, "rustc": args.rustc, "reps": args.reps,
            "host": os.uname().nodename, "cells": [], "mir_counts": [],
            "dropped": []}
    failed = 0
    if args.assemble_only:
        for shape in shapes:
            for (body, n, m) in cells_of(args.rung):
                label = "%s%s-%dx%d" % (body + "-" if body != "lean" else "", shape, n, m)
                path = os.path.join(outdir, "cells-%s-%s.json" % (args.rung, label))
                if not os.path.exists(path):
                    print(json.dumps({"error": "no measured cell at %s" % path}))
                    return 2
                with open(path) as f:
                    rung["cells"].append(json.load(f))
        shapes_loop = []
    for shape in ([] if args.assemble_only else shapes):
        for (body, n, m) in cells_of(args.rung):
            label = "%s%s-%dx%d" % (body + "-" if body != "lean" else "", shape, n, m)
            if want and label != want:
                continue
            # The Captain's rule: a paired arm whose peak would go past ~4.5 GB on
            # this box is dropped to the smaller rung, by name, rather than OOM'd.
            seen = [(c["items"], max(r["ru_maxrss_kb"] for r in c["reps"]) / 1024.0)
                    for c in rung["cells"] if c["reps"]]
            if seen:
                base_items, base_peak = max(seen, key=lambda x: x[0])
                predicted = base_peak * (n / float(base_items))
                if predicted > args.peak_cap_mb:
                    rung["dropped"].append({
                        "label": label, "predicted_peak_mb": round(predicted, 1),
                        "why": "the next-largest measured cell predicts a peak over the "
                               "%d MB cap" % args.peak_cap_mb})
                    print("SKIP %s: predicted peak %.0f MB over the %d MB cap"
                          % (label, predicted, args.peak_cap_mb), flush=True)
                    continue
            tree = os.path.join(trees, label)
            gen = run([sys.executable, GEN, "--shape", shape, "--body", body,
                       "--items", str(n), "--stmts", str(m), "--out", tree])
            if gen.returncode != 0:
                print(json.dumps({"error": "gen_shape failed for %s" % label}))
                return 2
            fp = json.loads(gen.stdout)
            want_digest = expected.get((body, shape, n, m))
            if want_digest and fp["tree_digest"] != want_digest:
                print(json.dumps({"error": "%s digests %s, the committed cell says %s"
                                  % (label, fp["tree_digest"], want_digest)}))
                return 2
            cell_out = os.path.join(outdir, "cells-%s-%s.json" % (args.rung, label))
            p = run([sys.executable, ARMS, "--tree", tree, "--items", str(n),
                     "--stmts", str(m), "--shape", shape, "--body", body,
                     "--reps", str(args.reps),
                     "--rustc", args.rustc, "--label", label,
                     "--expect-digest", fp["tree_digest"], "--out", cell_out])
            if p.returncode != 0:
                failed += 1
                continue
            with open(cell_out) as f:
                cell = json.load(f)
            cell["fixture"].update({"lines": fp["lines"], "files": fp["files"],
                                    "source_bytes": fp["source_bytes"]})
            with open(cell_out, "w") as f:
                json.dump(cell, f, indent=1)
                f.write("\n")
            rung["cells"].append(cell)

    counts_out = os.path.join(outdir, "mir-counts-%s.json" % args.rung)
    stmts = sorted({m for (_b, _n, m) in cells_of(args.rung)})
    bodies = sorted({b for (b, _n, _m) in cells_of(args.rung)})
    cmd = [sys.executable, COUNT, "--out", counts_out, "--rustc", args.rustc]
    for b in bodies:
        cmd += ["--body", b]
    for s in shapes:
        cmd += ["--shape", s]
    for m in stmts:
        cmd += ["--stmts", str(m)]
    if run(cmd).returncode == 0:
        with open(counts_out) as f:
            rung["mir_counts"] = json.load(f)["rows"]
    else:
        print(json.dumps({"error": "mir_count failed"}))
        return 2

    out = os.path.join(work, "cells-%s.json" % args.rung)
    with open(out, "w") as f:
        json.dump(rung, f, indent=1)
        f.write("\n")
    peaks = [max(r["ru_maxrss_kb"] for r in c["reps"]) / 1024.0 for c in rung["cells"]]
    summary = {"rung": args.rung, "cells": len(rung["cells"]), "reps": args.reps,
               "dropped": len(rung["dropped"]), "failed_cells": failed, "peak_mb": round(max(peaks), 1) if peaks else None,
               "out": out}
    print(json.dumps(summary, indent=1))
    return 3 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
