#!/usr/bin/env python3
"""Run the typeck-blanket ladder: rungs x arms, interleaved, one cell per (rung, arm).

A rung is a line count, and it names the *control* arm's crate. The three arms at a rung are
built from the same leaf count, so they hold the same number of concrete impls and the same
items; only `src/prelude.rs` differs (`gen_blanket.py`).

**The arms are interleaved, not blocked.** `docs/claim-ledger.md`'s rule is that a busy host
makes an unpaired delta meaningless, and this host is shared: the first pass through this
ladder ran each arm's reps as a block and produced a pair term of +12, +17 and +0 MiB at three
rungs whose pair counts rise monotonically -- which is what a drifting host does to a blocked
design, not what a pair cost does. So one *round* runs every arm once, `reps` rounds are run,
and rep `i` of each arm is the same round: `bl` minus `nb` is a difference between two runs
taken minutes apart in the same host state, per round, and the artifact reports the paired
delta per round rather than a difference of medians.

The instrument is `experiments/typeck-window/scripts/window.py`, unchanged: the
`coherence_checking` pass row's own RSS boundary pair, `-Zinput-stats`, and the child's
`ru_maxrss`.

  ./sweep.py --rungs 50000,100000,150000 --arms nb,bl,blx --rounds 4 --out ~/tb/out --no-trim

One JSON object per cell on stdout, and `<cells>/<rung>-<arm>[-nt].json`. Exit 2 when the host
cannot hold a rung (measured, not guessed) or a tree does not generate, 3 when an arm that must
compile did not or when `blx` did not emit exactly one E0119 per concrete impl.
"""

import argparse
import importlib.util
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
EXP = os.path.dirname(HERE)
ROOT = os.path.dirname(os.path.dirname(EXP))
GEN = os.path.join(HERE, "gen_blanket.py")
WINDOW = os.path.join(ROOT, "experiments", "typeck-window", "scripts", "window.py")

sys.path.insert(0, ROOT)
from harness.core import host  # noqa: E402

ARMS = ("nb", "bl", "blx")

# A rung's measured process peak + ~30%, from this directory's own cells: the blanket crate is
# lighter than the tier (no generic bodies). `blx` is what sets the bound -- it holds one
# E0119's spans per concrete impl -- and a rung the host cannot hold is refused, never measured
# with fewer arms.
NEED_MB = {50000: 900, 100000: 1500, 150000: 2200, 250000: 3400, 500000: 6500, 1000000: 12000}


def window():
    spec = importlib.util.spec_from_file_location("tw_window", WINDOW)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def mem_available_mb():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024
    return -1


def errors_in(log_path):
    """E0119s rustc emitted, out of the child's stderr.

    Counted by the error code rustc prints, not by a phrase in crate-authored text: `blx` is
    the arm whose whole point is a counted number of these, and `nb`/`bl` must be zero.
    """
    n = 0
    for line in open(log_path, errors="replace"):
        if line.startswith("error[E0119]"):
            n += 1
    return n


def main(argv=None):
    ap = argparse.ArgumentParser(prog="sweep", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rungs", required=True, help="comma-separated line counts")
    ap.add_argument("--arms", default=",".join(ARMS))
    ap.add_argument("--rounds", type=int, default=3)
    ap.add_argument("--out", required=True)
    ap.add_argument("--cells", default=None, help="where the committed cells land")
    ap.add_argument("--no-trim", action="store_true")
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--timeout", type=int, default=1800)
    args = ap.parse_args(argv)

    rungs = [int(r) for r in args.rungs.split(",") if r.strip()]
    arms = [a.strip() for a in args.arms.split(",") if a.strip()]
    if not rungs:
        print(json.dumps({"error": "busty: no rung selected: an empty plan is not a pass"}))
        return 2
    if args.rounds < 1:
        print(json.dumps({"error": "busty: --rounds must be >= 1, got %d" % args.rounds}))
        return 2
    bad = [a for a in arms if a not in ARMS]
    if bad:
        print(json.dumps({"error": "busty: unknown arm %r; have %s" % (bad[0], ", ".join(ARMS))}))
        return 2

    cells_dir = args.cells or os.path.join(args.out, "cells")
    os.makedirs(cells_dir, exist_ok=True)
    os.makedirs(os.path.join(args.out, "trees"), exist_ok=True)
    scratch_dir = os.path.join(args.out, "cells")
    os.makedirs(scratch_dir, exist_ok=True)
    win = window()
    suffix = "-nt" if args.no_trim else ""

    for rung in rungs:
        need = NEED_MB.get(rung, 12000)
        avail = mem_available_mb()
        if avail < need:
            print(json.dumps({"error": "busty: rung %d needs ~%d MB free and this host has %d MB"
                              % (rung, need, avail)}))
            return 2

        made = {}
        for arm in arms:
            tree = os.path.join(args.out, "trees", "%d-%s" % (rung, arm))
            gen = subprocess.run([sys.executable, GEN, "--lines", str(rung), "--arm", arm,
                                  "--out", tree], capture_output=True, text=True)
            try:
                made[arm] = json.loads(gen.stdout)
            except json.JSONDecodeError:
                print(json.dumps({"error": "busty: gen failed for %d-%s: %s"
                                  % (rung, arm, gen.stdout[-400:])}))
                return 2
            if gen.returncode != 0:
                print(json.dumps({"error": "busty: gen failed for %d-%s: %s"
                                  % (rung, arm, made[arm])}))
                return 2

        rounds = {arm: [] for arm in arms}
        errs = {arm: [] for arm in arms}
        for i in range(args.rounds):
            for arm in arms:
                tree = os.path.join(args.out, "trees", "%d-%s" % (rung, arm))
                rep_path = os.path.join(scratch_dir, "%d-%s-rep%d%s.json"
                                        % (rung, arm, i + 1, suffix))
                rc = win.main(["--tree", tree, "--label", "%d-%s" % (rung, arm), "--knob", arm,
                               "--reps", "1", "--out", rep_path,
                               "--rustc", args.rustc, "--timeout", str(args.timeout)]
                              + (["--no-trim"] if args.no_trim else []))
                if rc == 2 or not os.path.exists(rep_path):
                    print(json.dumps({"error": "busty: window.py refused %d-%s round %d (exit %d)"
                                      % (rung, arm, i + 1, rc)}))
                    return 2
                with open(rep_path) as f:
                    got = json.load(f)
                rep = got["reps"][0]
                rounds[arm].append(rep)
                raw = os.path.join(os.path.dirname(os.path.abspath(rep_path)), "raw",
                                   "%d-%s-rep1" % (rung, arm), "stderr.txt")
                errs[arm].append(errors_in(raw) if os.path.exists(raw) else None)

        for arm in arms:
            cell = {"label": "%d-%s" % (rung, arm), "knob": arm, "k": 0,
                    "lines": made[arm]["lines"], "fixture": {
                        "lines": made[arm]["lines"], "files": made[arm]["files"],
                        "tree_digest": made[arm]["tree_digest"]},
                    "runtime": rounds[arm][0].get("runtime") or {},
                    "runtime_noise": host.noise(),
                    "rustc": rounds[arm][0].get("rustc") or {},
                    "allocator": "no-trim" if args.no_trim else "default",
                    "interleaved": True, "rounds": args.rounds,
                    "reps": rounds[arm],
                    "gen": made[arm], "e0119_per_rep": errs[arm]}
            # window.py wrote the runtime and rustc blocks into the per-rep file; keep the
            # cell's own copy of both so a reader does not have to join two files.
            with open(os.path.join(scratch_dir, "%d-%s-rep1%s.json" % (rung, arm, suffix))) as f:
                first = json.load(f)
            cell["runtime"] = first["runtime"]
            cell["runtime_noise"] = first["runtime_noise"]
            cell["rustc"] = first["rustc"]
            name = "%d-%s%s.json" % (rung, arm, suffix)
            for target in (os.path.join(scratch_dir, name), os.path.join(cells_dir, name)):
                with open(target, "w") as f:
                    json.dump(cell, f, indent=1)
                    f.write("\n")
            row = {"rung": rung, "arm": arm, "file": name, "lines": cell["lines"],
                   "concrete_impls": made[arm]["concrete_impls"],
                   "e0119": errs[arm],
                   "exit_codes": [r["exit_code"] for r in rounds[arm]],
                   "tree_digest": made[arm]["tree_digest"]}
            print("CELL " + json.dumps(row), flush=True)
            if arm != "blx" and any(r["exit_code"] != 0 for r in rounds[arm]):
                print(json.dumps({"error": "busty: %d-%s did not compile" % (rung, arm)}))
                return 3
            if arm == "blx" and any(e != made[arm]["concrete_impls"] for e in errs[arm]):
                print(json.dumps({"error": "busty: %d-blx emitted %r E0119s for %d impls"
                                  % (rung, errs[arm], made[arm]["concrete_impls"])}))
                return 3
    return 0


if __name__ == "__main__":
    sys.exit(main())
