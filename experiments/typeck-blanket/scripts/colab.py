#!/usr/bin/env python3
"""Run one rung of the blanket ladder's Colab work, inside the Colab VM.

The trees are generated on the device by `gen_blanket.py` and uploaded, so the digests the
cells record are the device's digests: a rung measured here is the same crate the device
measured, which is the only thing that makes the two hosts' rows comparable at all. The
instrument is `experiments/typeck-window/scripts/window.py`, unmodified, run in this VM so the
`VmRSS` sampler and the `-Ztime-passes` boundaries are read on the process that held the
memory.

The arms are **interleaved within a round**, for the reason `sweep.py` gives: a delta between
two runs taken a minute apart on the same host state is the only one that survives a shared
machine. One round runs every arm once; `reps` rounds are run; the merged cell keeps the rounds
in order so the artifact can pair them.

`/content/tw/jobs.json` is
`{"cells": "/content/cells", "rung": 250000, "reps": 2, "arms": ["nb", "bl", "blx"]}`.
One rung per call, so a free session that is reclaimed mid-ladder loses one rung and not the
whole run. Nothing here writes a number of its own.
"""

import json
import os
import subprocess
import sys

BUNDLE = "/content/tw"


def errors_in(path):
    """E0119s rustc emitted: counted by the error code, never by a phrase."""
    n = 0
    for line in open(path, errors="replace"):
        if line.startswith("error[E0119]"):
            n += 1
    return n


def rustc():
    """The toolchain's own `rustc`, not the rustup proxy: the proxy needs `RUSTUP_HOME` in the
    child's environment, and this has to be the same binary the device measured with."""
    toolchain = "/opt/rust/rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"
    return toolchain if os.path.exists(toolchain) else "/opt/rust/cargo/bin/rustc"


def main():
    with open(os.path.join(BUNDLE, "jobs.json")) as f:
        plan = json.load(f)
    cells = plan.get("cells", "/content/cells")
    rung = plan.get("rung")
    arms = plan.get("arms") or []
    rounds = int(plan.get("reps", 2))
    if not rung or not arms:
        print(json.dumps({"error": "busty: no rung or no arm: an empty plan is not a pass"}))
        return 2
    os.makedirs(cells, exist_ok=True)
    window = os.path.join(BUNDLE, "experiments", "typeck-window", "scripts", "window.py")
    per_arm = {a: [] for a in arms}
    errs = {a: [] for a in arms}
    first = {}
    for i in range(rounds):
        for arm in arms:
            tree = os.path.join(BUNDLE, "trees", "%s-%s" % (rung, arm))
            rep_path = os.path.join(cells, "rep-%s-%s-%d.json" % (rung, arm, i + 1))
            cmd = [sys.executable, window, "--tree", tree, "--label", "%s-%s" % (rung, arm),
                   "--knob", arm, "--reps", "1", "--out", rep_path, "--rustc", rustc(),
                   "--no-trim", "--timeout", "3600"]
            print("RUN round %d %s" % (i + 1, arm), flush=True)
            res = subprocess.run(cmd, capture_output=True, text=True)
            print("RC %d round %d %s" % (res.returncode, i + 1, arm), flush=True)
            for line in (res.stdout or "").splitlines():
                if line.startswith("RESULT"):
                    print(line[:300], flush=True)
            if res.stderr:
                print("STDERR " + res.stderr[-800:], flush=True)
            if not os.path.exists(rep_path):
                print(json.dumps({"error": "busty: window.py wrote no cell for round %d %s"
                                  % (i + 1, arm)}))
                return 3
            with open(rep_path) as f:
                got = json.load(f)
            first.setdefault(arm, got)
            per_arm[arm].append(got["reps"][0])
            raw = os.path.join(cells, "raw", "%s-%s-rep1" % (rung, arm), "stderr.txt")
            errs[arm].append(errors_in(raw) if os.path.exists(raw) else None)
    for arm in arms:
        gen_path = os.path.join(BUNDLE, "trees", "%s-%s.gen.json" % (rung, arm))
        gen = None
        if os.path.exists(gen_path):
            with open(gen_path) as f:
                gen = json.load(f)
        tree = os.path.join(BUNDLE, "trees", "%s-%s" % (rung, arm))
        cell = {"label": "%s-%s" % (rung, arm), "knob": arm, "k": 0,
                "lines": first[arm]["lines"],
                "fixture": {"lines": first[arm]["lines"],
                            "tree_digest": first[arm]["fixture"]["tree_digest"]},
                "runtime": first[arm]["runtime"],
                "runtime_noise": first[arm]["runtime_noise"],
                "rustc": first[arm]["rustc"],
                "allocator": "no-trim", "interleaved": True, "rounds": rounds,
                "reps": per_arm[arm], "gen": gen, "e0119_per_rep": errs[arm]}
        # refuses a conflict arm whose error count is not the crate's concrete impl count: the
        # same check `sweep.py` makes on the device, so the arm means the same thing on both hosts
        if arm == "blx" and gen is not None:
            wrong = [e for e in errs[arm] if e != gen["concrete_impls"]]
            if wrong:
                print(json.dumps({"error": "busty: %s-blx emitted %r E0119s for %d impls"
                                  % (rung, errs[arm], gen["concrete_impls"])}))
                return 3
        out = os.path.join(cells, "%s-%s-nt.json" % (rung, arm))
        with open(out, "w") as f:
            json.dump(cell, f, indent=1)
            f.write("\n")
        print("CELL %s" % out, flush=True)
        print("TREE %s" % tree, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
