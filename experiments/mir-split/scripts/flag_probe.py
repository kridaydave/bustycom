#!/usr/bin/env python3
"""Second witness: is there a flag on this toolchain that splits the window?

The window holds MIR bodies and the borrow checker's per-function state in one
`MIR_borrow_checking` pass. A *split* would need a flag that keeps the bodies
and skips or frees the borrow-check state (or the reverse), so that a run's
window reading measures one half alone. This script tries every candidate
1.96.1 has and records what each one did to the same crate, including the ones
that refuse to run at all: a flag list is evidence, and "no such split exists"
is a finding that has to name what was tried.

  ./flag_probe.py --tree ~/mir/loan-2000x6 --items 2000 --stmts 6 \\
      --shape loan --out ~/mir/flags.json

One JSON object on stdout; exit 0 even when a flag is rejected (that is the
result), 2 only on bad input.
"""

import argparse
import importlib.util
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ARMS = os.path.join(HERE, "arms.py")

# name -> (extra arguments, what the flag claims to do). The question each one
# is asked: does it let the window measure one half of itself?
FLAGS = [
    ("baseline", [], "no extra flag: the measurement's own control"),
    ("always-encode-mir", ["-Zalways-encode-mir"],
     "keep the MIR of every function in the crate metadata, i.e. past borrow checking"),
    ("dump-mir-all", ["-Zdump-mir=all", "-Zdump-mir-dir={dump}"],
     "write every body's MIR at every pass to disk; keeps MIR, adds I/O"),
    ("nll-facts", ["-Znll-facts", "-Znll-facts-dir={dump}"],
     "dump the NLL borrowck facts (the borrow-check state's inputs) to disk"),
    ("polonius-next", ["-Zpolonius=next"],
     "the datalog borrow checker: a different borrow-check state, not a split"),
    ("mir-opt-level-0", ["-Zmir-opt-level=0"],
     "no MIR optimisation passes; they run after this window, not inside it"),
    ("no-analysis", ["-Zno-analysis"],
     "skip type checking and analysis: the window's opening boundary disappears"),
    ("unpretty-mir", ["-Zunpretty=mir"],
     "print MIR after analysis; it runs the whole window and prints its output"),
]


def main(argv=None):
    ap = argparse.ArgumentParser(prog="flag_probe", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tree", required=True)
    ap.add_argument("--items", required=True, type=int)
    ap.add_argument("--stmts", required=True, type=int)
    ap.add_argument("--shape", required=True, choices=["loan", "noloan"])
    ap.add_argument("--out", required=True)
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    args = ap.parse_args(argv)
    if not os.path.exists(os.path.join(args.tree, "src", "lib.rs")):
        print(json.dumps({"error": "no src/lib.rs in %s" % args.tree}))
        return 2
    work = os.path.abspath(args.out)
    os.makedirs(work, exist_ok=True)
    rows = []
    for name, extra, why in FLAGS:
        dump = os.path.join(work, "dump", name)
        os.makedirs(dump, exist_ok=True)
        cmd = [sys.executable, ARMS, "--tree", args.tree, "--items", str(args.items),
               "--stmts", str(args.stmts), "--shape", args.shape, "--reps", "1",
               "--rustc", args.rustc, "--label", name,
               "--out", os.path.join(work, "cells-%s.json" % name)]
        for arg in extra:
            cmd += ["--extra-flag=%s" % arg.format(dump=dump)]
        p = subprocess.run(cmd, capture_output=True, text=True)
        if p.returncode != 0:
            rows.append({"flag": name, "why": why, "extra": extra,
                         "ran": False, "error": (p.stdout + p.stderr)[-800:]})
            continue
        with open(os.path.join(work, "cells-%s.json" % name)) as f:
            cell = json.load(f)
        rep = cell["reps"][0]
        rows.append({
            "flag": name, "why": why, "extra": extra, "ran": True,
            "exit_code": rep["exit_code"],
            "window_kb": rep["window"]["window_kb"],
            "open_rows": rep["window"]["open_rows"],
            "close_rows": rep["window"]["close_rows"],
            "ru_maxrss_kb": rep["ru_maxrss_kb"],
            "pass_rows": rep["pass_rows"],
            "dump_bytes": sum(os.path.getsize(os.path.join(dp, fn))
                              for dp, _dn, fns in os.walk(dump) for fn in fns),
        })
        print("RESULT " + json.dumps(rows[-1]), flush=True)
    base = next((r for r in rows if r["flag"] == "baseline" and r.get("ran")), None)
    if base and base.get("window_kb"):
        for r in rows:
            if r.get("ran") and r.get("window_kb") is not None:
                r["window_delta_kb"] = r["window_kb"] - base["window_kb"]
    out = {"cell": {"tree": args.tree, "items": args.items, "stmts": args.stmts,
                    "shape": args.shape},
           "rustc": subprocess.run([args.rustc, "-V"], capture_output=True,
                                   text=True).stdout.strip(),
           "rows": rows}
    with open(os.path.join(work, "flags.json"), "w") as f:
        json.dump(out, f, indent=1)
        f.write("\n")
    print(json.dumps({"flags": len(rows), "out": os.path.join(work, "flags.json")}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
