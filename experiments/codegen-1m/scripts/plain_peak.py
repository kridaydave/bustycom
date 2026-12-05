#!/usr/bin/env python3
"""The 1M peak without any instrument, to price the instrument.

The decomposition's arms carry `-Ztime-passes`, stamped rows and a 10 ms sampler.
This runs the same crate twice with none of them and reads `ru_maxrss` from
wait4, so the report can say whether a peak is the tier's cost or the
instrument's. Two reps, because one rep on this box is noise.

    python3 experiments/codegen-1m/scripts/plain_peak.py --tier 1m --reps 2
"""

import argparse
import json
import os
import statistics
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
sys.path.insert(0, ROOT)

from harness.core import fixture  # noqa: E402


def run_once(src: str, out: str, threads: str, opt: str) -> dict:
    cmd = ["rustc", "--edition", "2024", "--crate-type=lib", "--crate-name", "plain",
           src, "-o", out, f"-Copt-level={opt}", "-Ccodegen-units=16"]
    if threads:
        cmd += [f"-Zthreads={threads}"]
    env = {**os.environ, "RUSTC_BOOTSTRAP": "1"}
    t0 = time.time()
    p = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env)
    _, status, ru = os.wait4(p.pid, 0)
    return {"exit": os.waitstatus_to_exitcode(status), "ru_maxrss_kb": ru.ru_maxrss,
            "wall_s": round(time.time() - t0, 2), "threads": threads or "default",
            "bytes": os.path.getsize(out) if os.path.exists(out) else 0}


def main(argv=None):
    ap = argparse.ArgumentParser(prog="plain_peak", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tier", default="1m")
    ap.add_argument("--lines", type=int)
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--out", default="/tmp/busty-plain")
    ap.add_argument("--threads", default="4,1", help="comma separated -Zthreads values")
    ap.add_argument("--json-out", help="write the whole record here as well as stdout")
    args = ap.parse_args(argv)
    name = args.tier
    lines = args.lines or next((int(t["lines"]) for t in fixture.definitions(ROOT)["tiers"]
                                if t["name"] == name), None)
    if not lines:
        print(json.dumps({"error": f"unknown tier {name}"}))
        return 2
    dest = fixture.dest(ROOT, name)
    if not os.path.isdir(dest):
        fixture.generate(ROOT, None, lines=lines, dest_dir=dest)
    src = os.path.join(dest, "src", "lib.rs")
    os.makedirs(args.out, exist_ok=True)
    rows = []
    for threads in [t for t in args.threads.split(",") if t]:
        for rep in range(args.reps):
            rec = run_once(src, os.path.join(args.out, f"{name}-t{threads}-{rep}.rlib"),
                           threads, "0")
            rec.update({"tier": name, "rep": rep + 1, "lines": lines,
                        "maxrss_mb": round(rec["ru_maxrss_kb"] / 1024, 1)})
            rows.append(rec)
    fp = {"lines": lines, "files": 0, "sha256": None}
    dest = fixture.dest(ROOT, name)
    if os.path.isdir(dest):
        files = sorted(os.path.join(b, f) for b, _, fs in os.walk(dest)
                       for f in fs if f.endswith(".rs"))
        fp["files"] = len(files)
        fp["sha256"] = subprocess.run(
            ["bash", "-c", "find . -name '*.rs' | LC_ALL=C sort | xargs sha256sum | sha256sum"],
            cwd=dest, capture_output=True, text=True).stdout.split()[0]
    mem_kb = None
    try:
        mem_kb = int(open("/proc/meminfo").read().split("MemTotal:")[1].split()[0])
    except (OSError, IndexError, ValueError):
        pass
    doc = {
        "tool": "codegen-split/plain",
        "tier": name, "lines": lines,
        "instrument": "none: no -Ztime-passes, no stamped rows, no sampler",
        "basis": "ru_maxrss from wait4, kB/1024 as MB",
        "host": {"nproc": os.cpu_count(), "mem_total_kb": mem_kb,
                 "kernel": os.uname().release,
                 "rustc": subprocess.run(["rustc", "-Vv"], capture_output=True,
                                         text=True).stdout.splitlines()[0]},
        "fingerprint": fp,
        "rows": rows,
        # A median over the reps of each thread count, named as such: the plain
        # rows are the control the instrumented peak is priced against.
        "median_by_threads_mb": {t: statistics.median(
            [r["maxrss_mb"] for r in rows if r["threads"] == t])
            for t in sorted({r["threads"] for r in rows})},
        "script": "experiments/codegen-1m/scripts/plain_peak.py",
    }
    text = json.dumps(doc, indent=1)
    if args.json_out:
        with open(args.json_out, "w") as f:
            f.write(text + "\n")
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
