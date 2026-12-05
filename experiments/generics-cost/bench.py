#!/usr/bin/env python3
"""Drive the three dispatch variants and report wall time and peak RSS.

Wall time is measured inside one interleaved run per stage: every variant runs in
every round and the order flips each round, so thermal and load drift is common to
all three and the per-round ratio (dict/mono, dyn/mono) is the drift-free quantity.
Peak RSS comes from wait4 on a fresh process per cell, which no amount of host load
can distort.

Usage: python3 bench.py [--rounds N] [--reps N] [--out FILE]
"""

import argparse
import json
import os
import statistics
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.join(ROOT, "target", "release", "generics-cost")
VARIANTS = ["mono", "dyn", "dict"]
CPU = "2"

ALL = ["mono", "dyn", "dict"]

# (stage id, shape, phase, payload, n, kinds, variants)
STAGES = [
    ("A/full", "A", "full", "mix", 1_000_000, [0, 1, 2, 3], ALL),
    ("A/proc", "A", "proc", "mix", 1_000_000, [0, 1, 2, 3], ALL),
    # Static target, not inlined: the cost of the call boundary without indirection.
    ("A/full-ni", "A", "full", "mix", 1_000_000, [0], ["mono", "noinline"]),
    ("A/proc-ni", "A", "proc", "mix", 1_000_000, [0], ["mono", "noinline"]),
    ("B/mix", "B", "enc", "mix", 50_000, [0], ALL),
    ("B/thin", "B", "enc", "thin", 200_000, [0], ALL),
]


def loadavg():
    with open("/proc/loadavg") as f:
        return f.read().split()[:3]


def freq_mhz():
    try:
        with open("/sys/devices/system/cpu/cpu2/cpufreq/scaling_cur_freq") as f:
            return int(f.read().strip()) // 1000
    except OSError:
        return None


def run_paired(stage):
    sid, shape, phase, payload, n, kinds, variants = stage
    out = subprocess.run(
        ["taskset", "-c", CPU, BIN, "paired", "--shape", shape, "--phase", phase,
         "--payload", payload, "--n", str(n), "--rounds", str(ROUNDS),
         "--variants", ",".join(variants)],
        capture_output=True, text=True, check=True,
    )
    data = json.loads(out.stdout)
    # The driver sweeps every kind for shape A; keep only the ones this stage reports.
    rows = [r for r in data["rows"] if r["kind"] in kinds]
    for r in rows:
        r["stage"] = sid
    return data, rows


def run_single(stage, variant, kind):
    sid, shape, phase, payload, n, _, _ = stage
    with tempfile.TemporaryFile("w+") as fh:
        p = subprocess.Popen(
            ["taskset", "-c", CPU, BIN, "single", "--shape", shape, "--phase", phase,
             "--payload", payload, "--variant", variant, "--kind", str(kind),
             "--n", str(n), "--reps", str(REPS)],
            stdout=fh, stderr=subprocess.PIPE,
        )
        _, status, usage = os.wait4(p.pid, 0)
        if status != 0:
            raise RuntimeError(f"{sid}/{variant}/k{kind} exited {status}: "
                               f"{p.stderr.read().decode()[:400]}")
        fh.seek(0)
        cell = json.loads(fh.read())
    cell["maxrss_mb"] = usage.ru_maxrss / 1024.0
    cell["utime_s"] = usage.ru_utime
    cell["stime_s"] = usage.ru_stime
    cell["stage"] = sid
    return cell


def pct(xs, q):
    xs = sorted(xs)
    if len(xs) == 1:
        return xs[0]
    pos = q * (len(xs) - 1)
    lo = int(pos)
    hi = min(lo + 1, len(xs) - 1)
    return xs[lo] + (xs[hi] - xs[lo]) * (pos - lo)


def summarise(rows):
    per_cell = {}
    per_round = {}
    for r in rows:
        per_cell.setdefault((r["stage"], r["kind"], r["variant"]), []).append(r["ns"])
        per_round.setdefault((r["stage"], r["kind"], r["round"]), {})[r["variant"]] = r["ns"]

    cells = {}
    for (sid, kind, variant), xs in sorted(per_cell.items()):
        cells[f"{sid}/k{kind}/{variant}"] = {
            "n_calls": len(xs),
            "median_ms": statistics.median(xs) / 1e6,
            "min_ms": min(xs) / 1e6,
            "p25_ms": pct(xs, 0.25) / 1e6,
            "p75_ms": pct(xs, 0.75) / 1e6,
            "max_ms": max(xs) / 1e6,
        }

    ratios = {}
    for (sid, kind, variant), xs in sorted(per_cell.items()):
        if variant == "mono":
            continue
        rs = []
        for (s, k, _round), m in per_round.items():
            if s == sid and k == kind and variant in m and "mono" in m:
                rs.append(m[variant] / m["mono"])
        key = f"{sid}/k{kind}/{variant}"
        ratios[key] = {
            "rounds": len(rs),
            "median": statistics.median(rs),
            "mean": statistics.fmean(rs),
            "p25": pct(rs, 0.25),
            "p75": pct(rs, 0.75),
            "min": min(rs),
            "max": max(rs),
            "median_ratio_of_medians": (
                cells[key]["median_ms"] / cells[f"{sid}/k{kind}/mono"]["median_ms"]
            ),
        }
    return cells, ratios


def code_size(path):
    out = subprocess.run(["size", "-A", path], capture_output=True, text=True, check=True)
    res = {}
    for line in out.stdout.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[0] in (".text", ".data.rel.ro", ".rodata", ".bss"):
            res[parts[0]] = int(parts[1])
    return res


def main():
    global ROUNDS, REPS
    ap = argparse.ArgumentParser()
    ap.add_argument("--rounds", type=int, default=61)
    ap.add_argument("--reps", type=int, default=7)
    ap.add_argument("--out", default=os.path.join(ROOT, "results", "generics-cost.json"))
    ap.add_argument("--only", default=None, help="run one stage by id, e.g. A/proc")
    a = ap.parse_args()
    ROUNDS, REPS = a.rounds, a.reps

    report = {
        "host": {
            "load_before": loadavg(),
            "freq_mhz_before": freq_mhz(),
            "pinned_cpu": CPU,
            "rustc": subprocess.run(["rustc", "-V"], capture_output=True, text=True)
            .stdout.strip(),
            "profile": "-Copt-level=3 -Clto=thin -Ccodegen-units=16 (cargo --release)",
            "kernel": os.uname().release,
            "cpu": None,
        },
        "rounds": a.rounds,
        "reps": a.reps,
    }
    try:
        with open("/proc/cpuinfo") as f:
            for line in f:
                if line.startswith("model name"):
                    report["host"]["cpu"] = line.split(":", 1)[1].strip()
                    break
    except OSError:
        pass

    stages = [st for st in STAGES if a.only is None or st[0] == a.only]
    if not stages:
        raise SystemExit(f"no stage {a.only}")
    rows = []
    digests = {}
    items = {}
    for stage in stages:
        data, rh = run_paired(stage)
        rows.extend(rh)
        digests[stage[0]] = data["digest"]
        items[stage[0]] = {"items": data["items"], "out_bytes": data["out_bytes"],
                           "n": data["n"]}

    rss = {}
    for stage in stages:
        for variant in stage[6]:
            for kind in stage[5]:
                cell = run_single(stage, variant, kind)
                rss[f"{stage[0]}/k{kind}/{variant}"] = {
                    "vmhwm_mb": cell["vmhwm_kb"] / 1024.0,
                    "maxrss_mb": cell["maxrss_mb"],
                    "utime_s": cell["utime_s"],
                    "stime_s": cell["stime_s"],
                    "times_ns": cell["times_ns"],
                    "digest": cell["digest"],
                }

    cells, ratios = summarise(rows)
    report["cells"] = cells
    report["ratios"] = ratios
    report["rss"] = rss
    report["items"] = items
    report["digests"] = digests
    report["host"]["load_after"] = loadavg()
    report["host"]["freq_mhz_after"] = freq_mhz()
    report["code_size"] = {
        b: code_size(os.path.join(ROOT, "target", "release", b))
        for b in ("only-mono1", "only-mono", "only-mono16", "only-dyn", "only-dict")
    }

    os.makedirs(os.path.dirname(a.out), exist_ok=True)
    with open(a.out, "w") as f:
        json.dump(report, f, indent=2)

    print(f"{'cell':<22}{'median':>9}{'min':>8}{'p25':>8}{'p75':>8}{'vmhwm MB':>10}")
    for k, v in cells.items():
        print(f"{k:<22}{v['median_ms']:>9.2f}{v['min_ms']:>8.2f}{v['p25_ms']:>8.2f}"
              f"{v['p75_ms']:>8.2f}{rss[k]['vmhwm_mb']:>10.1f}")
    print()
    print(f"{'ratio vs mono':<24}{'median':>8}{'p25':>7}{'p75':>7}{'min':>7}{'max':>7}")
    for k, v in ratios.items():
        print(f"{k:<24}{v['median']:>8.3f}{v['p25']:>7.3f}{v['p75']:>7.3f}"
              f"{v['min']:>7.3f}{v['max']:>7.3f}")
    print()
    print("digests:", digests)
    print("code size:", {k: v.get(".text") for k, v in report["code_size"].items()})


if __name__ == "__main__":
    sys.exit(main())
