#!/usr/bin/env python3
"""Run one typeck-window cell: one tree, `reps` processes, one JSON object.

The instrument is the front-end map's (`experiments/frontend-1m/scripts/arms.py`),
plus one thing the map's runner does not keep: the whole 20 ms `VmRSS` **series**,
not just its maximum. The window this directory is about is

    type_check_crate's start boundary .. its own end boundary

read from one rep of one process, never one rep's boundary against another's.
The series is kept because the window's two halves are different quantities: the
boundary difference is what typeck *retains*, and the series' maximum inside the
window is what it *simultaneously held*. They are equal if nothing typeck builds
while checking a body is freed when the body is done; the gap between them is
the live-only part.

`-Zinput-stats` is parsed with counts kept, not only bytes: the `TypeckResults`
arithmetic needs nodes, and a byte total divided by a guessed node size is not a
node count.

  ./window.py --tree ~/tw/types-100k --label types-k16 --reps 2 --out ~/tw/arms.json

One JSON object on stdout and the same object under --out. Exit 2 on bad input
(a missing tree, a digest that does not match `--expect-digest`), 3 when a rep
exits non-zero -- a failed build is data and stays in the artifact with its code.
"""

import argparse
import importlib.util
import json
import os
import re
import signal
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
FE = os.path.join(ROOT, "experiments", "frontend-1m", "scripts", "arms.py")

sys.path.insert(0, ROOT)
from harness.core import host  # noqa: E402


def _front_end():
    spec = importlib.util.spec_from_file_location("fe_arms", FE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


FE_ARMS = _front_end()

# The boundary pair the typeck window is read between, and its neighbours.
WINDOWS = {
    "lower": ("type_check_crate", "start"),
    "typeck": ("type_check_crate", "end"),
    "mir": ("MIR_borrow_checking", "end"),
}


def windows_of(table):
    """Consecutive boundary readings of one process, in kB, keyed as the map does.

    `lower` is HIR lowering's net (typeck's start boundary minus the previous
    pass's end), `typeck` is the window this directory prices, `mir` is its
    neighbour for context. Every value is `rss_end` of a named row minus
    `rss_end` of the row before it, in the same rep.
    """
    rows = [r for r in table["rows"] if r["pass"] in
            ("resolve_postprocess", "drop_ast", "type_check_crate", "MIR_borrow_checking")]
    by_pass = {}
    for row in rows:
        by_pass.setdefault(row["pass"], []).append(row)
    out = {"rows": {}, "window_kb": {}, "boundary_kb": {}}
    for name in ("resolve_postprocess", "type_check_crate", "MIR_borrow_checking"):
        got = by_pass.get(name, [])
        out["rows"][name] = len(got)
        out["boundary_kb"][name] = got[0]["rss_end_kb"] if len(got) == 1 else None
    tc = by_pass.get("type_check_crate", [])
    if len(tc) == 1:
        out["boundary_kb"]["type_check_crate_start"] = tc[0]["rss_start_kb"]
    if out["rows"]["type_check_crate"] == 1:
        out["window_kb"]["typeck"] = (out["boundary_kb"]["type_check_crate"]
                                      - out["boundary_kb"]["type_check_crate_start"])
    if out["rows"]["MIR_borrow_checking"] == 1:
        out["window_kb"]["mir"] = (out["boundary_kb"]["MIR_borrow_checking"]
                                   - out["boundary_kb"]["type_check_crate"])
    return out


def cumulative_boundaries(table):
    """When each named pass began and ended, in seconds from the first row's start.

    The table has no timestamps, only each pass's own duration, so the timeline is
    the running sum: a pass's start is the sum of the durations before it, its end
    that plus its own. Time spent outside any pass is not on this timeline, which
    is why the placement is used to locate a *window inside the series* and never
    to compute a window's bytes (those come from the table's own RSS readings).
    """
    t, starts, ends = 0.0, {}, {}
    for row in table["rows"]:
        starts.setdefault(row["pass"], t)
        t += row["seconds"] or 0.0
        ends[row["pass"]] = t
    return {"starts": starts, "ends": ends}


def window_shape(series, open_kb, end_kb, next_kb, tol_kb):
    """What the sampled curve held inside the typeck window, and what it held at its close.

    Three readings, all from the same rep's 20 ms `VmRSS` series:

    * `open_at_s` -- the first sample that reaches typeck's own start boundary;
    * `close_at_s` -- the last sample before the next boundary (`MIR_borrow_checking`)
      that is back at or below the window's closing value plus `tol_kb`: the last
      moment the process held exactly what typeck left behind;
    * `peak_kb` -- the highest reading between those two.

    `residual_kb = peak - close` is therefore the part of the window that was held
    *during* checking and no longer held when it ended: state that belongs to a
    body being checked and is freed when the body is done. A window that only
    grows reports a residual within the series' own resolution, and `tol_kb` (1%
    of the closing value, at least 1 MB) is printed so a reader can see the band
    the claim sits in.

    When the series never comes back to the closing value (the process moved on
    without a plateau), the close is the first sample that *reaches* it and
    `never_returned` is true: the residual is then not measurable from the series
    and is reported as 0 with that flag, never as a number.
    """
    if not series or open_kb is None or end_kb is None or next_kb is None:
        return {"placed": False, "peak_kb": None, "close_kb": None, "residual_kb": None}
    i = 0
    while i < len(series) and series[i][1] < open_kb:
        i += 1
    if i >= len(series):
        return {"placed": False, "peak_kb": None, "close_kb": None, "residual_kb": None}
    open_at = series[i][0]
    j = i
    while j < len(series) and series[j][1] < next_kb:
        j += 1
    span = series[i:j] if j > i else series[i:i + 1]
    back = [pt for pt in span if pt[1] <= end_kb + tol_kb]
    never = not back
    if back:
        close_at = back[-1][0]
        region = [pt for pt in span if pt[0] <= close_at]
    else:
        first = [pt for pt in span if pt[1] >= end_kb]
        close_at = first[0][0] if first else span[0][0]
        region = span
    peak = max(region, key=lambda p: p[1])
    close = min(region, key=lambda p: abs(p[0] - close_at))
    return {"placed": True, "open_at_s": round(open_at, 3), "close_at_s": round(close_at, 3),
            "peak_kb": peak[1], "peak_at_s": round(peak[0], 3),
            "close_kb": close[1], "close_at_sample_s": round(close[0], 3),
            "residual_kb": (0 if never else peak[1] - close[1]),
            "never_returned": never, "tol_kb": tol_kb, "samples": len(region)}


_COUNT = re.compile(r"^hir-stats\s+(- )?([A-Za-z]+)\s+([\d_]+)\s*\(\s*[\d.]+%\)\s+([\d_]+)\s+(\d+)")


def input_counts(path):
    """HIR node counts and sizes by class, as `-Zinput-stats` prints them.

    A class is `(count, item_size)`; the top-level rows are the node classes and
    the indented `- Variant` rows are left out because their counts are already
    inside their class's row.
    """
    classes, seen = {}, False
    for line in open(path, errors="replace"):
        if line.startswith("hir-stats HIR STATS:"):
            seen = True
            continue
        if not seen:
            continue
        m = _COUNT.match(line.rstrip("\n"))
        if not m or m.group(1):
            continue
        name, count, size = m.group(2), int(m.group(4).replace("_", "")), int(m.group(5))
        classes[name] = classes.get(name, 0) + count
    return {"present": bool(classes), "classes": classes,
            "nodes_expr_pat_local": sum(classes.get(c, 0) for c in ("Expr", "Pat", "Local")),
            "nodes_total": sum(classes.values())}


def run_series(cmd, log_path, timeout, env, step=0.02):
    """`FE_ARMS.run_arm`, plus the whole series rather than only its maximum."""
    pid = os.fork()
    if pid == 0:
        fd = os.open(log_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
        os.dup2(fd, 1)
        os.dup2(fd, 2)
        try:
            os.execvpe(cmd[0], cmd, env)
        except Exception:
            os._exit(127)
    t0 = time.time()
    peak, peak_at, killed = 0, 0.0, False
    series = []
    status = ru = None
    while True:
        wpid, st, r = os.wait4(pid, os.WNOHANG)
        if wpid == pid:
            status, ru = st, r
            series.append([round(time.time() - t0, 3), None])
            break
        try:
            with open("/proc/%d/status" % pid) as f:
                for line in f:
                    if line.startswith("VmRSS:"):
                        kb = int(line.split()[1])
                        series.append([round(time.time() - t0, 3), kb])
                        if kb > peak:
                            peak, peak_at = kb, time.time() - t0
                        break
        except (FileNotFoundError, ProcessLookupError):
            pass
        if not killed and time.time() - t0 > timeout:
            os.kill(pid, signal.SIGKILL)
            killed = True
        time.sleep(step)
    # The closing sample has no reading: drop it, and never invent one.
    series = [s for s in series if s[1] is not None]
    return {
        "wall_s": round(time.time() - t0, 2),
        "ru_maxrss_kb": ru.ru_maxrss if ru is not None else None,
        "sampler_peak_kb": peak,
        "sampler_peak_at_s": round(peak_at, 2),
        "exit_code": (os.waitstatus_to_exitcode(status) if status is not None else None),
        "timed_out": killed,
        "series": series,
    }


def main(argv=None):
    ap = argparse.ArgumentParser(prog="window", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tree", required=True)
    ap.add_argument("--label", required=True)
    ap.add_argument("--knob", default="base")
    ap.add_argument("--k", type=int, default=0)
    ap.add_argument("--reps", type=int, default=1)
    ap.add_argument("--extra-flag", action="append", default=[])
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--expect-digest")
    ap.add_argument("--no-trim", action="store_true",
                    help="glibc accounting without trim: freed pages stay resident, so a "
                         "window is what the phase adds and no window is net of a trim")
    ap.add_argument("--out", required=True)
    ap.add_argument("--timeout", type=float, default=3000)
    args = ap.parse_args(argv)

    if args.reps < 1:
        print(json.dumps({"error": "busty: --reps must be >= 1, got %d" % args.reps}))
        return 2
    src = os.path.join(args.tree, "src", "lib.rs")
    if not os.path.exists(src):
        print(json.dumps({"error": "no src/lib.rs in %s" % args.tree}))
        return 2
    fingerprint = FE_ARMS.tree_fingerprint(args.tree)
    if args.expect_digest and fingerprint["tree_digest"] != args.expect_digest:
        print(json.dumps({"error": "tree digest %s is not %s"
                          % (fingerprint["tree_digest"], args.expect_digest)}))
        return 2
    rustc = args.rustc
    if not os.path.exists(rustc):
        rustc = "rustc"
    env = dict(os.environ, RUSTC_BOOTSTRAP="1")
    if args.no_trim:
        # MALLOC_TRIM_THRESHOLD_=-1 disables the free() trim and the top-of-heap
        # shrink; MALLOC_MMAP_THRESHOLD_ keeps large allocations on the heap so
        # munmap cannot return them either. RSS then only grows, and a boundary
        # difference is the pages a phase added rather than the net of what it
        # added against what the allocator handed back.
        env.update({"MALLOC_TRIM_THRESHOLD_": "-1",
                    "MALLOC_MMAP_THRESHOLD_": "1073741824",
                    "MALLOC_TOP_PAD_": "0"})

    out_dir = os.path.join(os.path.dirname(os.path.abspath(args.out)), "raw")
    os.makedirs(out_dir, exist_ok=True)
    cell = {
        "label": args.label, "knob": args.knob, "k": args.k, "lines": fingerprint["lines"],
        "fixture": fingerprint, "runtime": FE_ARMS.runtime(), "runtime_noise": host.noise(),
        "rustc": {"path": rustc, "verbose": FE_ARMS.sh("%s -Vv" % rustc).replace("\n", " | ")},
        "extra_flags": args.extra_flag, "allocator": ("no-trim" if args.no_trim else "default"),
        "reps": [],
    }
    cmd_base = [rustc, "--edition", "2024", "--crate-type", "lib",
                "--crate-name", "tw_%s" % re.sub(r"[^A-Za-z0-9_]", "_", args.label)]
    failed = False
    for i in range(args.reps):
        outdir = os.path.join(out_dir, "%s-rep%d" % (args.label, i + 1))
        os.makedirs(outdir, exist_ok=True)
        log = os.path.join(outdir, "stderr.txt")
        artifact = os.path.join(outdir, "lib.rlib")
        cmd = cmd_base + ["-o", artifact, "-Ztime-passes", "-Ztime-passes-format=json",
                          "-Zinput-stats"] + args.extra_flag + [src]
        print(">>> %s" % " ".join(cmd), flush=True)
        res = run_series(cmd, log, args.timeout, env)
        table = FE_ARMS.parse_pass_table(log)
        windows = windows_of(table)
        b = windows["boundary_kb"]
        tc_end_kb = b.get("type_check_crate")
        inside = window_shape(
            res["series"], b.get("type_check_crate_start"), tc_end_kb,
            b.get("MIR_borrow_checking"),
            tol_kb=max(1024, int((tc_end_kb or 0) * 0.01)))
        row = {k: v for k, v in res.items() if k != "series"}
        row.update({
            "cmd": cmd,
            "stderr_bytes": os.path.getsize(log),
            "stderr_sha256": FE_ARMS.digest(log),
            "artifact_bytes": os.path.getsize(artifact) if os.path.exists(artifact) else 0,
            "windows": windows,
            "inside_typeck": inside,
            "series_samples": len(res["series"]),
            "input_stats": input_counts(log),
            "pass_rows": table["rows_present"],
            "rows_in_file": table["rows_in_file"],
            "pass_names": table["names"],
            "pass_table": table["rows"],
        })
        cell["reps"].append(row)
        if res["exit_code"] != 0:
            failed = True
        print("RESULT " + json.dumps({k: v for k, v in row.items()
                                      if k not in ("pass_names", "pass_table", "cmd")}),
              flush=True)

    with open(args.out, "w") as f:
        json.dump(cell, f, indent=1)
        f.write("\n")
    print("WROTE %s" % args.out, flush=True)
    return 3 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
