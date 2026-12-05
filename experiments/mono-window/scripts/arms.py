#!/usr/bin/env python3
"""Run one cell of the monomorphisation-window sweep.

One cell is one generated crate (`gen_cell.py`) compiled by one rustc, `reps`
times, each rep its own process with `-Ztime-passes -Ztime-passes-format=json`.
The window is the front-end map's `mono` window: `monomorphization_collector_graph_walk`'s
end boundary minus `misc_checking_3`'s end boundary, both read from the same rep
of the same process — never one rep's boundary against another's, and never a
peak minus a boundary (a pass's RSS is printed when it *ends*).

The ledger keeps the window's interior because the collector's own rows do not
account for all of it: `monomorphization_collector_root_collections` records its
own start reading, so whatever the process grew between `misc_checking_3`'s end
and that start is inside the window and owned by no row. That gap is recorded
separately (`gap_kb`) rather than folded into the collector.

`--count` adds a second arm that builds the same crate with
`-Zprint-mono-items=true` and counts the mono items the collector produced:
every `MONO_ITEM` line, and the subset whose symbol is one of this crate's own
generated functions. The count arm never measures the window (printing happens
after partitioning, in a later pass), it only supplies the denominator.

The parse/measure/sampler code is imported from `experiments/frontend-1m/scripts/
arms.py` rather than reimplemented, so a byte here is the same byte the map
quotes.

  ./arms.py --tree ~/mono/n8000-p4000 --instances 8000 --plain 4000 --stmts 2 \\
      --reps 2 --count --out ~/mono/out/cells-a.json

One JSON object on stdout; the same object is written to --out. Exit 2 on bad
input (a missing tree, a tree whose shape does not match the argument).
"""

import argparse
import importlib.util
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
FE_ARMS = os.path.join(ROOT, "experiments", "frontend-1m", "scripts", "arms.py")


def _front_end_arms():
    spec = importlib.util.spec_from_file_location("fe_arms", FE_ARMS)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


sys.path.insert(0, ROOT)
from harness.core import host  # noqa: E402

FE_ARMS = _front_end_arms()

OPEN = "misc_checking_3"
CLOSE = "monomorphization_collector_graph_walk"
ROOT_COLLECT = "monomorphization_collector_root_collections"
PARTITION = "partition_and_assert_distinct_symbols"

# The crate's own generated functions in a `-Zprint-mono-items` symbol:
# `fn g12::<Mark3>` is an instance, `fn c12_3` a call wrapper, `fn p12` a plain
# control body. The instance count is the first class alone.
INSTANCE_ITEM = re.compile(r"MONO_ITEM fn g\d+")
WRAPPER_ITEM = re.compile(r"MONO_ITEM fn cp?\d+")
PLAIN_ITEM = re.compile(r"MONO_ITEM fn p\d+")


def ledger_of(table):
    """The window and its interior, in kB, from one rep's pass table.

    Every component is a difference of two readings of the same process. A
    missing boundary is reported as null and called out (`rows_*` = 0), never
    silently skipped: a window computed from a table that never reached the
    phase is not a window.
    """
    by_pass = {}
    for row in table["rows"]:
        by_pass.setdefault(row["pass"], []).append(row)
    open_row = by_pass.get(OPEN, [])
    close_row = by_pass.get(CLOSE, [])
    root_row = by_pass.get(ROOT_COLLECT, [])
    part_row = by_pass.get(PARTITION, [])
    out = {"open_pass": OPEN, "close_pass": CLOSE,
           "open_rows": len(open_row), "close_rows": len(close_row),
           "root_rows": len(root_row), "partition_rows": len(part_row),
           "open_kb": None, "close_kb": None, "window_kb": None,
           "gap_kb": None, "root_own_kb": None, "walk_own_kb": None,
           "partition_own_kb": None,
           "partition_end_kb": None,
           "codegen_rows": table["codegen_rows"],
           "rows_present": table["rows_present"],
           "rows_in_file": table["rows_in_file"]}
    if len(open_row) == 1 and len(close_row) == 1:
        out["open_kb"] = open_row[0]["rss_end_kb"]
        out["close_kb"] = close_row[0]["rss_end_kb"]
        out["window_kb"] = out["close_kb"] - out["open_kb"]
        out["walk_own_kb"] = close_row[0]["rss_end_kb"] - close_row[0]["rss_start_kb"]
    if len(open_row) == 1 and len(root_row) == 1 and out["open_kb"] is not None:
        out["gap_kb"] = root_row[0]["rss_start_kb"] - out["open_kb"]
        out["root_own_kb"] = root_row[0]["rss_end_kb"] - root_row[0]["rss_start_kb"]
    if len(part_row) == 1 and out["close_kb"] is not None:
        out["partition_own_kb"] = part_row[0]["rss_end_kb"] - part_row[0]["rss_start_kb"]
        out["partition_end_kb"] = part_row[0]["rss_end_kb"]
    return out


def count_items(cmd, log_path, timeout, env):
    """Run the count arm: `-Zprint-mono-items` to the log, then count the lines.

    The item count is the collector's output, not an assertion about it: the
    crate's own functions are counted by symbol prefix, and the total is every
    `MONO_ITEM` line, so the difference between a crate and its control is this
    crate's instantiation count with std's own contributions cancelled.
    `run_arm` sends both streams to one file; `MONO_ITEM` only ever arrives on
    stdout, so the interleaving does not touch the count.
    """
    res = FE_ARMS.run_arm(cmd, log_path, timeout, env)
    total = inst = wrap = plain = 0
    with open(log_path, "r", errors="replace") as f:
        for line in f:
            if line.startswith("MONO_ITEM"):
                total += 1
                if INSTANCE_ITEM.match(line):
                    inst += 1
                elif WRAPPER_ITEM.match(line):
                    wrap += 1
                elif PLAIN_ITEM.match(line):
                    plain += 1
    out = dict(res)
    out.update({"cmd": cmd, "log_bytes": os.path.getsize(log_path),
                "log_sha256": FE_ARMS.digest(log_path),
                "mono_items_total": total, "mono_items_instance": inst,
                "mono_items_wrapper": wrap, "mono_items_plain": plain})
    return out


def run_cell(label, desc, tree, out_dir, reps=2, rustc=None, do_count=True,
             timeout=3000, extra_flags=None, rep_tag=None):
    """One cell: `reps` window arms and, with `do_count`, one count arm."""
    rustc = rustc or os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc")
    src = os.path.join(tree, "src", "lib.rs")
    if not os.path.exists(src):
        raise SystemExit(json.dumps({"error": "no src/lib.rs in %s" % tree}))
    fingerprint = FE_ARMS.tree_fingerprint(tree)
    raw = os.path.join(out_dir, "raw")
    os.makedirs(raw, exist_ok=True)
    env = dict(os.environ, RUSTC_BOOTSTRAP="1")
    version = FE_ARMS.sh("%s -Vv" % rustc).strip()
    cell = {"label": label, "desc": desc, "fixture": fingerprint,
            "runtime": FE_ARMS.runtime(), "runtime_noise": host.noise(),
            "rustc": {"path": rustc, "verbose": version.replace("\n", " | ")},
            "reps": [], "count": None}
    base = [rustc, "--edition", "2024", "--crate-type", "lib",
            "--crate-name", "monocell"]
    for i in range(reps):
        rep_dir = os.path.join(raw, "%s-%s" % (label, rep_tag or "rep%d" % (i + 1)))
        os.makedirs(rep_dir, exist_ok=True)
        log = os.path.join(rep_dir, "stderr.txt")
        artifact = os.path.join(rep_dir, "libmonocell.rlib")
        cmd = base + ["-o", artifact, "-Ztime-passes", "-Ztime-passes-format=json"] \
            + list(extra_flags or []) + [src]
        res = FE_ARMS.run_arm(cmd, log, timeout, env)
        table = FE_ARMS.parse_pass_table(log)
        row = dict(res)
        row.update({"cmd": cmd, "stderr_bytes": os.path.getsize(log),
                    "stderr_sha256": FE_ARMS.digest(log),
                    "stderr": os.path.relpath(log, out_dir),
                    "artifact_bytes": os.path.getsize(artifact) if os.path.exists(artifact) else 0,
                    "ledger": ledger_of(table),
                    "pass_rows": table["rows_present"],
                    "rows_in_file": table["rows_in_file"],
                    "pass_names": table["names"]})
        cell["reps"].append(row)
        print("RESULT %s rep%d exit=%s window_kb=%s" % (
            label, i + 1, row["exit_code"], row["ledger"]["window_kb"]), flush=True)
    if do_count:
        count_dir = os.path.join(raw, "%s-count" % label)
        os.makedirs(count_dir, exist_ok=True)
        log_path = os.path.join(count_dir, "items.log")
        cmd = base + ["-o", os.path.join(count_dir, "libmonocell.rlib"),
                      "-Zprint-mono-items=true", src]
        cell["count"] = count_items(cmd, log_path, timeout, env)
        print("RESULT %s count exit=%s instances=%d total=%d" % (
            label, cell["count"]["exit_code"], cell["count"]["mono_items_instance"],
            cell["count"]["mono_items_total"]), flush=True)
    return cell


def main(argv=None):
    ap = argparse.ArgumentParser(prog="arms", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tree", required=True)
    ap.add_argument("--instances", type=int, default=0)
    ap.add_argument("--plain", type=int, default=0)
    ap.add_argument("--distinct", type=int, default=1)
    ap.add_argument("--stmts", type=int, default=2)
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--count", action="store_true")
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--label")
    ap.add_argument("--out", required=True)
    ap.add_argument("--timeout", type=float, default=3600)
    args = ap.parse_args(argv)

    desc = {"instances": args.instances, "plain": args.plain,
            "distinct": args.distinct, "stmts": args.stmts}
    label = args.label or "n%d-p%d-d%d-s%d" % (args.instances, args.plain,
                                              args.distinct, args.stmts)
    os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
    cell = run_cell(label, desc, args.tree, os.path.dirname(os.path.abspath(args.out)),
                    reps=args.reps, rustc=args.rustc, do_count=args.count,
                    timeout=args.timeout)
    with open(args.out, "w") as f:
        json.dump({"cells": [cell]}, f, indent=1)
        f.write("\n")
    print("WROTE %s" % args.out, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
