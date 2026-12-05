#!/usr/bin/env python3
"""Run one rung of the typeck-window sweep: a family of crates that differ in one dimension.

A rung is a line count. At each rung the family is

  base        the repository's tier fixture, unmodified, `reps` times
  ctrl  k16   the same crate with 16 plain `u64` statements added per body
  infer k16   16 generic calls per body at types that already exist
  types k16   16 distinct `Cell<MarkN, W>` instantiations per body
  obl   k16   16 impl-selecting, associated-type-projected calls per body
  loans       the same crate with every reference taken by value

`base` and `ctrl` get two reps because every knob is read as a difference
against `ctrl`, and the *noise* of that difference is what decides whether a knob
is claimable. `loans` changes the line count (its prelude carries the by-value
helpers), so it is compared against `base` and labelled as the different crate it
is.

The host guard is measured, not guessed: a rung this host cannot hold is refused
with exit 2 and the cell list says so, so a rung is never silently empty.

  ./sweep.py --rung 100k --out ~/tw/out
  ./sweep.py --rung 500k --out ~/tw/out --cells base,ctrl

One JSON object on stdout and `cells-<rung>.json` under --out; exit 2 when the
host cannot hold the rung, 3 when one cell's rustc run failed (the cell stays in
the artifact with its exit code).
"""

import argparse
import importlib.util
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
GEN = os.path.join(HERE, "gen_variant.py")
WINDOW = os.path.join(HERE, "window.py")

sys.path.insert(0, ROOT)
from harness.core import host  # noqa: E402

# Per rung: the cells, the reps each gets, and the measured peak the host must be
# able to hold (peak + 10%). 1M's 8,393.9 MB is the front-end map's own reading.
RUNG = {
    "50k": {"lines": 50000, "need_mb": 1000, "cells": [("base", 0, 2)]},
    "100k": {"lines": 100000, "need_mb": 1600,
             "cells": [("base", 0, 2), ("pad", 16, 2), ("ctrl", 16, 2), ("infer", 16, 2),
                       ("types", 16, 2), ("obl", 16, 2), ("stub", 0, 2),
                       ("types", 8, 1), ("obl", 8, 1), ("loans", 0, 2)]},
    "250k": {"lines": 250000, "need_mb": 2600,
             "cells": [("base", 0, 2), ("ctrl", 16, 2), ("infer", 16, 1),
                       ("types", 16, 1), ("obl", 16, 1), ("loans", 0, 1)]},
    "500k": {"lines": 500000, "need_mb": 4800,
             "cells": [("base", 0, 2), ("ctrl", 16, 2), ("infer", 16, 1),
                       ("types", 16, 1), ("obl", 16, 1), ("loans", 0, 1)]},
    "750k": {"lines": 750000, "need_mb": 7200,
             "cells": [("base", 0, 2)]},
    "1m": {"lines": 1000000, "need_mb": 9500,
           "cells": [("base", 0, 2)]},
}

# The tree digests `experiments/frontend-1m/map.json` records for its rungs. A
# base cell whose digest is not the map's is a different crate, and its window is
# not comparable to the map's 179.9 / 284.6 / 659.4 MB.
MAP_DIGEST = {
    250000: "a44cd17a635f4613d9a6e49a35ad362187775b230c0dcfcc6aa9633431fcfb3d",
    500000: "7ce42942089533e923d4b9f934191743a9291c4f88389402387c7d4837cb38c1",
    1000000: "cc9105bc391c117fd3d42b92220c75a85f1c2c63ce28d88e0892d53d6b37b816",
}


def mem_available_mb():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024
    return -1


def load_window():
    spec = importlib.util.spec_from_file_location("tw_window", WINDOW)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def main(argv=None):
    ap = argparse.ArgumentParser(prog="sweep", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rung", required=True, choices=sorted(RUNG))
    ap.add_argument("--out", required=True)
    ap.add_argument("--cells", help="comma-separated cell names; default all of the rung's")
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--timeout", type=float, default=3000)
    ap.add_argument("--no-trim", action="store_true",
                    help="run every cell with glibc trim disabled (see window.py)")
    ap.add_argument("--suffix", default="", help="appended to every cell label")
    ap.add_argument("--force", action="store_true", help="skip the host guard")
    args = ap.parse_args(argv)

    rung = RUNG[args.rung]
    avail = mem_available_mb()
    if not args.force and avail < rung["need_mb"]:
        print(json.dumps({"error": "rung %s needs ~%d MB free and this host has %d MB"
                          % (args.rung, rung["need_mb"], avail)}))
        return 2

    want = None
    if args.cells:
        want = [c.strip() for c in args.cells.split(",") if c.strip()]
    cells = [c for c in rung["cells"] if want is None or c[0] in want]
    if not cells:
        print(json.dumps({"error": "no cell selected"}))
        return 2

    window = load_window()
    os.makedirs(os.path.join(args.out, "trees"), exist_ok=True)
    result = {"rung": args.rung, "lines": rung["lines"],
              "runtime": window.FE_ARMS.runtime(), "runtime_noise": host.noise(),
              "rustc_verbose": window.FE_ARMS.sh("%s -Vv" % args.rustc).replace("\n", " | "),
              "cells": []}
    failed = False
    for name, k, reps in cells:
        label = (name if name in ("base", "loans", "stub") else "%s-k%d" % (name, k)) + args.suffix
        tree = os.path.join(args.out, "trees", "%s-%s" % (args.rung, label.replace("-nt", "")))
        gen = subprocess.run([sys.executable, GEN, "--lines", str(rung["lines"]),
                              "--knob", name, "--k", str(k or 0), "--out", tree],
                             capture_output=True, text=True)
        try:
            made = json.loads(gen.stdout)
        except json.JSONDecodeError:
            print(json.dumps({"error": "gen failed for %s: %s" % (label, gen.stdout[-400:])}))
            return 2
        if gen.returncode != 0:
            print(json.dumps({"error": "gen failed for %s: %s" % (label, made)}))
            return 2
        expect = MAP_DIGEST.get(rung["lines"]) if name == "base" else None
        cell_path = os.path.join(args.out, "cells", "%s-%s.json" % (args.rung, label))
        os.makedirs(os.path.dirname(cell_path), exist_ok=True)
        rc = window.main(["--tree", tree, "--label", label, "--knob", name,
                          "--k", str(k or 0), "--reps", str(reps), "--out", cell_path,
                          "--rustc", args.rustc, "--timeout", str(args.timeout)]
                         + (["--no-trim"] if args.no_trim else [])
                         + (["--expect-digest", expect] if expect else []))
        if rc == 2 or not os.path.exists(cell_path):
            print(json.dumps({"error": "window.py refused cell %s (exit %d)" % (label, rc)}))
            return 2
        with open(cell_path) as f:
            cell = json.load(f)
        cell["gen"] = made
        cell["map_digest_expected"] = expect
        cell["allocator"] = "no-trim" if args.no_trim else "default"
        cell["map_digest_matches"] = (None if expect is None
                                     else cell["fixture"]["tree_digest"] == expect)
        with open(cell_path, "w") as f:
            json.dump(cell, f, indent=1)
            f.write("\n")
        result["cells"].append({"label": label, "knob": name, "k": k, "reps": reps,
                                "file": os.path.relpath(cell_path, args.out),
                                "lines": cell["fixture"]["lines"],
                                "tree_digest": cell["fixture"]["tree_digest"],
                                "map_digest_matches": cell["map_digest_matches"],
                                "windows_kb": [r["windows"]["window_kb"] for r in cell["reps"]],
                                "exit_codes": [r["exit_code"] for r in cell["reps"]]})
        if rc not in (0,):
            failed = True
        print("CELL " + json.dumps(result["cells"][-1]), flush=True)

    out = os.path.join(args.out, "cells-%s.json" % args.rung)
    with open(out, "w") as f:
        json.dump(result, f, indent=1)
        f.write("\n")
    print("WROTE %s" % out, flush=True)
    return 3 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
