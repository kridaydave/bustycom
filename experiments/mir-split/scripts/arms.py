#!/usr/bin/env python3
"""Run one cell of the MIR-split sweep: N bodies x M statements, shape loan|noloan.

One cell is one generated tree (see `gen_shape.py`) compiled by one rustc, `reps`
times, each rep its own process with `-Ztime-passes -Ztime-passes-format=json`.
The instrument is the front-end map's: `wait4` `ru_maxrss` plus a 20 ms `VmRSS`
sampler, and the pass table's boundary readings. The window this directory is
about is `MIR_borrow_checking`'s end minus `type_check_crate`'s end, both read
from the same rep of the same process — never one rep's boundary against
another's.

The parse/measure/sampler code is imported from `experiments/frontend-1m/scripts/
arms.py` rather than reimplemented, so a byte here is the same byte the map
quotes.

  ./arms.py --tree ~/mir/loan-26000x6 --items 26000 --stmts 6 --shape loan \\
      --reps 2 --out ~/mir/out/cells-a.json

One JSON object on stdout; the same object is written to --out. Exit 2 on bad
input (a missing tree, a tree whose shape does not match the argument).
"""

import argparse
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
FE = os.path.join(ROOT, "experiments", "frontend-1m", "scripts", "arms.py")


def _front_end_arms():
    spec = importlib.util.spec_from_file_location("fe_arms", FE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


sys.path.insert(0, ROOT)
from harness.core import host  # noqa: E402

FE_ARMS = _front_end_arms()

# The pass whose *start-RSS* is the window's opening and whose end-RSS is its
# close: type checking ends where MIR build + borrow checking begins.
OPEN = "type_check_crate"
CLOSE = "MIR_borrow_checking"


def window_of(table):
    """(open boundary, close boundary, window) in kB from one rep's pass table.

    `rows` is in file order and every phase has exactly one row at these
    scales; a missing row is reported rather than skipped, because a window
    computed from a table that never reached the phase is not a window.
    """
    by_pass = {}
    for row in table["rows"]:
        by_pass.setdefault(row["pass"], []).append(row)
    out = {"open_pass": OPEN, "close_pass": CLOSE,
           "open_rows": len(by_pass.get(OPEN, [])),
           "close_rows": len(by_pass.get(CLOSE, [])),
           "open_kb": None, "close_kb": None, "window_kb": None,
           "codegen_rows": table["codegen_rows"],
           "rows_present": table["rows_present"],
           "rows_in_file": table["rows_in_file"]}
    if out["open_rows"] == 1 and out["close_rows"] == 1:
        out["open_kb"] = by_pass[OPEN][0]["rss_end_kb"]
        out["close_kb"] = by_pass[CLOSE][0]["rss_end_kb"]
        out["window_kb"] = out["close_kb"] - out["open_kb"]
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(prog="arms", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tree", required=True)
    ap.add_argument("--items", required=True, type=int)
    ap.add_argument("--stmts", required=True, type=int)
    ap.add_argument("--shape", required=True, choices=["loan", "noloan"])
    ap.add_argument("--body", choices=["lean", "heavy", "tier"], default="lean")
    ap.add_argument("--reps", type=int, default=1)
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--extra-flag", action="append", default=[],
                    help="an extra rustc argument, for the flag probes")
    ap.add_argument("--label", help="cell label; defaults to <shape>-<items>x<stmts>")
    ap.add_argument("--out", required=True)
    ap.add_argument("--timeout", type=float, default=3000)
    ap.add_argument("--expect-digest", help="exit 2 unless the tree digests so")
    args = ap.parse_args(argv)

    src = os.path.join(args.tree, "src", "lib.rs")
    if not os.path.exists(src):
        print(json.dumps({"error": "no src/lib.rs in %s" % args.tree}))
        return 2
    fingerprint = FE_ARMS.tree_fingerprint(args.tree)
    if args.expect_digest and fingerprint["tree_digest"] != args.expect_digest:
        print(json.dumps({"error": "tree digest %s is not %s"
                          % (fingerprint["tree_digest"], args.expect_digest)}))
        return 2
    label = args.label or "%s%s-%dx%d" % (args.body + "-" if args.body != "lean" else "",
                                         args.shape, args.items, args.stmts)
    out_dir = os.path.join(os.path.dirname(os.path.abspath(args.out)), "raw")
    os.makedirs(out_dir, exist_ok=True)
    env = dict(os.environ, RUSTC_BOOTSTRAP="1")
    version = FE_ARMS.sh("%s -Vv" % args.rustc)

    base = [args.rustc, "--edition", "2021", "--crate-type", "lib",
            "--crate-name", "mirsplit_%s" % args.shape]

    cell = {"label": label, "shape": args.shape, "body": args.body, "items": args.items,
            "stmts": args.stmts, "fixture": fingerprint,
            "runtime": FE_ARMS.runtime(),
            "runtime_noise": host.noise(),
            "rustc": {"path": args.rustc, "verbose": version.replace("\n", " | ")},
            "extra_flags": args.extra_flag,
            "reps": []}
    for i in range(args.reps):
        outdir = os.path.join(out_dir, "%s-rep%d" % (label, i + 1))
        os.makedirs(outdir, exist_ok=True)
        log = os.path.join(outdir, "stderr.txt")
        artifact = os.path.join(outdir, "libmirsplit.rlib")
        cmd = base + ["-o", artifact,
                      "-Ztime-passes", "-Ztime-passes-format=json"] \
            + args.extra_flag + [src]
        print(">>> %s" % " ".join(cmd), flush=True)
        res = FE_ARMS.run_arm(cmd, log, args.timeout, env)
        table = FE_ARMS.parse_pass_table(log)
        row = dict(res)
        row.update({
            "cmd": cmd,
            "stderr_bytes": os.path.getsize(log),
            "stderr_sha256": FE_ARMS.digest(log),
            "artifact_bytes": os.path.getsize(artifact) if os.path.exists(artifact) else 0,
            "window": window_of(table),
            "pass_table": table["rows"],
            "pass_rows": table["rows_present"],
            "rows_in_file": table["rows_in_file"],
            "pass_names": table["names"],
        })
        cell["reps"].append(row)
        print("RESULT " + json.dumps({k: v for k, v in row.items() if k != "pass_names"}),
              flush=True)

    with open(args.out, "w") as f:
        json.dump(cell, f, indent=1)
        f.write("\n")
    print("WROTE %s" % args.out, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
