#!/usr/bin/env python3
"""The tier's own fixture, with its references taken out: the split, measured.

The sweep separates the window's two halves by construction on a crate of N
identical bodies. This script does it on the crate the front-end map measured:
the repository's own tier fixture, generated twice — once as it is, once with
every `&m` in the item template replaced by a by-value copy of a `Copy` marker
(`harness/core/fixture.py`, `loans=False`).

Same items, same statements, same types, same arithmetic; the only difference is
that the second crate never borrows. The window difference is therefore the
borrow checker's state for *these* bodies at *this* body count, with no
fixture-weight residual to explain away.

  ./tier_probe.py --lines 250000 --reps 2 --out ~/mir/probe-250k

One JSON object on stdout and `cells-tier-<lines>.json` under --out, in the
same cell schema as the sweep so one reducer reads both. Exit 2 on bad input,
3 when the fixture refused to generate.
"""

import argparse
import importlib.util
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
ARMS = os.path.join(HERE, "arms.py")
FE_ARMS = os.path.join(ROOT, "experiments", "frontend-1m", "scripts", "arms.py")


def _fe():
    spec = importlib.util.spec_from_file_location("fe_arms", FE_ARMS)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _dump_counts(rustc, tree, env):
    """(bodies, blocks, statements) of a crate's post-borrowck MIR dump."""
    p = subprocess.run([rustc, "--edition", "2021", "--crate-type", "lib",
                        "--crate-name", "tiercount", "-Zunpretty=mir",
                        os.path.join(tree, "src", "lib.rs")],
                       capture_output=True, text=True, env=env)
    if p.returncode != 0:
        return None
    bodies = blocks = statements = 0
    for line in p.stdout.splitlines():
        if line.startswith("fn "):
            bodies += 1
        elif line.startswith("    bb") and line.rstrip().endswith("{"):
            blocks += 1
        elif line.startswith("        ") and line.rstrip().endswith(";"):
            statements += 1
    return {"bodies": bodies, "blocks": blocks, "statements": statements,
            "bytes": len(p.stdout.encode())}


def main(argv=None):
    ap = argparse.ArgumentParser(prog="tier_probe", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--lines", type=int, default=250000)
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--out", required=True)
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--expect-digest", help="the recorded digest of the loans=True tree")
    args = ap.parse_args(argv)
    work = os.path.abspath(args.out)
    os.makedirs(work, exist_ok=True)
    sys.path.insert(0, ROOT)
    from harness.core import fixture  # noqa: E402

    fe = _fe()
    cells = []
    fixtures = {}
    for arm, loans in (("loan", True), ("noloan", False)):
        tree = os.path.join(work, "tier-%d-%s" % (args.lines, arm))
        try:
            got = fixture.generate(ROOT, None, lines=args.lines, dest_dir=tree,
                                   loans=loans)
        except SystemExit as exc:
            print(json.dumps({"error": "fixture refused: %s" % exc}))
            return 3
        fp = fe.tree_fingerprint(tree)
        fixtures[arm] = {"lines": fp["lines"], "files": fp["files"],
                         "source_bytes": fp["source_bytes"],
                         "tree_digest": fp["tree_digest"],
                         "leaf_items": got["items"], "leaves": got["leaves"],
                         "crate_items": got["leaves"] * got["items"]}
        if arm == "loan" and args.expect_digest and fp["tree_digest"] != args.expect_digest:
            print(json.dumps({"error": "the loans=True fixture digests %s, not the recorded %s"
                              % (fp["tree_digest"], args.expect_digest)}))
            return 2
        cell_out = os.path.join(work, "cells-tier-%d-%s.json" % (args.lines, arm))
        cmd = [sys.executable, ARMS, "--tree", tree, "--items", str(fp["lines"]),
               "--stmts", "6", "--shape", arm, "--body", "tier", "--reps",
               str(args.reps), "--rustc", args.rustc,
               "--label", "tier-%s" % arm, "--out", cell_out]
        p = subprocess.run(cmd, capture_output=True, text=True)
        if p.returncode != 0:
            print(json.dumps({"error": "arm failed for %s: %s" % (arm, p.stdout[-400:])}))
            return 2
        with open(cell_out) as f:
            cell = json.load(f)
        cell["body"] = "tier"
        cell["fixture"].update(fixtures[arm])
        cells.append(cell)
        print(">>> %s: window %s kB, peak %s MB" % (
            arm, [r["window"]["window_kb"] for r in cell["reps"]],
            round(max(r["ru_maxrss_kb"] for r in cell["reps"]) / 1024.0, 1)), flush=True)

    # per-item MIR counts from two smaller renders of the same two crates: the
    # difference of a 10k and a 20k render is one render worth of items, so the
    # per-item cost is measured rather than divided.
    env = dict(os.environ, RUSTC_BOOTSTRAP="1")
    mir_rows = []
    for arm, loans in (("loan", True), ("noloan", False)):
        totals, gens = {}, {}
        for lines in (10000, 20000):
            tree = os.path.join(work, "count-%d-%s" % (lines, arm))
            gens[lines] = fixture.generate(ROOT, None, lines=lines, dest_dir=tree,
                                           loans=loans)
            totals[lines] = _dump_counts(args.rustc, tree, env)
            if totals[lines] is None:
                print(json.dumps({"error": "dump failed at %d lines for %s" % (lines, arm)}))
                return 2
        # `items` in the generator's result is the per-leaf item count; the
        # crate's item count is leaves * items.
        n_items_10k = gens[10000]["leaves"] * gens[10000]["items"]
        n_items_20k = gens[20000]["leaves"] * gens[20000]["items"]
        per_item = {k: (totals[20000][k] - totals[10000][k]) / float(n_items_20k - n_items_10k)
                    for k in ("bodies", "blocks", "statements", "bytes")}
        mir_rows.append({"shape": arm, "body": "tier", "stmts": 6,
                         "totals": {str(k): v for k, v in totals.items()},
                         "per_item": per_item,
                         "items_10k": n_items_10k, "items_20k": n_items_20k})

    out = {"rung": "tier-%d" % args.lines, "lines": args.lines,
           "host": os.uname().nodename, "reps": args.reps,
           "rustc": fe.sh("%s -Vv" % args.rustc).replace("\n", " | "),
           "fixtures": fixtures, "cells": cells, "mir_counts": mir_rows,
           "dropped": []}
    path = os.path.join(work, "cells-tier-%d.json" % args.lines)
    with open(path, "w") as f:
        json.dump(out, f, indent=1)
        f.write("\n")
    print(json.dumps({"out": path, "fixtures": fixtures,
                      "per_item": {r["shape"]: r["per_item"] for r in mir_rows}}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
