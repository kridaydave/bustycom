#!/usr/bin/env python3
"""Collect paired-timing rows and per-process peak RSS, durably.

Each stage writes its rows to results/raw.jsonl as soon as it finishes, so a machine
that drops mid-run loses one stage, not the session. analyse.py pools the file.

Usage: python3 collect.py [--rounds N] [--sessions N] [--stages A/proc,B/thin]
"""

import argparse
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.join(ROOT, "target", "release", "generics-cost")
RAW = os.path.join(ROOT, "results", "raw.jsonl")
INNER = 3
CPU = "2"

ALL = ["mono", "dyn", "dict"]

# (stage id, shape, phase, payload, n, kinds, variants)
STAGES = {
    "A/full": ("A", "full", "mix", 250_000, [0, 1, 2, 3], ALL),
    "A/proc": ("A", "proc", "mix", 250_000, [0, 1, 2, 3], ALL),
    # Static target, not inlined: the call boundary without the indirection.
    "A/full-ni": ("A", "full", "mix", 250_000, [0], ["mono", "noinline"]),
    "A/proc-ni": ("A", "proc", "mix", 250_000, [0], ["mono", "noinline"]),
    "B/mix": ("B", "enc", "mix", 50_000, [0], ALL),
    "B/thin": ("B", "enc", "thin", 200_000, [0], ALL),
}


def append(rec):
    with open(RAW, "a") as f:
        f.write(json.dumps(rec) + "\n")


def paired(sid, rounds):
    shape, phase, payload, n, kinds, variants = STAGES[sid]
    out = subprocess.run(
        ["taskset", "-c", CPU, BIN, "paired", "--shape", shape, "--phase", phase,
         "--payload", payload, "--n", str(n), "--rounds", str(rounds),
         "--variants", ",".join(variants), "--inner", str(INNER)],
        capture_output=True, text=True, check=True, timeout=180,
    )
    data = json.loads(out.stdout)
    return {
        "kind": "timing",
        "stage": sid,
        "n": n,
        "rounds": rounds,
        "inner": INNER,
        "items": data["items"],
        "out_bytes": data["out_bytes"],
        "digest": data["digest"],
        "load": open("/proc/loadavg").read().split()[:3],
        "rows": [r for r in data["rows"] if r["kind"] in kinds],
    }


def rss(sid):
    shape, phase, payload, n, kinds, variants = STAGES[sid]
    cells = []
    for variant in variants:
        for kind in kinds:
            p = subprocess.run(
                ["taskset", "-c", CPU, BIN, "single", "--shape", shape, "--phase", phase,
                 "--payload", payload, "--variant", variant, "--kind", str(kind),
                 "--n", str(n), "--reps", "5"],
                capture_output=True, text=True, check=True, timeout=180,
            )
            cell = json.loads(p.stdout)
            cells.append({
                "variant": variant,
                "kind": kind,
                "vmhwm_mb": cell["vmhwm_kb"] / 1024.0,
                "digest": cell["digest"],
                "times_ns": cell["times_ns"],
            })
    return {"kind": "rss", "stage": sid, "n": n, "cells": cells}


def main():
    global INNER, RAW
    ap = argparse.ArgumentParser()
    ap.add_argument("--rounds", type=int, default=41)
    ap.add_argument("--sessions", type=int, default=1)
    ap.add_argument("--stages", default=",".join(STAGES))
    ap.add_argument("--skip-rss", action="store_true")
    ap.add_argument("--inner", type=int, default=3)
    ap.add_argument("--out", default=RAW, help="append the rows here, not to the record")
    a = ap.parse_args()
    INNER = a.inner
    RAW = a.out
    stages = [s for s in a.stages.split(",") if s]

    os.makedirs(os.path.dirname(RAW), exist_ok=True)
    for session in range(a.sessions):
        for sid in stages:
            if sid not in STAGES:
                print(f"unknown stage {sid}", file=sys.stderr)
                continue
            try:
                append(paired(sid, a.rounds))
                print(f"session {session} {sid}: timing ok", flush=True)
            except subprocess.TimeoutExpired:
                print(f"session {session} {sid}: timing timed out", flush=True)
                continue
        if not a.skip_rss:
            for sid in stages:
                try:
                    append(rss(sid))
                    print(f"session {session} {sid}: rss ok", flush=True)
                except subprocess.TimeoutExpired:
                    print(f"session {session} {sid}: rss timed out", flush=True)


if __name__ == "__main__":
    main()
