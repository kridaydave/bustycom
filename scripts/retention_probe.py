#!/usr/bin/env python3
"""Two bustc builds, one ladder: what a change to what the compiler retains did
to the peak.

The retention question is not answerable from one build. A structure either stays
resident from the phase that built it to the end of the compile, or it is dropped
when the item that owns it is done — and the difference shows up as a slope, not
as a single peak: a constant held for the whole crate costs the same at every
size, so it moves the intercept, while a copy of every body's tree grows with the
input, so it moves the slope.

So this runs the same crates through two builds, interleaved, one rep per arm per
round with the order alternating (`head_to_head.sweep`), and reports each arm's
peak per rung, its two-point slope between the largest rungs, the paired
difference, and the instrument's own noise floor beside it. A difference smaller
than the noise floor is printed with `claimable: false` and is not a result.

Beside the peaks it takes one extra run per arm per crate asked for
`BUSTY_PHASE_STAMPS` and `--print=busty-memory`: the capacity rows of the
crate-wide structures (`store`, `sources`, `diags`, `bodies`, `ast`,
`resolution`), and the allocator's live bytes at each phase boundary. That is
where the answer to "which structure is resident at the peak" comes from — the
peak run itself never reports it.

One JSON object on stdout, also `<out>/retention.json` beside a rendered
`<out>/summary.md`. Exit 0 when every (shape, size) measured, 2 when one did not,
4 when a binary is missing.

  ./scripts/retention_probe.py --a old/bustc --b new/bustc --text
  ./scripts/retention_probe.py --a compiler/target/debug/bustc \
      --b compiler/target/debug/bustc --shapes statements --sizes 10k,20k --compact
"""

import argparse
import json
import os
import statistics
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, HERE)

from harness.core import exec as ex  # noqa: E402
from harness.core import host, util  # noqa: E402
import head_to_head as h2h  # noqa: E402
import shape_peak as shapes  # noqa: E402

DEFAULT_SHAPES = "statements,items"
DEFAULT_SIZES = "5k,10k,20k"
# The rows `--print=busty-memory` writes, in the order the compiler prints them.
ROWS = ("store", "sources", "diags", "bodies", "ast", "tokens", "resolution",
        "live_heap", "peak_heap")


def slope(points):
    """kB per 1k lines between the first and last rung: a two-point slope.

    Two points do not test the line they draw, so the rungs they came from are
    printed with them and the largest two are what the number is taken from. A
    three-rung ladder also gets `head_to_head._fit`'s held-out residual.
    """
    pts = sorted((p for p in points if p.get("lines") and p.get("median_kb")),
                 key=lambda p: p["lines"])
    if len(pts) < 2:
        return {"slope_kb_per_klines": None,
                "refused": "fewer than two rungs measured"}
    first, last = pts[0], pts[-1]
    out = {
        "slope_kb_per_klines": round(
            (last["median_kb"] - first["median_kb"]) / ((last["lines"] - first["lines"]) / 1000.0), 1),
        "from_lines": first["lines"],
        "to_lines": last["lines"],
        "method": "two-point, between the first and last measured rung",
    }
    if len(pts) >= 3:
        fit = h2h._fit([(p["lines"], p["median_kb"]) for p in pts])
        out["fit"] = {k: fit.get(k) for k in ("slope_kb_per_klines", "intercept_kb",
                                              "held_out", "residual_pct")}
    return out


def attribution(binary, entry, out_dir, timeout):
    """One extra run asked for the stamps and the memory rows: the live-set."""
    stamps = os.path.join(out_dir, "phases.json")
    if os.path.exists(stamps):
        os.remove(stamps)
    env = dict(os.environ)
    env["BUSTY_PHASE_STAMPS"] = stamps
    out_path = os.path.join(out_dir, "attributed.rlib")
    cmd = h2h.argv_for(binary, entry, out_path) + ["--print=busty-memory"]
    rec = ex.run(cmd, cwd=h2h.COMPILER_DIR, timeout=timeout, env=env,
                 monitor_tree=True, capture_head=8192)
    payload = {"exit": rec.get("exit"), "peak_kb": rec.get("maxrss_kb")}
    try:
        with open(stamps) as f:
            table = json.load(f)
    except (OSError, ValueError):
        table = None
    if table:
        payload["heap"] = table.get("heap") or []
        payload["phases"] = [{"phase": m.get("phase"), "vm_hwm_kb": m.get("vm_hwm_kb"),
                             "vm_rss_kb": m.get("vm_rss_kb"), "defs": m.get("defs"),
                             "hir": m.get("hir"), "bodies": m.get("bodies")}
                            for m in (table.get("stamps") or [])]
    rows = {}
    for line in (rec.get("stdout_head") or "").splitlines():
        parts = line.split()
        if len(parts) == 2 and parts[0] in ROWS and parts[1].isdigit():
            rows[parts[0]] = int(parts[1])
    if rows:
        payload["rows"] = rows
    return payload


def process_median(arm):
    """The median `ru_maxrss` peak of an arm's kept reps, or None."""
    peaks = [p for p in (arm.get("process_peak_kb") or []) if p]
    return statistics.median(peaks) if peaks else None


def run_shape(shape, sizes, a, b, reps, warmup, out_dir, timeout, budget, deadline):
    rungs = []
    for size in sizes:
        entry = shapes.build(shape, size, out_dir)
        sub = os.path.join(out_dir, "runs", shape, size)
        # The alt arm is `None` on a two-arm sweep, which is the whole of what this
        # probe asks for; the tuple has carried it since the artifact began naming
        # its reference compiler.
        a_runs, b_runs, _alt_runs, outcome = h2h.sweep(entry, a, b, reps, warmup, sub,
                                                      timeout, budget, deadline)
        # One mapping, in `h2h`: a local default of `measured` here let a rung this
        # harness stopped at its wall enter the slope with a partial peak.
        status = h2h.status_of(outcome)
        rung = {"size": size, "lines": entry["lines"], "files": entry["files"],
                "source_sha256": entry["sha256"], "status": status,
                "a": h2h._arm_summary(a_runs), "b": h2h._arm_summary(b_runs)}
        if status == "measured":
            rung["a"]["attribution"] = attribution(a, entry, os.path.join(sub, "attr-a"), timeout)
            rung["b"]["attribution"] = attribution(b, entry, os.path.join(sub, "attr-b"), timeout)
        elif outcome in ("failed", "refused", "timeout"):
            rung["timeout" if outcome == "timeout" else "refused"] = h2h.refusal_of(
                a_runs if outcome == "failed" else b_runs)
        rungs.append(rung)
    measured = [r for r in rungs if r["status"] == "measured"]
    a_fit = slope([{"lines": r["lines"], "median_kb": r["a"]["median_kb"]} for r in measured])
    b_fit = slope([{"lines": r["lines"], "median_kb": r["b"]["median_kb"]} for r in measured])
    # `ru_maxrss` from `wait4` is the process's exact peak; the tree series above
    # is the same reading sampled at 10 ms and is the basis the repository's
    # published ratios use. Both slopes are reported so the claim can be read on
    # either, and they are the same quantity read two ways, never two claims.
    a_proc = slope([{"lines": r["lines"], "median_kb": process_median(r["a"])} for r in measured])
    b_proc = slope([{"lines": r["lines"], "median_kb": process_median(r["b"])} for r in measured])
    delta = None
    claimable = False
    reason = "no slope on one side"
    if a_fit.get("slope_kb_per_klines") is not None and b_fit.get("slope_kb_per_klines") is not None:
        delta = round(b_fit["slope_kb_per_klines"] - a_fit["slope_kb_per_klines"], 1)
        floor = max([r["a"]["noise_floor_kb"] or 0 for r in measured]
                    + [r["b"]["noise_floor_kb"] or 0 for r in measured]) * 1000.0 / 1000.0
        # A slope is kB per 1k lines; the noise floor is kB on one rung. A
        # difference between two rungs of the ladder has to clear the floor twice,
        # once at each end.
        needed = 2.0 * floor
        claimable = abs(delta) >= needed
        reason = ("the difference %s kB per 1k lines clears twice the noise floor %s kB"
                  % (delta, round(needed, 1)) if claimable else
                  "the difference %s kB per 1k lines is inside twice the noise floor %s kB"
                  % (delta, round(needed, 1)))
    delta_proc = None
    if a_proc.get("slope_kb_per_klines") is not None and b_proc.get("slope_kb_per_klines") is not None:
        delta_proc = round(b_proc["slope_kb_per_klines"] - a_proc["slope_kb_per_klines"], 1)
    return {"shape": shape, "rungs": rungs, "a_slope": a_fit, "b_slope": b_fit,
            "delta_kb_per_klines": delta, "claimable": claimable, "claim": reason,
            "process_basis": {"a_slope": a_proc, "b_slope": b_proc,
                              "delta_kb_per_klines": delta_proc}}


def render(payload):
    lines = ["# retention probe", ""]
    lines.append("host `%s`, noise `%s`, can_claim_differences `%s`"
                 % (payload["host"].get("hostname"), payload["host"]["noise"].get("level"),
                    payload["host"]["noise"].get("can_claim_differences")))
    for shape in payload["shapes"]:
        lines += ["", "## %s" % shape["shape"], ""]
        lines.append("| lines | a peak kB | b peak kB | a debomb | b debomb |")
        lines.append("|---:|---:|---:|---:|---:|")
        for r in shape["rungs"]:
            lines.append("| %s | %s | %s | %s | %s |" % (
                r["lines"], r["a"].get("median_kb"), r["b"].get("median_kb"),
                r["a"].get("noise_floor_kb"), r["b"].get("noise_floor_kb")))
        lines += ["", "a slope: %s kB per 1k lines" % (shape["a_slope"].get("slope_kb_per_klines")),
                  "b slope: %s kB per 1k lines" % (shape["b_slope"].get("slope_kb_per_klines")),
                  "difference: %s kB per 1k lines — %s (claimable: %s)"
                  % (shape["delta_kb_per_klines"], shape["claim"], shape["claimable"]),
                  "ru_maxrss basis: a %s, b %s, difference %s kB per 1k lines"
                  % (shape["process_basis"]["a_slope"].get("slope_kb_per_klines"),
                     shape["process_basis"]["b_slope"].get("slope_kb_per_klines"),
                     shape["process_basis"]["delta_kb_per_klines"])]
        for r in shape["rungs"]:
            for arm in ("a", "b"):
                attr = (r[arm].get("attribution") or {})
                if attr.get("rows"):
                    lines.append("`%s` at %s lines: rows %s" % (arm, r["lines"], attr["rows"]))
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--a", required=True, help="the build the change is judged against")
    ap.add_argument("--b", required=True, help="the build carrying the change")
    ap.add_argument("--shapes", default=DEFAULT_SHAPES)
    ap.add_argument("--sizes", default=DEFAULT_SIZES)
    ap.add_argument("--reps", type=int, default=5)
    ap.add_argument("--warmup", type=int, default=1)
    ap.add_argument("--out", default=os.path.join("memory", "retention"))
    ap.add_argument("--timeout", type=int, default=300)
    ap.add_argument("--budget-s", type=int, default=0)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--compact", action="store_true")
    args = ap.parse_args(argv)

    for path in (args.a, args.b):
        if not os.path.isfile(path):
            print(json.dumps({"error": "no compiler at %s" % path}))
            return 4
    out_dir = args.out if os.path.isabs(args.out) else os.path.join(ROOT, args.out)
    os.makedirs(out_dir, exist_ok=True)
    deadline = time.time() + args.budget_s if args.budget_s else 0
    sizes = [s.strip() for s in args.sizes.split(",") if s.strip()]
    shape_names = [s.strip() for s in args.shapes.split(",") if s.strip()]

    info = host.host_info()
    payload = {"a": os.path.abspath(args.a), "b": os.path.abspath(args.b),
               "reps": args.reps, "warmup": args.warmup,
               "host": {"hostname": info["hostname"],
                        "cpu": info["cpu"].get("Model name"),
                        "threads": info["threads"],
                        "noise": host.noise(),
                        "load": host.load_now()},
               "shapes": []}
    missing = 0
    for shape in shape_names:
        payload["shapes"].append(run_shape(shape, sizes, args.a, args.b, args.reps,
                                          args.warmup, out_dir, args.timeout,
                                          args.budget_s, deadline))
        if any(r["status"] != "measured" for r in payload["shapes"][-1]["rungs"]):
            missing += 1

    with open(os.path.join(out_dir, "retention.json"), "w") as f:
        json.dump(payload, f, indent=2)
    with open(os.path.join(out_dir, "summary.md"), "w") as f:
        f.write(render(payload) + "\n")
    if args.text:
        print(render(payload))
    elif args.compact:
        print(json.dumps({"shapes": [{"shape": s["shape"],
                                     "delta_kb_per_klines": s["delta_kb_per_klines"],
                                     "claimable": s["claimable"]} for s in payload["shapes"]],
                          "out": os.path.relpath(out_dir, ROOT)}))
    else:
        print(json.dumps(payload, indent=2))
    return 2 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
