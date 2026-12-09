#!/usr/bin/env python3
"""What a fresh ladder says beside the committed one, arm by arm and rung by rung.

A re-run on a loaded host is a different session, so this does not pass or fail on a
percentage: it prints both fits and both ratios side by side, and exits 2 only when an
arm is missing from one of them (which means the two artifacts are not the same
measurement and cannot be compared at all).

  ./scripts/floor_drift.py /tmp/floor-ladder/floor-sweep.json \\
      experiments/floor-ladder/floor-sweep.json --text
"""

import argparse
import json
import sys

ARMS = ("rustc", "bustc-release", "bustc-debug")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("fresh")
    ap.add_argument("committed")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args()
    fresh = json.load(open(args.fresh))
    committed = json.load(open(args.committed))

    out = {"fresh": args.fresh, "committed": args.committed, "arms": {}, "problems": []}
    for arm in ARMS:
        now, was = fresh["fits"].get(arm), committed["fits"].get(arm)
        if not now or not was:
            out["problems"].append("%s has no fit in one artifact" % arm)
            continue
        row = {}
        for key in ("floor_kb", "slope_kb_per_1k_lines"):
            a, b = now[key] / 1024.0, was[key] / 1024.0
            row[key] = {"fresh_mb": round(a, 3), "committed_mb": round(b, 3),
                        "change_pct": round(100.0 * (a - b) / b, 1) if b else None}
        row["held_out_pct"] = {"fresh": now.get("held_out_pct"),
                               "committed": was.get("held_out_pct")}
        out["arms"][arm] = row

    def top(artifact):
        rows = [(k, v) for k, v in artifact["cases"].items() if k.startswith("statements:")]
        if not rows:
            return None
        case, arms = max(rows, key=lambda kv: arms_lines(kv[1]))
        return {"case": case, "lines": arms_lines(arms),
                "peak_mb": {a: (arms[a]["median_kb"] / 1024.0
                                if arms[a].get("median_kb") else None) for a in ARMS
                            if a in arms}}
    out["top_rung"] = {"fresh": top(fresh), "committed": top(committed)}

    if out["problems"]:
        sys.stderr.write(json.dumps({"error": "; ".join(out["problems"])}) + "\n")
        print(json.dumps(out, indent=2))
        return 2
    if args.text:
        for arm, row in out["arms"].items():
            print("%-14s floor %6.2f -> %6.2f MB (%+5.1f%%)   slope %5.3f -> %5.3f MB/1k (%+5.1f%%)"
                  % (arm, row["floor_kb"]["committed_mb"], row["floor_kb"]["fresh_mb"],
                     row["floor_kb"]["change_pct"], row["slope_kb_per_1k_lines"]["committed_mb"],
                     row["slope_kb_per_1k_lines"]["fresh_mb"],
                     row["slope_kb_per_1k_lines"]["change_pct"]))
        for side in ("committed", "fresh"):
            top_row = out["top_rung"][side]
            if top_row:
                print("%s top rung %s (%d lines): %s" % (
                    side, top_row["case"], top_row["lines"],
                    ", ".join("%s %.1f MB" % (a, v) for a, v in top_row["peak_mb"].items()
                              if v)))
    else:
        print(json.dumps(out, indent=2))
    return 0


def arms_lines(arms):
    for row in arms.values():
        if row.get("lines"):
            return row["lines"]
    return 0


if __name__ == "__main__":
    sys.exit(main())
