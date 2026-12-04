#!/usr/bin/env python3
"""The 24-combination flat-bundle sweep, one JSON object out.

Per item count and worker count, two arms, each its own process:

  build     lower every item into one global store, then optimise every body with
            W workers holding their machine graphs at once. This is rustc's shape:
            all IR resident, codegen on top of it.
  stream    hold the bundle's index once and feed W workers one item at a time,
            each materialising and dropping it. This is the shape being priced.

`frontend` is measured once per item count, without workers: its peak is `X`, the
state the codegen phase inherits, and the number `P` is compared against.

Every sample is `wait4` `ru_maxrss` (exact per-process high-water) plus the 10 ms
whole-tree VmRSS peak, so `gap_mb` is what the per-process number cannot see.
Medians over `--reps`, with the spread kept beside each one.

The check that makes the comparison honest: `artifact_hash` must be identical
across every arm and worker count for one item count. If it is not, the streaming
arm did different work and the sweep fails rather than reporting a cheap number.

Wall is recorded and never claimed: this host is busy. RSS and byte counts are.
"""

import argparse
import json
import os
import statistics
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
sys.path.insert(0, ROOT)

from harness.core import exec as ex  # noqa: E402

HERE = os.path.join(ROOT, "experiments", "flat-bundle")
BIN_WRITE = os.path.join(HERE, "target", "release", "bundle-write")
BIN_WORK = os.path.join(HERE, "target", "release", "flat-bundle")


def _json(text):
    for line in reversed((text or "").strip().splitlines()):
        try:
            return json.loads(line)
        except json.JSONDecodeError:
            continue
    return None


def _run(argv):
    done = subprocess.run(argv, cwd=HERE, capture_output=True, text=True)
    data = _json(done.stdout)
    if data is None or done.returncode != 0:
        raise SystemExit(f"sweep: {' '.join(argv[:3])} failed ({done.returncode}): "
                         f"{(done.stdout + done.stderr).strip()[:600]}")
    return data


def _median(values):
    values = [value for value in values if value is not None]
    return int(statistics.median(values)) if values else None


def _measure(argv, reps):
    """Run one arm `reps` times and keep the median and spread of every peak."""
    rss, gap, tree, wall, accounted, artifacts = [], [], [], [], [], []
    floor, hashes = [], set()
    for _ in range(reps):
        rec = ex.run(argv, cwd=HERE, timeout=1800, monitor_tree=True, capture_head=4096)
        if rec.get("exit") != 0:
            raise SystemExit(f"sweep: {' '.join(argv[1:3])} exited {rec.get('exit')}: "
                             f"{(rec.get('stderr_tail') or '')[:400]}")
        data = _json(rec.get("stdout_head", "")) or {}
        rss.append(rec["maxrss_kb"])
        floor.append(rec.get("fork_floor_kb") or 0)
        sampled = rec.get("tree_rss_peak_kb") or 0
        tree.append(sampled)
        # GAP is the sampled whole-tree peak above the bytes this run can name, so
        # it is the part of the high-water no counter in the binary reaches. kB
        # minus bytes: divide, or the subtraction is between two units.
        gap.append(None if not sampled else
                   max(0.0, sampled - (data.get("accounted_bytes") or 0) / 1024))
        wall.append(rec["wall_ms"])
        accounted.append(data.get("accounted_bytes"))
        artifacts.append(data.get("artifact_bytes"))
        if data.get("artifact_hash") is not None:
            hashes.add(data["artifact_hash"])
    gap = [value for value in gap if value is not None]
    return {
        "maxrss_kb": _median(rss),
        "maxrss_spread_kb": [min(rss), max(rss)],
        "tree_peak_kb": _median(tree),
        "fork_floor_kb": _median(floor),
        "gap_kb": int(_median(gap)) if gap else None,
        "gap_spread_kb": [round(min(gap)), round(max(gap))] if gap else None,
        "wall_ms": _median(wall),
        "wall_spread_ms": [min(wall), max(wall)],
        "accounted_bytes": _median(accounted),
        "artifact_bytes": _median(artifacts),
        "hashes": sorted(hashes),
    }


def _noise():
    """The host's own verdict, so no delta here can be quoted without it."""
    try:
        done = subprocess.run([os.path.join(ROOT, "busty"), "doctor", "--json"],
                             cwd=ROOT, capture_output=True, text=True, timeout=120)
        return json.loads(done.stdout).get("noise") or {}
    except (OSError, subprocess.SubprocessError, json.JSONDecodeError):
        return {}


def _table(payload):
    """Markdown for the whole grid: raw peak, spread, and the two columns that
    make it readable — how far above the instrument's own fork floor it sits, and
    what the 10 ms tree sample reached."""
    head = ("| items | workers | arm | peak RSS MB | spread MB | above floor MB | "
            "tree peak MB | GAP MB | accounted B | artifact B |")
    rule = "|---:|---:|---|---:|---:|---:|---:|---:|---:|---:|"
    lines = [head, rule]
    for row in payload["rows"]:
        peak, floor, tree, gap = (row["maxrss_kb"], row.get("floor_kb"),
                                  row["tree_peak_kb"], row["gap_kb"])
        low, high = row["maxrss_spread_kb"]
        above = "-" if not floor else f"{(peak - floor) / 1024:.1f}"
        lines.append(
            f"| {row['items']} | {row['workers'] or '-'} | {row['arm']} | "
            f"{peak / 1024:.1f} | {(high - low) / 1024:.2f} | {above} | "
            f"{'-' if not tree else f'{tree / 1024:.1f}'} | "
            f"{'-' if gap is None else f'{gap / 1024:.1f}'} | "
            f"{row['accounted_bytes']} | {row['artifact_bytes']} |")
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="sweep", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--items", default="1,16,64,256")
    ap.add_argument("--workers", default="1,2,4")
    ap.add_argument("--stmts", type=int, default=4000)
    ap.add_argument("--seed", type=int, default=20261204)
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--out", default=os.path.join(HERE, "out"))
    args = ap.parse_args(argv)

    items_list = [int(v) for v in args.items.split(",") if v.strip()]
    workers_list = [int(v) for v in args.workers.split(",") if v.strip()]
    os.makedirs(args.out, exist_ok=True)

    # The instrument's own floor: `fork` hands a child the parent's resident set,
    # so every peak below carries the orchestrator's RSS once. Measured at the top
    # of each group, on the same instrument and in the same session, so it is a
    # fact beside every row rather than a correction nobody can check.
    floor = _measure(["/bin/true"], args.reps)
    print(f"floor: {floor['maxrss_kb'] / 1024:.1f} MB", file=sys.stderr, flush=True)

    bundles, rows, failures = {}, [], []
    for items in items_list:
        source = os.path.join(args.out, f"items{items}.rs")
        bundle = os.path.join(args.out, f"items{items}.bundle")
        made = _run([BIN_WRITE, "--source", source, "--bundle", bundle,
                     "--items", str(items), "--stmts", str(args.stmts),
                     "--seed", str(args.seed)])
        bundles[str(items)] = made
        print(f"items={items}: {made['source_bytes']} B source, {made['bundle_bytes']} B dump, "
              f"{made['index_bytes']} B index, {made['in_memory_bytes']} B per-item IR",
              file=sys.stderr, flush=True)

        # The floor beside this group's rows: `/bin/true` through the same
        # instrument, so a peak that matches it is the instrument, not the arm.
        group_floor = _measure(["/bin/true"], args.reps)
        print(f"  floor: {group_floor['maxrss_kb'] / 1024:.1f} MB",
              file=sys.stderr, flush=True)
        rows.append({"items": items, "workers": 0, "arm": "frontend",
                     "floor_kb": group_floor["maxrss_kb"],
                     **_measure([BIN_WORK, "--arm", "frontend", "--source", source], args.reps)})
        print(f"  frontend X: {rows[-1]['maxrss_kb'] / 1024:.1f} MB",
              file=sys.stderr, flush=True)

        for workers in workers_list:
            for arm, argv in (
                ("build", [BIN_WORK, "--arm", "build", "--source", source,
                           "--workers", str(workers)]),
                ("stream", [BIN_WORK, "--arm", "stream", "--bundle", bundle,
                            "--workers", str(workers)]),
            ):
                row = {"items": items, "workers": workers, "arm": arm,
                       "floor_kb": group_floor["maxrss_kb"], **_measure(argv, args.reps)}
                rows.append(row)
                print(f"  {arm} workers={workers}: {row['maxrss_kb'] / 1024:.1f} MB",
                      file=sys.stderr, flush=True)

        wanted = {hash for row in rows if row["items"] == items for hash in row["hashes"]}
        if len(wanted) != 1:
            failures.append(f"items={items}: artifact hashes disagree across arms: {sorted(wanted)}")

    payload = {"ok": not failures, "failed": failures, "noise": _noise(), "floor": floor,
               "stmts_per_item": args.stmts, "seed": args.seed, "reps": args.reps,
               "bundles": bundles, "rows": rows}
    with open(os.path.join(args.out, "sweep.json"), "w") as f:
        json.dump(payload, f, indent=1)
    table = _table(payload)
    with open(os.path.join(args.out, "sweep.md"), "w") as f:
        f.write(table + "\n")
    print(table, file=sys.stderr)
    json.dump(payload, sys.stdout, indent=2)
    sys.stdout.write("\n")
    return 2 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
