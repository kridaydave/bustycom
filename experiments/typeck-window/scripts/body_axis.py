#!/usr/bin/env python3
"""The typeck window against the body count, at a fixed statement count per body.

The knob family at one rung cannot separate a per-body cost from a per-node one:
every knob changes both. This axis changes only the number of bodies. The crates
come from `experiments/mir-split/scripts/gen_shape.py` -- the MIR split's own
generator, unchanged, in its `loan` shape -- so a body here is the same body that
directory counts, and the statement count per body is held at 6 while the body
count moves.

The slope of the typeck window against this axis is bytes per body with no new
nodes per body; multiplied by the tier's own 104,526 bodies it is the per-body
term of the 1M window.

  ./body_axis.py --out ~/tw/out --bodies 2500,5000,10000,20000 --stmts 6

One JSON object on stdout and `body-axis.json` under --out.
"""

import argparse
import importlib.util
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
GEN = os.path.join(ROOT, "experiments", "mir-split", "scripts", "gen_shape.py")
WINDOW = os.path.join(HERE, "window.py")


def load_window():
    spec = importlib.util.spec_from_file_location("tw_window", WINDOW)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def main(argv=None):
    ap = argparse.ArgumentParser(prog="body_axis", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", required=True)
    ap.add_argument("--bodies", default="2500,5000,10000,20000")
    ap.add_argument("--stmts", type=int, default=6)
    ap.add_argument("--shape", default="loan", choices=["loan", "noloan"])
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--no-trim", action="store_true")
    ap.add_argument("--suffix", default="")
    args = ap.parse_args(argv)

    bodies = [int(b) for b in args.bodies.split(",") if b.strip()]
    if not bodies:
        print(json.dumps({"error": "busty: --bodies named no cell"}))
        return 2
    window = load_window()
    result = {"axis": "bodies", "stmts": args.stmts, "shape": args.shape,
              "runtime": window.FE_ARMS.runtime(), "runtime_noise": window.host.noise(),
              "cells": []}
    for bodies in bodies:
        label = "bodies-%d%s" % (bodies, args.suffix)
        tree = os.path.join(args.out, "trees", "axis-" + label)
        gen = subprocess.run([sys.executable, GEN, "--shape", args.shape, "--items",
                              str(bodies), "--stmts", str(args.stmts), "--out", tree],
                             capture_output=True, text=True)
        if gen.returncode != 0:
            print(json.dumps({"error": "gen_shape failed for %d bodies: %s"
                              % (bodies, (gen.stdout or gen.stderr)[-400:])}))
            return 2
        made = json.loads(gen.stdout)
        cell_path = os.path.join(args.out, "cells", "axis-%s.json" % label)
        os.makedirs(os.path.dirname(cell_path), exist_ok=True)
        window.main(["--tree", tree, "--label", label, "--knob", "axis",
                     "--k", str(bodies), "--reps", str(args.reps), "--out", cell_path,
                     "--rustc", args.rustc]
                    + (["--no-trim"] if args.no_trim else []))
        with open(cell_path) as f:
            cell = json.load(f)
        cell["gen"] = made
        cell["bodies"] = bodies
        with open(cell_path, "w") as f:
            json.dump(cell, f, indent=1)
            f.write("\n")
        result["cells"].append({
            "label": label, "bodies": bodies, "lines": cell["fixture"]["lines"],
            "file": os.path.relpath(cell_path, args.out),
            "typeck_mb": [r["windows"]["window_kb"]["typeck"] / 1024 for r in cell["reps"]],
            "nodes": [r["input_stats"]["nodes_expr_pat_local"] for r in cell["reps"]],
        })
        print("CELL " + json.dumps(result["cells"][-1]), flush=True)

    out = os.path.join(args.out, "body-axis%s.json" % args.suffix)
    with open(out, "w") as f:
        json.dump(result, f, indent=1)
        f.write("\n")
    print("WROTE %s" % out, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
