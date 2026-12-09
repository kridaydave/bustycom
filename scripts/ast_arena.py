#!/usr/bin/env python3
"""What the flat body costs, in bytes per node and in peak RSS per 1k lines.

The census (`scripts/ast_census.py`) prices the boxed tree. `src/arena.rs` is the
flat representation of the same bodies, and this measures it two ways, from one
binary and one crate:

* **bytes** — the same compile with `BUSTY_AST_ARENA=count` builds every body both
  ways and asks `--print=busty-ast-census`, so the boxed rows and the arena rows
  are two readings of *one* tree built twice in one process. Bytes per node, kB per
  1k lines and the table they sit in come from there.
* **peak** — `BUSTY_AST_ARENA=replace` builds the body as flat nodes *instead of*
  the boxed one, and `BUSTY_STOP_AFTER=parse` ends the run at the parse boundary,
  so the peak is the tree's rather than the whole pipeline's. The two arms are the
  same binary in two modes, interleaved and alternating in one session, which is the
  paired experiment the crew's claim rules want.

An arm that produced no measurement is a refusal or a failure on its row, never a
zero. A plan that resolves to no rung exits 2: a job that measures nothing must not
report success.

  ./scripts/ast_arena.py --sizes 2k,10k --text
  ./scripts/ast_arena.py --shapes statements --sizes 2k,5k,10k --compact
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

BUSTC = os.path.join(ROOT, "compiler", "target", "debug", "bustc")
DEFAULT_SHAPES = "statements"
DEFAULT_SIZES = "2k,10k"
# The representation's two modes, as an arm name and the environment each sets.
MODE_TREE = "tree"
MODE_FLAT = "flat"


def census_argv(bustc, entry, out_path):
    # `--print` clears the emit set, and a run that stops at the parse boundary has
    # nothing to emit anyway, so no `--emit` is passed: the only artifact is the
    # census line on stdout.
    return h2h.argv_for(bustc, entry, out_path) + ["--print=busty-ast-census"]


def census_of(text):
    """The last JSON object a stopped run printed: the census is printed last."""
    payload = None
    for line in text.splitlines():
        line = line.strip()
        if line.startswith("{") and '"bodies"' in line:
            try:
                payload = json.loads(line)
            except ValueError:
                continue
    return payload


def run_arm(bustc, entry, mode, index, out_dir, timeout):
    """One arm of one round: the same argv, the mode in the environment."""
    os.makedirs(out_dir, exist_ok=True)
    out_path = os.path.join(out_dir, "out%d.rlib" % index)
    if os.path.exists(out_path):
        os.remove(out_path)
    env = dict(os.environ)
    env["BUSTY_STOP_AFTER"] = "parse"
    if mode == MODE_TREE:
        env["BUSTY_AST_ARENA"] = "count"
    else:
        env["BUSTY_AST_ARENA"] = "replace"
    rec = ex.run(census_argv(bustc, entry, out_path), cwd=h2h.COMPILER_DIR, timeout=timeout,
                 env=env, monitor_tree=True, rss_interval_s=h2h.SAMPLE_INTERVAL_S,
                 capture_head=h2h.CAPTURE)
    peak = rec.get("tree_rss_kb") or rec.get("maxrss_kb")
    row = {
        "mode": mode,
        "exit": rec.get("exit"),
        "timed_out": bool(rec.get("timed_out")),
        "peak_kb": peak,
        "peak_instrument": "tree VmRSS, 10 ms sampler" if rec.get("tree_rss_kb") else "process maxrss",
        "process_maxrss_kb": rec.get("maxrss_kb"),
        "tree_samples": rec.get("tree_samples"),
        "wall_ms": rec.get("wall_ms"),
        "stderr": (rec.get("stderr_head") or "")[:400],
    }
    row["census"] = census_of(rec.get("stdout_head") or rec.get("stdout") or "")
    return row


def sweep(entry, bustc, reps, warmup, out_dir, timeout, budget, deadline):
    """Interleave the two modes over `warmup + reps` rounds, order alternating."""
    runs = {MODE_TREE: [], MODE_FLAT: []}
    for i in range(warmup + reps):
        if budget and time.time() > deadline:
            return runs, "budget"
        order = [MODE_TREE, MODE_FLAT]
        if i % 2:
            order.reverse()
        for mode in order:
            rec = run_arm(bustc, entry, mode, i, os.path.join(out_dir, mode), timeout)
            rec["warm"] = i < warmup
            runs[mode].append(rec)
            if rec["timed_out"] or rec["exit"] != 0:
                return runs, "failed"
    return runs, "measured"


def census_row(rec, entry):
    """One mode's census, normalised by lines: the bytes half of the experiment."""
    rows = [r for r in ([rec] + rec.get("sibling_reps", [])) if r.get("census")]
    census = rows[-1]["census"] if rows else None
    if not census:
        return {"status": "no_census"}
    lines = entry["lines"] or 1
    boxed = {
        "nodes": census["nodes"],
        "bytes": census["inline_bytes"],
        "bytes_per_node": census["bytes_per_node"],
        "kb_per_klines": round(1000.0 * census["inline_bytes"] / lines / 1000.0, 1),
    }
    arena = census.get("arena") or {}
    flat = {
        "bodies": arena.get("bodies", 0),
        "statements": arena.get("statements", 0),
        "nodes": arena.get("nodes", 0),
        "bytes": arena.get("bytes", 0),
        "bytes_per_node": arena.get("bytes_per_node", 0.0),
        "kb_per_klines": round(1000.0 * arena.get("bytes", 0) / lines / 1000.0, 1),
        "refused_bodies": arena.get("refused_bodies", 0),
        "refusals": (arena.get("refusals") or [])[:6],
        "rows": arena.get("rows") or {},
    }
    return {"status": "measured", "boxed": boxed, "flat": flat}


def slope(points, key):
    """Marginal kB per 1k lines between the smallest and largest rung."""
    points = sorted((p["lines"], p[key]) for p in points if p.get(key) is not None)
    if len(points) < 2:
        return None
    (lo_lines, lo), (hi_lines, hi) = points[0], points[-1]
    if hi_lines == lo_lines:
        return None
    return round(1000.0 * (hi - lo) / (hi_lines - lo_lines), 1)


def summarise(rows, arm_runs):
    """One shape's answer: the slope of each arm's peak, and the paired ratio."""
    peaks = {mode: [] for mode in (MODE_TREE, MODE_FLAT)}
    for row in rows:
        for mode in peaks:
            points = []
            for rec in arm_runs[row["size"]][mode]:
                if rec.get("warm") or rec.get("peak_kb") is None:
                    continue
                points.append((row["lines"], rec["peak_kb"]))
            peaks[mode].append({"lines": row["lines"], "peak_kb": peeks_median(points)})
    slopes = {mode: slope(peeks, "peak_kb") for mode, peeks in peaks.items()}
    return {"peaks": peaks, "slopes_kb_per_klines": slopes}


def peeks_median(points):
    values = [kb for _, kb in points]
    return round(statistics.median(values), 1) if values else None


def paired_rungs(rows):
    """The paired per-rung ratio: flat peak over tree peak, and its spread."""
    out = []
    for row in rows:
        tree, flat = row["arms"].get(MODE_TREE), row["arms"].get(MODE_FLAT)
        if not tree or not flat or not tree.get("peak_kb") or not flat.get("peak_kb"):
            continue
        out.append({
            "size": row["size"],
            "lines": row["lines"],
            "tree_peak_kb": tree["peak_kb"],
            "flat_peak_kb": flat["peak_kb"],
            "ratio": round(flat["peak_kb"] / tree["peak_kb"], 3),
            "delta_kb": round(tree["peak_kb"] - flat["peak_kb"], 1),
        })
    return out


def render(payload):
    lines = ["# The flat body against the boxed tree", ""]
    noise = payload.get("host", {}).get("noise") or {}
    lines.append("host %s, noise.level `%s`, can_claim_differences `%s`, reps %s, warmup %s"
                 % (payload.get("host", {}).get("host", {}).get("cpu") or "unknown",
                    noise.get("level"), "true" if noise.get("can_claim_differences") else "false",
                    payload.get("reps"), payload.get("warmup")))
    lines.append("")
    lines.append("| shape | size | lines | boxed B/node | flat B/node | boxed kB/1k | flat kB/1k | ratio |")
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|")
    for shape in payload["shapes"]:
        for row in shape["rows"]:
            c = row.get("census") or {}
            if c.get("status") != "measured":
                lines.append("| %s | %s | %d | — | — | — | — | %s |"
                             % (shape["shape"], row["size"], row["lines"], c.get("status")))
                continue
            boxed, flat = c["boxed"], c["flat"]
            ratio = (round(boxed["bytes_per_node"] / flat["bytes_per_node"], 2)
                     if flat["bytes_per_node"] else None)
            lines.append("| %s | %s | %d | %.1f | %.1f | %.1f | %.1f | %s |"
                         % (shape["shape"], row["size"], row["lines"],
                            boxed["bytes_per_node"], flat["bytes_per_node"],
                            boxed["kb_per_klines"], flat["kb_per_klines"],
                            "%sx" % ratio if ratio else "—"))
    lines.append("")
    lines.append("| shape | arm | peak kB per 1k lines |")
    lines.append("|---|---|---:|")
    for shape in payload["shapes"]:
        for mode, value in (shape.get("slopes") or {}).items():
            lines.append("| %s | %s | %s |" % (shape["shape"], mode, "—" if value is None else "%.1f" % value))
    lines.append("")
    for rung in payload.get("paired") or []:
        lines.append("- %s lines: tree %.1f kB, flat %.1f kB, %sx (%+.1f kB)"
                     % (rung["lines"], rung["tree_peak_kb"], rung["flat_peak_kb"],
                        rung["ratio"], -rung["delta_kb"]))
    lines.append("")
    lines.append(payload.get("verdict") or "")
    return "\n".join(lines) + "\n"


def main(argv=None):
    ap = argparse.ArgumentParser(prog="ast_arena", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--bustc", default=BUSTC)
    ap.add_argument("--shapes", default=DEFAULT_SHAPES)
    ap.add_argument("--sizes", default=DEFAULT_SIZES)
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--warmup", type=int, default=1)
    ap.add_argument("--out", default="memory/ast-arena")
    ap.add_argument("--timeout", type=float, default=900.0)
    ap.add_argument("--budget-s", type=float, default=0.0)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--compact", action="store_true")
    args = ap.parse_args(argv)

    out_dir = os.path.join(ROOT, args.out)
    os.makedirs(out_dir, exist_ok=True)
    shape_names = [s.strip() for s in args.shapes.split(",") if s.strip()]
    sizes = [s.strip() for s in args.sizes.split(",") if s.strip()]
    deadline = time.time() + args.budget_s if args.budget_s else 0.0
    if not os.path.isfile(args.bustc):
        payload = {"ok": False, "error": "no bustc at %s" % args.bustc, "measured": 0}
        print(json.dumps(payload, indent=2))
        sys.exit(4)

    noise_before = host.noise()
    results = []
    arm_runs = {}
    for shape in shape_names:
        rows = []
        for size in sizes:
            entry = shapes.build(shape, size, os.path.join(out_dir, shape))
            runs, outcome = sweep(entry, args.bustc, args.reps, args.warmup,
                                  os.path.join(out_dir, "runs", shape, size, "arms"),
                                  args.timeout, args.budget_s, deadline)
            census = census_row(runs[MODE_TREE][-1] if runs[MODE_TREE] else {}, entry)
            rows.append({
                "shape": shape, "size": size, "lines": entry["lines"],
                "files": entry["files"], "source_sha256": entry["sha256"],
                "status": outcome, "census": census,
            })
            arm_runs.setdefault(shape, {})[size] = runs
        results.append({"shape": shape, "rows": rows})

    for shape in results:
        for row in shape["rows"]:
            runs = arm_runs[shape["shape"]][row["size"]]
            row["arms"] = {
                mode: {"peak_kb": peeks_median([(row["lines"], rec["peak_kb"])
                                                for rec in runs[mode]
                                                if not rec.get("warm") and rec.get("peak_kb")]),
                       "runs": len([rec for rec in runs[mode] if rec.get("peak_kb")]),
                       "exits": sorted({rec["exit"] for rec in runs[mode]})}
                for mode in (MODE_TREE, MODE_FLAT)
            }
        shape["slopes"] = {mode: slope([{"lines": row["lines"],
                                        "peak_kb": row["arms"][mode]["peak_kb"]}
                                       for row in shape["rows"]], "peak_kb")
                           for mode in (MODE_TREE, MODE_FLAT)}
        shape["paired"] = paired_rungs(shape["rows"])

    noise_after = host.noise()
    measured = sum(1 for shape in results for row in shape["rows"]
                   if (row.get("census") or {}).get("status") == "measured"
                   and row["arms"][MODE_FLAT]["peak_kb"])
    paired = [rung for shape in results for rung in shape.get("paired") or []]
    empty = measured == 0 or not paired
    payload = {
        "ok": not empty,
        "error": ("the plan measured nothing: %d rungs with a census and a peak" % measured)
                 if empty else None,
        "reps": args.reps, "warmup": args.warmup,
        "host": {"host": host.host_info(), "load": host.load_now(),
                 "noise": {"level": noise_after.get("level"),
                           "can_claim_differences": noise_after.get("claimable"),
                           "flags": noise_after.get("flags"),
                           "load": noise_after.get("load"),
                           "before": {"level": noise_before.get("level"),
                                      "load": noise_before.get("load")}}},
        "shapes": results,
        "paired": paired,
        "measured": measured,
        "verdict": ("measured %d rungs; the flat body's per-node bytes are from the same census "
                    "line as the boxed tree's, and the peak is what a run that stops at the parse "
                    "boundary held" % measured) if not empty else "nothing measured",
        "artifacts": {"json": os.path.join(args.out, "arena.json"),
                      "summary": os.path.join(args.out, "summary.md")},
    }
    util.write_json(os.path.join(out_dir, "arena.json"), payload)
    with open(os.path.join(out_dir, "summary.md"), "w") as handle:
        handle.write(render(payload))
    if args.text:
        print(render(payload))
    elif args.compact:
        print(json.dumps(payload, separators=(",", ":")))
    else:
        json.dump(payload, sys.stdout, indent=2)
        sys.stdout.write("\n")
    sys.exit(0 if payload["ok"] else 2)


if __name__ == "__main__":
    main()
