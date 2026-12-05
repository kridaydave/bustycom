#!/usr/bin/env python3
"""Run one rung of the monomorphisation-window sweep.

A rung is a root-count scale. At each rung every cell holds the root count and
the crate's line count fixed and moves exactly one thing (see `gen_cell.py`):

  instances    n{0,R/4,R/2,R}, each with `plain` filling the root count back up,
               every instance on one type argument
  distinct     n{R/2} with 8, 64, 512 or R/2 different type arguments
  MIR size     n{R/2} with 2, 8 or 32 statements per body
  roots        n{R/4} at R/2 and 2R roots, so a root's own cost separates from
               an instance's

Reps are interleaved across cells (rep 1 of every cell, then rep 2 of every
cell) because a busy host's unpaired drift is what the pairing exists to survive.

  ./sweep.py --rung 12k --out ~/mono --reps 2

One JSON object on stdout and `cells-<rung>.json` under --out; exit 2 when the
host cannot hold the rung's measured peak plus 10% (the rung is refused rather
than half-measured), 3 when a cell's rustc run failed (a failed cell is data,
not a crash — it stays in the artifact with its exit code).
"""

import argparse
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
GEN = os.path.join(HERE, "gen_cell.py")
sys.path.insert(0, HERE)
sys.path.insert(0, ROOT)

import arms as ARMS  # noqa: E402

# Per rung: the root count, the statement count the rung's cells use unless the
# cell moves it, the distinct-type counts, and the free memory the rung needs
# (measured peak x 1.10).
RUNG = {
    "12k": {"roots": 12000, "stmts": 2, "distinct": [8, 64, 512],
            "body": [8, 32], "need_mb": 2600},
    "32k": {"roots": 32000, "stmts": 2, "distinct": [64, 4096],
            "body": [8], "need_mb": 4200},
    "64k": {"roots": 64000, "stmts": 2, "distinct": [4096],
            "body": [8], "need_mb": 7000},
    # The distinct-type axis at a fixed type *size*: the depth is held while the
    # number of distinct arguments moves, and then the depth moves at a fixed
    # count, so "more distinct types" and "bigger types" are two measurements.
    "types": {"roots": 12000, "stmts": 2, "distinct": [], "body": [],
              "need_mb": 1600,
              "cells": [(6000, 6000, 8, 2, 3), (6000, 6000, 64, 2, 3),
                        (6000, 6000, 512, 2, 3), (6000, 6000, 8, 2, 1),
                        (6000, 6000, 8, 2, 2), (6000, 6000, 8, 2, 4)]},
    # ...and the deep cell at a fixed depth, so "6,000 distinct arguments" is
    # separated from "arguments five levels deep".
    "types5": {"roots": 12000, "stmts": 2, "distinct": [], "body": [],
               "need_mb": 1600,
               "cells": [(6000, 6000, 512, 2, 5), (6000, 6000, 2048, 2, 5),
                         (6000, 6000, 6000, 2, 5)]},
}


def label(instances, plain, distinct=1, stmts=2, depth=None):
    base = "n%d-p%d-d%d-s%d" % (instances, plain, distinct, stmts)
    return base if depth is None else base + "-k%d" % depth


def cells_of(rung):
    """(label, gen args) for every cell of a rung, in the order they run."""
    g = RUNG[rung]
    if "cells" in g:
        out = []
        for instances, plain, distinct, stmts, depth in g["cells"]:
            out.append((label(instances, plain, distinct, stmts, depth),
                        ["--instances", str(instances), "--plain", str(plain),
                         "--distinct", str(distinct), "--stmts", str(stmts),
                         "--depth", str(depth)]))
        return out
    r, s = g["roots"], g["stmts"]
    out = []

    def add(n, p, d=1, st=None):
        st = s if st is None else st
        out.append((label(n, p, d, st),
                    ["--instances", str(n), "--plain", str(p),
                     "--distinct", str(d), "--stmts", str(st)]))

    add(0, r)                                  # control: every root plain
    for n in (r // 4, r // 2, r):              # instance sweep at one type
        add(n, r - n)
    for d in g["distinct"]:                    # distinct type arguments
        add(r // 2, r // 2, d=min(d, r // 2))
    add(r // 2, r // 2, d=r // 2)              # every instance its own type
    for st in g["body"]:                       # instance MIR size
        add(r // 2, r // 2, st=st)
    add(r // 4, r // 4)                        # roots at half...
    add(r // 4, r // 4 + r // 2)               # ...and at 2R
    return out


def generate(lab, gen_args, work):
    tree = os.path.join(work, "trees", lab)
    p = subprocess.run([sys.executable, GEN] + gen_args + ["--out", tree],
                       capture_output=True, text=True)
    if p.returncode != 0:
        raise SystemExit(p.stdout or p.stderr)
    return tree, json.loads(p.stdout)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="sweep", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rung", required=True, choices=sorted(RUNG))
    ap.add_argument("--out", required=True)
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--only", help="restrict to these labels (comma separated)")
    ap.add_argument("--expect-cells", type=int,
                    help="refuse (exit 3) unless exactly this many cells ran")
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--timeout", type=float, default=3600)
    args = ap.parse_args(argv)

    need = RUNG[args.rung]["need_mb"]
    avail = ARMS.FE_ARMS.mem_available_mb()
    if avail < need:
        print(json.dumps({"error": "rung %s needs ~%d MB free and this host has %d MB"
                          % (args.rung, need, avail)}))
        return 2

    want = [c.strip() for c in args.only.split(",")] if args.only else None
    plan = [(lab, ga) for lab, ga in cells_of(args.rung) if want is None or lab in want]
    if not plan:
        print(json.dumps({"error": "no cell of rung %s matches --only" % args.rung}))
        return 3
    if args.expect_cells is not None and len(plan) != args.expect_cells:
        print(json.dumps({"error": "planned %d cells, expected %d"
                          % (len(plan), args.expect_cells)}))
        return 3

    trees, gens = {}, {}
    for lab, ga in plan:
        trees[lab], gens[lab] = generate(lab, ga, args.out)

    cells = {}
    for lab, ga in plan:
        nums = dict(zip(("instances", "plain", "distinct", "stmts", "depth"),
                        [int(a) for a in ga[1::2]]))
        cells[lab] = {"label": lab, "desc": nums, "fixture": gens[lab],
                      "reps": [], "count": None}

    for rep in range(1, args.reps + 1):
        for lab, _ in plan:
            cell = ARMS.run_cell(lab, cells[lab]["desc"], trees[lab], args.out,
                                 reps=1, rustc=args.rustc, do_count=False,
                                 timeout=args.timeout, rep_tag="rep%d" % rep)
            for row in cell["reps"]:
                row["rep"] = rep
            cells[lab]["reps"].extend(cell["reps"])
            cells[lab]["runtime"] = cell["runtime"]
            cells[lab]["runtime_noise"] = cell["runtime_noise"]
            cells[lab]["rustc"] = cell["rustc"]

    for lab, _ in plan:
        cell = ARMS.run_cell(lab, cells[lab]["desc"], trees[lab], args.out,
                             reps=0, rustc=args.rustc, do_count=True,
                             timeout=args.timeout)
        cells[lab]["count"] = cell["count"]

    out = {"rung": args.rung, "cells": [cells[lab] for lab, _ in plan]}
    failed = [c["label"] for c in out["cells"]
              if any(r["exit_code"] != 0 for r in c["reps"])]
    if failed:
        out["failed_cells"] = failed
    path = os.path.join(args.out, "cells-%s.json" % args.rung)
    with open(path, "w") as f:
        json.dump(out, f, indent=1)
        f.write("\n")
    print(json.dumps({"rung": args.rung, "cells": len(plan), "failed": failed,
                      "out": path}))
    return 3 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
