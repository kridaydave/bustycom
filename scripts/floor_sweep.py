#!/usr/bin/env python3
"""Peak memory as `floor + slope * lines`, from an interleaved ladder, per arm.

`head_to_head.py` reports a ratio at the sizes it was given; a ratio alone cannot
say whether it will still hold on a crate ten times larger. This fits each arm
separately, so the ratio becomes a function with a limit rather than a number at a
favourable size:

  floor    what the compiler costs before it reads a line
  slope    what each thousand lines costs on top of that
  ceiling  slope ratio -- the ratio as lines go to infinity, which no size exceeds

Arms are compiled with one argv (`--edition`, `--crate-name`, `--crate-type lib`,
one source path, one `-o`), never through cargo, reps are interleaved with the order
alternating, and the fixture is the statements shape from `shape_peak.py`, so a rung
is a number of statements rather than a number of bytes.

The floor is also probed directly, because a fitted intercept is not one: `--probe`
compiles an empty file, a one-line file and a whitespace-only file per arm and
reports their peaks beside the fit. On short compiles a sampler under-reads, so the
probe reports its own sample count and `scripts/floor_peak.py` is the instrument for
a floor that needs decomposing.

One JSON object on stdout; `<out>/floor-sweep.json` is the same object. Exit 0 when
every rung measured, 2 for bad input or a missing binary, 3 when the wall budget ran
out.

  ./scripts/floor_sweep.py --out /tmp/fl --rungs 2k,5k,10k,20k --text
  ./scripts/floor_sweep.py --out /tmp/fl --arms rustc,bustc-release --probe
"""

import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, HERE)

from harness.core import exec as ex  # noqa: E402
import floor_math as fm  # noqa: E402
import head_to_head as h2h  # noqa: E402
import shape_peak as sp  # noqa: E402

BUSTC = {"bustc-debug": "compiler/target/debug/bustc",
         "bustc-release": "compiler/target/release/bustc"}

PROBES = (("empty", ""), ("one", "pub fn one() -> u64 { 1u64 }\n"),
          ("whitespace", "".join("   \t\n" for _ in range(4000))))


def arm_binary(arm):
    return "rustc" if arm == "rustc" else os.path.join(ROOT, BUSTC[arm])


def arm_present(arm):
    if arm == "rustc":
        return shutil.which("rustc") is not None
    return os.path.exists(arm_binary(arm))


def host_load():
    try:
        with open("/proc/loadavg") as f:
            return " ".join(f.read().split()[:3])
    except OSError:
        return None


def _flat_crate(dest, text, name):
    dest = os.path.abspath(dest)
    os.makedirs(os.path.join(dest, "src"), exist_ok=True)
    path = os.path.join(dest, "src", "lib.rs")
    with open(path, "w") as f:
        f.write(text)
    return {"name": name, "kind": "probe", "label": name, "lines": text.count("\n"),
            "files": 1, "dir": dest, "path": path, "edition": "2024",
            "sha256": h2h._fingerprint(dest)}


def _statements_crate(dest, want_lines, name):
    dest = os.path.abspath(dest)
    gen = sp.counted_crate(dest, want_lines, "statements")
    return {"name": name, "kind": "ladder", "label": name, "lines": gen["lines"],
            "files": gen["files"], "dir": gen["dir"],
            "path": os.path.join(gen["dir"], "src", "lib.rs"), "edition": "2024",
            "sha256": h2h._fingerprint(gen["dir"])}


def run_arm(compiler, entry, index, out_dir, timeout):
    """One compile under the exact instrument the rest of the memory lane uses.

    `ex.run` records `maxrss_kb` (wait4) beside the sampled tree peak, and `maxrss_kb`
    is deliberately not the number used here: `ru_maxrss` carries the parent's
    resident set at fork and `exec` does not clear it, so a floor read from it is the
    size of the harness's own Python rather than the compiler's. The tree peak is
    taken from `/proc`, which is the child's own pages.
    """
    path = os.path.join(out_dir, "out%d.rlib" % index)
    if os.path.exists(path):
        os.remove(path)
    rec = ex.run(h2h.argv_for(compiler, entry, path), cwd=h2h.COMPILER_DIR,
                 timeout=timeout, monitor_tree=True, rss_interval_s=h2h.SAMPLE_INTERVAL_S,
                 capture_head=h2h.CAPTURE)
    return {"exit": rec.get("exit"), "timed_out": bool(rec.get("timed_out")),
            "tree_peak_kb": rec.get("tree_rss_kb"), "tree_pss_kb": rec.get("tree_pss_kb"),
            "maxrss_kb": rec.get("maxrss_kb"), "wall_ms": rec.get("wall_ms"),
            "cpu_ms": rec.get("cpu_ms"),
            "bytes": os.path.getsize(path) if os.path.exists(path) else None,
            "stderr": (rec.get("stderr_head") or "")[:400]}


def sweep(plan, out_dir, timeout, deadline):
    """One interleaved round over every (case, arm) pair; the caller alternates order."""
    rows, counter = [], 0
    for case, arm, compiler in plan:
        counter += 1
        runs = os.path.join(out_dir, "runs")
        os.makedirs(runs, exist_ok=True)
        rec = run_arm(compiler, case, counter, runs, timeout)
        rec.update({"case": case["name"], "arm": arm, "lines": case["lines"],
                    "load": host_load()})
        rows.append(rec)
        if time.time() > deadline:
            return rows, "budget"
    return rows, "measured"


def aggregate(rows):
    """Per (case, arm): the peaks, their median, and the reps that exited 0."""
    by = {}
    for r in rows:
        if r.get("warm"):
            continue
        by.setdefault((r["case"], r["arm"]), []).append(r)
    summary = {}
    for (case, arm), rs in sorted(by.items()):
        peaks = [r["tree_peak_kb"] or r["maxrss_kb"] for r in rs]
        cpu = [r["cpu_ms"] for r in rs if r["cpu_ms"]]
        summary.setdefault(case, {})[arm] = {
            "lines": rs[0]["lines"], "exits": [r["exit"] for r in rs], "peak_kb": peaks,
            "median_kb": statistics.median(peaks),
            "spread_kb": (max(peaks) - min(peaks)) if len(peaks) > 1 else 0,
            "tree_pss_kb": [r["tree_pss_kb"] for r in rs],
            "wall_ms": [r["wall_ms"] for r in rs],
            "cpu_median_ms": round(statistics.median(cpu), 1) if cpu else None,
            "bytes": rs[0]["bytes"], "load": [r["load"] for r in rs]}
    return summary


def ladder_fits(summary, rungs, arms):
    """`floor + slope*lines` per arm over the rungs whose reps all exited 0."""
    fits = {}
    for arm in arms:
        points = []
        for rung in rungs:
            s = summary.get(rung["name"], {}).get(arm)
            if s and all(e == 0 for e in s["exits"]):
                points.append((s["lines"], s["median_kb"]))
        if len(points) >= 2:
            fits[arm] = fm.fit(points)
    return fits


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True, help="artifact directory")
    ap.add_argument("--rungs", default="2k,5k,10k,20k")
    ap.add_argument("--arms", default="rustc,bustc-debug,bustc-release")
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--warmup", type=int, default=1)
    ap.add_argument("--timeout", type=int, default=900)
    ap.add_argument("--budget", type=int, default=3600, help="wall seconds for the whole run")
    ap.add_argument("--probe", action="store_true", help="also compile an empty, a 1-line and a whitespace-only file per arm")
    ap.add_argument("--text", action="store_true", help="human table on stdout, JSON still written")
    args = ap.parse_args()

    arms = [a.strip() for a in args.arms.split(",") if a.strip()]
    unknown = [a for a in arms if a != "rustc" and a not in BUSTC]
    if unknown:
        raise SystemExit(json.dumps({"error": "no such arm: %s" % ", ".join(unknown)}))
    missing = [a for a in arms if not arm_present(a)]
    if missing:
        sys.stderr.write(json.dumps({"error": "no binary for %s" % ", ".join(missing),
                                     "hint": "cd compiler && cargo build --release -p "
                                             "busty-driver --bin bustc"}) + "\n")
        return 2

    out = os.path.abspath(args.out)
    os.makedirs(out, exist_ok=True)
    deadline = time.time() + args.budget
    started = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())

    rungs = []
    for spec in [s.strip() for s in args.rungs.split(",") if s.strip()]:
        want = h2h.lines_of(spec)
        if not want:
            raise SystemExit(json.dumps({"error": "rung %r is not a line count (2k, 2000)" % spec}))
        rungs.append(_statements_crate(os.path.join(out, "crates", "st", spec), want,
                                       "statements:%s" % spec))
    probes = []
    if args.probe:
        for name, text in PROBES:
            probes.append(_flat_crate(os.path.join(out, "crates", name), text, name))

    plan = [(c, a, arm_binary(a)) for c in rungs + probes for a in arms]
    rows, outcome = [], "measured"
    for i in range(args.warmup + args.reps):
        order = plan if i % 2 == 0 else list(reversed(plan))
        got, outcome = sweep(order, os.path.join(out, "r%d" % i), args.timeout, deadline)
        for r in got:
            r.update({"round": i, "warm": i < args.warmup})
        rows.extend(got)
        if outcome != "measured":
            break

    summary = aggregate(rows)
    payload = {"tool": "floor_sweep.py", "started": started, "outcome": outcome,
               "host": subprocess.run(["hostname"], capture_output=True, text=True).stdout.strip(),
               "nproc": os.cpu_count(), "kernel": os.uname().release,
               "arms": {a: ("rustc" if a == "rustc" else
                            os.path.relpath(arm_binary(a), ROOT)) for a in arms},
               "rungs": [c["lines"] for c in rungs], "reps": args.reps, "warmup": args.warmup,
               "load_first": rows[0]["load"] if rows else None,
               "load_last": rows[-1]["load"] if rows else None,
               "instrument": "10 ms tree VmRSS from /proc for the ladder, never ru_maxrss",
               "cases": summary, "fits": ladder_fits(summary, rungs, arms)}
    with open(os.path.join(out, "floor-sweep.json"), "w") as f:
        json.dump(payload, f, indent=2, sort_keys=True)

    if args.text:
        print("rung          arm          lines   peak MB  spread  cpu ms  load")
        for rung in rungs:
            for arm in arms:
                s = summary.get(rung["name"], {}).get(arm)
                if not s:
                    continue
                print("%-14s %-12s %7d %8.1f %7d %8s  %s"
                      % (rung["name"].split(":")[0] + ":" + rung["name"].split(":")[1],
                         arm, s["lines"], s["median_kb"] / 1024.0, s["spread_kb"],
                         s["cpu_median_ms"], ",".join(s["load"])))
        for arm, f in payload["fits"].items():
            print("%-14s floor %7.2f MB  slope %6.3f MB/1k  r2 %s  held-out %s%%"
                  % (arm, f["floor_kb"] / 1024.0, f["slope_kb_per_1k_lines"] / 1024.0,
                     f["r2"], f["held_out_pct"]))
        if "rustc" in payload["fits"] and "bustc-release" in payload["fits"]:
            r = fm.from_kb(payload["fits"]["rustc"]["floor_kb"],
                           payload["fits"]["rustc"]["slope_kb_per_1k_lines"])
            b = fm.from_kb(payload["fits"]["bustc-release"]["floor_kb"],
                           payload["fits"]["bustc-release"]["slope_kb_per_1k_lines"])
            print(json.dumps(fm.summary(r, b, sizes=tuple(payload["rungs"])), indent=2))
    else:
        print(json.dumps({k: payload[k] for k in ("outcome", "started", "load_first",
                                                  "load_last")}, indent=2))
    return 0 if outcome == "measured" else 3


if __name__ == "__main__":
    sys.exit(main())
