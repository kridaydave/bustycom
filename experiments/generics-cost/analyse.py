#!/usr/bin/env python3
"""Pool results/raw.jsonl into the report's tables."""

import argparse
import json
import os
import statistics
import sys

ROOT = os.path.dirname(os.path.abspath(__file__))
RAW = os.path.join(ROOT, "results", "raw.jsonl")


def pct(xs, q):
    xs = sorted(xs)
    if len(xs) == 1:
        return xs[0]
    pos = q * (len(xs) - 1)
    lo = int(pos)
    hi = min(lo + 1, len(xs) - 1)
    return xs[lo] + (xs[hi] - xs[lo]) * (pos - lo)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--raw", default=RAW, help="the rows to pool")
    ap.add_argument("--out", default=os.path.join(ROOT, "results", "summary.json"),
                    help="where the summary goes")
    a = ap.parse_args()
    recs = [json.loads(l) for l in open(a.raw)]
    timing = [r for r in recs if r["kind"] == "timing"]
    rss = [r for r in recs if r["kind"] == "rss"]
    print(f"{len(timing)} timing records, {len(rss)} rss records")

    # stage -> (kind, variant) -> all per-call ns
    per_call = {}
    per_round = {}
    sessions = {}
    digests = {}
    loads = []
    for rec in timing:
        sid = rec["stage"]
        sessions.setdefault(sid, 0)
        sessions[sid] += 1
        digests.setdefault(sid, set()).add(rec["digest"])
        loads.extend(rec["load"][:1])
        for r in rec["rows"]:
            per_call.setdefault((sid, r["kind"], r["variant"]), []).append(r["ns"])
            per_round.setdefault((sid, r["kind"], len(per_round)), {}).setdefault(
                r["variant"], []
            ).append(r["ns"])

    print("\nper-call medians (ms), paired within round:")
    print(f"{'stage/kind/variant':<26}{'calls':>6}{'median':>9}{'min':>8}{'p25':>8}{'p75':>8}")
    for (sid, kind, variant), xs in sorted(per_call.items()):
        print(f"{sid + '/k' + str(kind) + '/' + variant:<26}{len(xs):>6}"
              f"{statistics.median(xs) / 1e6:>9.2f}{min(xs) / 1e6:>8.2f}"
              f"{pct(xs, .25) / 1e6:>8.2f}{pct(xs, .75) / 1e6:>8.2f}")

    print("\nbest-case ratio (min of all calls per variant) and median paired ratio:")
    print(f"{'stage/kind/variant':<26}{'rounds':>7}{'median':>8}{'p25':>7}{'p75':>7}"
          f"{'min':>7}{'max':>7}{'best':>7}")
    rows_out = {}
    for sid in STAGE_ORDER:
        for kind in sorted({k for (s, k, _v) in per_call if s == sid}):
            mono = per_call.get((sid, kind, "mono"))
            if not mono:
                continue
            for variant in ("dyn", "dict", "noinline"):
                xs = per_call.get((sid, kind, variant))
                if not xs:
                    continue
                rs = []
                for rec in timing:
                    if rec["stage"] != sid:
                        continue
                    by_round = {}
                    for r in rec["rows"]:
                        if r["kind"] != kind:
                            continue
                        by_round.setdefault(r["round"], {})[r["variant"]] = r["ns"]
                    for m in by_round.values():
                        if "mono" in m and variant in m:
                            rs.append(m[variant] / m["mono"])
                key = f"{sid}/k{kind}/{variant}"
                rows_out[key] = {
                    "rounds": len(rs),
                    "median": statistics.median(rs),
                    "p25": pct(rs, .25),
                    "p75": pct(rs, .75),
                    "min": min(rs),
                    "max": max(rs),
                    "ratio_of_medians": statistics.median(xs) / statistics.median(mono),
                }
                v = rows_out[key]
                v["best_case_ratio"] = min(xs) / min(mono)
                print(f"{key:<26}{v['rounds']:>7}{v['median']:>8.3f}{v['p25']:>7.3f}"
                      f"{v['p75']:>7.3f}{v['min']:>7.3f}{v['max']:>7.3f}"
                      f"{v['best_case_ratio']:>7.3f}")

    print("\npeak RSS (VmHWM, MB) per cell:")
    rss_out = {}
    for rec in rss:
        for c in rec["cells"]:
            key = f"{rec['stage']}/k{c['kind']}/{c['variant']}"
            rss_out.setdefault(key, []).append(c["vmhwm_mb"])
    for key in sorted(rss_out):
        vals = rss_out[key]
        print(f"  {key:<26}{statistics.median(vals):>8.2f}  n={len(vals)}")

    print("\ndigest agreement per stage:")
    for sid, ds in sorted(digests.items()):
        print(f"  {sid:<12}{'AGREE' if len(ds) == 1 else 'MISMATCH ' + str(ds)}")

    print(f"\nambient load1 seen: min {min(loads)} max {max(loads)}")
    print("sessions per stage:", sessions)

    json.dump({"ratios": rows_out, "rss_mb": {k: statistics.median(v)
                                              for k, v in rss_out.items()}},
              open(a.out, "w"), indent=2)


STAGE_ORDER = ["A/full", "A/proc", "A/full-ni", "A/proc-ni", "B/mix", "B/thin"]

if __name__ == "__main__":
    sys.exit(main())
