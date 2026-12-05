#!/usr/bin/env python3
"""The tier's own fixture, with its instantiations taken out: the window, measured.

The sweep prices the window's parts on a crate built for the purpose. This
script does it on the crate the front-end map measured: the repository's own
tier fixture, generated twice — once as it is, once with every instantiation
replaced by a call to a non-generic helper of the same width and shape at the
same call site (`harness/core/fixture.py`, `generic=False`).

Same items, same bodies, same statements, same roots, same impls, same line
count. Three arms, and each one is the same crate with one thing removed:

  generic  as published: every call site instantiates the shared generic helpers
  tiny     every call site still instantiates a generic helper, whose body is one
           statement: the instance *set* is paid for, the MIR clones are not
  nongen   every call site calls a non-generic helper: no instance at all

So `generic - tiny` is the instance MIR clones and `tiny - nongen` is the
instance set, both at the tier's own weight, with no sweep slope to extrapolate.

  ./tier_probe.py --lines 250000 --reps 2 --out ~/mono

One JSON object on stdout and `cells-tier-<lines>.json` under --out. Exit 2 on
bad input, 3 when the fixture refused to generate or the two crates are not the
same size.
"""

import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, HERE)
sys.path.insert(0, ROOT)

import arms as ARMS  # noqa: E402
from harness.core import fixture  # noqa: E402


def main(argv=None):
    ap = argparse.ArgumentParser(prog="tier_probe", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--lines", required=True, type=int)
    ap.add_argument("--out", required=True)
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--note", help="one line on this host, recorded in the artifact")
    ap.add_argument("--only", help="generic,nongen to measure one arm of the pair "
                                   "(the 1M rung's other arm is the front-end map's)")
    ap.add_argument("--timeout", type=float, default=7200)
    args = ap.parse_args(argv)
    os.makedirs(args.out, exist_ok=True)

    only = ([a.strip() for a in args.only.split(",")] if args.only
            else ["generic", "nongen", "tiny"])
    arms = {}
    for name, generic in (("generic", True), ("nongen", False), ("tiny", "tiny")):
        if name not in only:
            continue
        tree = os.path.join(args.out, "tier-%d-%s" % (args.lines, name))
        try:
            got = fixture.generate(ROOT, None, lines=args.lines, dest_dir=tree,
                                   generic=generic)
        except SystemExit as exc:
            print(json.dumps({"error": "fixture refused: %s" % exc}))
            return 3
        arms[name] = {"name": name, "generic": generic, "fixture": got,
                      "reps": [], "count": None}

    sizes = {(a["fixture"]["lines"], a["fixture"]["leaves"], a["fixture"]["items"])
             for a in arms.values()}
    if len(sizes) != 1:
        print(json.dumps({"error": "the arms are not the same crate: %s"
                          % sorted(sizes)}))
        return 3

    trees = {name: os.path.join(args.out, "tier-%d-%s" % (args.lines, name))
             for name in arms}
    for rep in range(1, args.reps + 1):
        for name in [n for n in ("generic", "nongen", "tiny") if n in arms]:
            cell = ARMS.run_cell(name, {"tier": args.lines, "generic": name == "generic"},
                                 trees[name], args.out, reps=1, rustc=args.rustc,
                                 do_count=False, timeout=args.timeout,
                                 rep_tag="rep%d" % rep)
            for row in cell["reps"]:
                row["rep"] = rep
            arms[name]["reps"].extend(cell["reps"])
            arms[name]["runtime"] = cell["runtime"]
            arms[name]["runtime_noise"] = cell["runtime_noise"]
            arms[name]["rustc"] = cell["rustc"]

    for name in [n for n in ("generic", "nongen", "tiny") if n in arms]:
        cell = ARMS.run_cell(name, {"tier": args.lines}, trees[name], args.out,
                             reps=0, rustc=args.rustc, do_count=True,
                             timeout=args.timeout)
        arms[name]["count"] = cell["count"]

    failed = [name for name, a in arms.items()
              if any(r["exit_code"] != 0 for r in a["reps"])]
    out = {"lines": args.lines, "note": args.note, "arms": arms}
    if failed:
        out["failed_arms"] = failed
    path = os.path.join(args.out, "cells-tier-%d.json" % args.lines)
    with open(path, "w") as f:
        json.dump(out, f, indent=1)
        f.write("\n")
    print("WROTE %s" % path)
    return 3 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
