#!/usr/bin/env python3
"""Measure every cell of one rung, one cell at a time, and record everything.

One rung is one line count on one host. Each cell is rendered by `gen_cell.py`,
compiled by the repository's rustc with the front-end map's own arm
(`-Ztime-passes -Ztime-passes-format=json -Zinput-stats`), and reduced to bytes:

  ru_maxrss     the process peak, `wait4`, kB/1024 (the project's basis)
  sampler       a 20 ms `VmRSS` curve, whose maximum is checked against wait4
  boundaries    every named pass in the table: `rss_start`, `rss_end`, seconds
  nodes         `-Zinput-stats`' expanded-AST table: bytes by node class
  symbols       the fixture's distinct identifier texts and their bytes

Wall is recorded and never claimed. RSS and byte counts are.

  arms.py --rung 100000 --out DIR --cells base,pad,names-long
  arms.py --rung 100000 --out DIR --rep base    # one cell again, for noise

One JSON object on stdout; exit 2 on bad input, non-zero if a cell fails to
compile. The artifact is written to `<out>/arms-<rung>-<host>.json`.
"""

import argparse
import hashlib
import json
import os
import re
import signal
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
sys.path.insert(0, ROOT)

from harness.core import host  # noqa: E402


def _gen_module():
    import importlib.util
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "gen_cell.py")
    spec = importlib.util.spec_from_file_location("ast_window_gen", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


gen_cell = _gen_module()


def digest(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def mem_available_mb():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024
    return -1


def runtime():
    return {
        "hostname": os.uname().nodename,
        "kernel": os.uname().release,
        "nproc": os.cpu_count(),
        "memtotal_mb": [int(l.split()[1]) // 1024 for l in open("/proc/meminfo")
                        if l.startswith("MemTotal:")][0],
        "noise": host.noise(),
    }


def parse_pass_table(path):
    """Every `time: {...}` row in file order, plus what proves the file whole."""
    rows, rows_in_file, bad = [], 0, 0
    for line in open(path, "rb"):
        if not line.startswith(b"time: "):
            continue
        rows_in_file += 1
        try:
            item = json.loads(line[6:])
        except json.JSONDecodeError:
            bad += 1
            continue
        rows.append({
            "pass": item.get("pass"),
            "seconds": item.get("time"),
            "rss_start_kb": int(item.get("rss_start", 0)) // 1024,
            "rss_end_kb": int(item.get("rss_end", 0)) // 1024,
        })
    return {"rows": rows, "rows_in_file": rows_in_file, "rows_unparseable": bad}


def parse_input_stats(path):
    """The `-Zinput-stats` tables: node bytes by class, per (phase, kind)."""
    blocks, current = {}, None
    for line in open(path, errors="replace"):
        if not (line.startswith("ast-stats ") or line.startswith("hir-stats ")):
            continue
        body = line.split(" ", 1)[1].rstrip("\n")
        m = re.match(r"^(PRE|POST) EXPANSION AST STATS: (.*)$", body)
        if m:
            current = {"kind": "ast", "phase": m.group(1).lower(), "rows": {}}
            blocks["ast_%s" % m.group(1).lower()] = current
            if m.group(1) == "POST":
                current = blocks.setdefault("ast_post", current)
            continue
        m = re.match(r"^HIR STATS: (.*)$", body)
        if m:
            current = {"kind": "hir", "rows": {}}
            blocks["hir"] = current
            continue
        if current is None:
            continue
        cells = body.split()
        if not cells:
            continue
        if cells[0] == "Total":
            sizes = [c for c in cells[1:] if re.match(r"^[\d_]+$", c)]
            current["total_bytes"] = int(sizes[0].replace("_", "")) if sizes else None
            current["total_items"] = int(sizes[1].replace("_", "")) if len(sizes) > 1 else None
            continue
        m = re.match(r"^(- )?([A-Za-z]+)\s+([\d_]+)\s*\(\s*([\d.]+)%\)\s+([\d_]+)\s+(\d+)\s*$",
                     body)
        if m and not m.group(1):
            current["rows"][m.group(2)] = {
                "bytes": int(m.group(3).replace("_", "")),
                "count": int(m.group(5).replace("_", "")),
                "size": int(m.group(6)),
            }
    return {k: {"total_bytes": v.get("total_bytes"),
                "total_items": v.get("total_items"),
                "by_class": {name: row["bytes"] for name, row in v.get("rows", {}).items()},
                "count_by_class": {name: row["count"] for name, row in v.get("rows", {}).items()},
                "size_by_class": {name: row["size"] for name, row in v.get("rows", {}).items()},
                } for k, v in blocks.items()}


def run(cmd, log_path, timeout, env):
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
    status = ru = None
    while True:
        wpid, st, r = os.wait4(pid, os.WNOHANG)
        if wpid == pid:
            status, ru = st, r
            break
        try:
            with open("/proc/%d/status" % pid) as f:
                for line in f:
                    if line.startswith("VmRSS:"):
                        kb = int(line.split()[1])
                        if kb > peak:
                            peak, peak_at = kb, time.time() - t0
                        break
        except (FileNotFoundError, ProcessLookupError):
            pass
        if not killed and time.time() - t0 > timeout:
            os.kill(pid, signal.SIGKILL)
            killed = True
        time.sleep(0.02)
    return {
        "wall_s": round(time.time() - t0, 2),
        "ru_maxrss_kb": ru.ru_maxrss if ru is not None else None,
        "sampler_peak_kb": peak,
        "sampler_peak_at_s": round(peak_at, 2),
        "exit_code": os.waitstatus_to_exitcode(status) if status is not None else None,
        "timed_out": killed,
    }


def one_cell(cell, rung, work, out, rustc, timeout, cell_env=None):
    tree = os.path.join(work, "trees", "%d-%s" % (rung, cell))
    spec = gen_cell.generate(cell, rung, tree)
    os.makedirs(out, exist_ok=True)
    log = os.path.join(out, "raw", "%d-%s.stderr" % (rung, cell))
    os.makedirs(os.path.dirname(log), exist_ok=True)
    name = "cell_%d_%s" % (rung, cell.replace("-", "_"))
    artifact = os.path.join(work, "out", "%d-%s.rlib" % (rung, cell))
    os.makedirs(os.path.dirname(artifact), exist_ok=True)
    cmd = [rustc, "--edition", "2024", "--crate-name", name, "--crate-type", "lib",
           os.path.join(tree, "src", "lib.rs"), "-o", artifact,
           "-Z", "time-passes", "-Z", "time-passes-format=json", "-Z", "input-stats"]
    # rustc's object files land in TMPDIR, and this machine's /tmp is a small
    # tmpfs shared with every other thread: a full /tmp fails the link after the
    # window has been measured and turns a good reading into exit 1.
    tmp = os.path.join(work, "tmp")
    os.makedirs(tmp, exist_ok=True)
    env = dict(os.environ, RUSTC_BOOTSTRAP="1", TMPDIR=tmp)
    env.update(cell_env or {})
    before = mem_available_mb()
    print(">>> %s" % " ".join(cmd), flush=True)
    res = run(cmd, log, timeout, env)
    row = dict(res)
    row.update({
        "cmd": cmd,
        "cmd_text": " ".join(cmd),
        "fixture": {k: spec[k] for k in ("cell", "knobs", "lines", "files", "leaves",
                                         "items", "source_bytes", "digest", "symbols")},
        "cell_env": cell_env or {},
        "artifact_bytes": os.path.getsize(artifact) if os.path.exists(artifact) else 0,
        "stderr_bytes": os.path.getsize(log),
        "stderr_sha256": digest(log),
        "stderr": os.path.relpath(log, out),
        "mem_available_before_mb": before,
        "mem_available_after_mb": mem_available_mb(),
    })
    row["passes"] = parse_pass_table(log)
    row["input_stats"] = parse_input_stats(log)
    print("RESULT %s" % json.dumps({k: row[k] for k in
                                    ("wall_s", "ru_maxrss_kb", "sampler_peak_kb",
                                     "exit_code")}), flush=True)
    return row


def main(argv=None):
    ap = argparse.ArgumentParser(prog="arms", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rung", type=int, required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--work", default=os.path.expanduser("~/.capy/work/ast-window"))
    ap.add_argument("--cells", default=",".join(sorted(gen_cell.CELLS)))
    ap.add_argument("--rep", default="", help="a cell to measure a second time, for noise")
    ap.add_argument("--rustc", default=os.path.expanduser("~/.cargo/bin/rustc"))
    ap.add_argument("--cell-env", action="append", default=[], metavar="CELL=K=V,K=V",
                    help="environment for one cell, recorded in its row")
    ap.add_argument("--merge", action="store_true",
                    help="add these cells to the artifact already on disk instead of "
                         "starting a new one")
    ap.add_argument("--timeout", type=float, default=1800)
    args = ap.parse_args(argv)

    cells = [c.strip() for c in args.cells.split(",") if c.strip()]
    unknown = [c for c in cells if c not in gen_cell.CELLS]
    if unknown:
        print(json.dumps({"error": "unknown cells: %s" % ", ".join(unknown)}))
        return 2
    if not cells:
        print(json.dumps({"error": "no cells: an empty grid measures nothing"}))
        return 2
    version = subprocess.run([args.rustc, "-Vv"], capture_output=True, text=True)
    if version.returncode != 0:
        print(json.dumps({"error": "no rustc at %s" % args.rustc}))
        return 2

    path = os.path.join(args.out, "arms-%d.json" % args.rung)
    if args.merge and os.path.exists(path):
        with open(path) as f:
            art = json.load(f)
        for cell in cells:
            art["cells"].pop(cell, None)
    else:
        art = {
            "rung_lines": args.rung,
            "runtime": runtime(),
            "rustc": {"path": args.rustc,
                      "verbose": version.stdout.strip().replace("\n", " | ")},
            "cells": {},
        }
    def save():
        """Persist after every cell: a killed run keeps what it measured.

        A tier takes long enough that a lost connection is a real risk, and an
        artifact written only at the end turns one killed cell into a lost rung.
        """
        os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
        with open(path, "w") as f:
            json.dump(art, f, indent=1)
            f.write("\n")

    envs = {}
    for spec in args.cell_env:
        name, _, pairs = spec.partition("=")
        envs[name] = dict(kv.split("=", 1) for kv in pairs.split(",") if kv)

    failed = []
    for cell in cells:
        row = one_cell(cell, args.rung, args.work, args.out, args.rustc, args.timeout,
                       envs.get(cell))
        art["cells"][cell] = row
        if row["exit_code"] != 0:
            failed.append(cell)
        save()
    if args.rep:
        row = one_cell(args.rep, args.rung, args.work, args.out, args.rustc, args.timeout)
        art["repeat"] = {"cell": args.rep, "row": row}
        if row["exit_code"] != 0:
            failed.append(args.rep)
        save()
    save()
    print("WROTE %s" % path, flush=True)
    if failed:
        print(json.dumps({"error": "cells failed to compile: %s" % ", ".join(failed)}))
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
