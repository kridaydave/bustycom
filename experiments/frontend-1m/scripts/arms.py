#!/usr/bin/env python3
"""Run the front-end residency arms for one generated tier.

One tier, three arms, one JSON object:

  frontend   the whole pipeline with the instruments on:
             `-Ztime-passes -Ztime-passes-format=json`, `-Zinput-stats`,
             `-Zself-profile=<dir>`. The pass table is the residency ledger
             (a boundary RSS before every pass), input-stats is the expanded
             AST and HIR byte count by node class, and the self profile is an
             independent writer that says which passes existed.
  rlib       the same compile with no flags: the peak the tier is quoted on.
  metadata   `--emit=metadata -Zmeta-stats`: the encoder's section bytes and
             the frontend-only peak.

Peak is `wait4(2)` `ru_maxrss` (kB), the project's basis; a 20 ms `VmRSS`
sampler runs alongside. Whole-tree RSS only: wall is recorded and never
claimed. Every stderr is written whole to `<out>/raw/`, never truncated, and
the JSON records its byte count and digest so a reader can tell a cut table
from a whole one.

  arms.py --fixture ~/f1m/fixture/1000000 --lines 1000000 --out ~/f1m/out
  arms.py --fixture DIR --lines N --arms frontend
"""

import argparse
import hashlib
import json
import os
import re
import signal
import struct
import subprocess
import sys
import time


def sh(cmd):
    p = subprocess.run(cmd, shell=True, capture_output=True, text=True)
    return p.stdout.strip()


def runtime():
    mem = None
    for line in open("/proc/meminfo"):
        if line.startswith("MemTotal:"):
            mem = int(line.split()[1]) // 1024
    return {
        "memtotal_mb": mem,
        "nproc": os.cpu_count(),
        "cpu": (sh("grep -m1 'model name' /proc/cpuinfo").split(":", 1) + [""])[1].strip(),
        "hostname": os.uname().nodename,
        "kernel": os.uname().release,
        "swap_mb": int(sh("awk '/SwapTotal/{print $2}' /proc/meminfo") or 0) // 1024,
    }


def mem_available_mb():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024
    return -1


def tree_fingerprint(root):
    """The fixture's identity: line count, file count, source bytes, tree digest."""
    files = []
    for dirpath, _dirnames, filenames in os.walk(root):
        for name in filenames:
            if name.endswith(".rs"):
                files.append(os.path.join(dirpath, name))
    files.sort()
    h = hashlib.sha256()
    lines = size = 0
    for path in files:
        rel = "./" + os.path.relpath(path, root)
        digest = hashlib.sha256(open(path, "rb").read()).hexdigest()
        h.update(("%s  %s\n" % (digest, rel)).encode())
        data = open(path, "rb").read()
        size += len(data)
        lines += data.count(b"\n")
    return {"files": len(files), "lines": lines, "source_bytes": size,
            "tree_digest": h.hexdigest()}


# ---- pass table -----------------------------------------------------------

# The map's five-name codegen-row set. Its count is published as
# `codegen_rows_in_table` in `map.json`; the counts it is not are
# `codegen_boundary_rows` (the pair a window is read from, in `capture_cut.py`)
# and `codegen_crate_rows` (the one row a boundary RSS comes from,
# `harness/core/runner.py`). `test_codegen_row_names` holds the three apart.
CODEGEN_ROWS_IN_TABLE = ("codegen_crate", "codegen_to_LLVM_IR", "LLVM_passes",
                         "finish_ongoing_codegen", "codegen_module")


_TS = re.compile(r"^\d{4}")


def parse_pass_table(path):
    """Every `time: {...}` row, in file order, plus what proves the file whole.

    `rows` is every row parsed; `rows_in_file` is every `time: ` line in the
    file. They are separate numbers on purpose: a parse that silently skipped a
    row it could not read would otherwise read as a complete table.
    """
    rows, rows_in_file, bad = [], 0, []
    for line in open(path, "rb"):
        if line.startswith(b"time: "):
            rows_in_file += 1
            try:
                item = json.loads(line[6:])
            except json.JSONDecodeError:
                bad.append(len(rows) + len(bad))
                continue
            rows.append({
                "pass": item.get("pass"),
                "seconds": item.get("time"),
                "rss_start_kb": int(item.get("rss_start", 0)) // 1024,
                "rss_end_kb": int(item.get("rss_end", 0)) // 1024,
            })
    names, counts = [], {}
    for row in rows:
        if row["pass"] not in counts:
            names.append(row["pass"])
        counts[row["pass"]] = counts.get(row["pass"], 0) + 1
    return {
        "rows_present": len(rows),
        "rows_in_file": rows_in_file,
        "rows_unparseable": len(bad),
        "names": names,
        "counts": counts,
        "first": rows[0] if rows else None,
        "last": rows[-1] if rows else None,
        "codegen_rows": sum(counts.get(n, 0) for n in CODEGEN_ROWS_IN_TABLE),
        "rows": rows,
    }


# ---- input-stats ----------------------------------------------------------

def parse_input_stats(path):
    """The `-Zinput-stats` tables: expanded AST and HIR bytes by node class.

    The size column is rustc's own `size_of` times the count it counted, so a
    row is a measured byte figure for that node class and the arena overhead
    over it is the residual, not a guess.
    """
    blocks, current, prefix = {}, None, None
    for line in open(path, errors="replace"):
        if not line.startswith("ast-stats ") and not line.startswith("hir-stats "):
            continue
        body = line.split(" ", 1)[1].rstrip("\n")
        tag = body.split(" ", 1)[0]
        m = re.match(r"^(PRE|POST) EXPANSION AST STATS: (.*)$", body)
        if m:
            current = {"kind": "ast", "phase": m.group(1).lower(), "crate": m.group(2),
                       "rows": []}
            blocks[f"ast_{m.group(1).lower()}"] = current
            prefix = "ast-stats "
            continue
        m = re.match(r"^HIR STATS: (.*)$", body)
        if m:
            current = {"kind": "hir", "crate": m.group(1), "rows": []}
            blocks["hir"] = current
            prefix = "hir-stats "
            continue
        if current is None:
            continue
        m = re.match(r"^(Total|-?\s*-?\s*[A-Za-z])", body)
        cells = body.split()
        if not cells:
            continue
        if cells[0] == "Total":
            # `Total       8_176                   152`
            sizes = [c for c in cells[1:] if re.match(r"^[\d_]+$", c)]
            current["total_bytes"] = int(sizes[0].replace("_", "")) if sizes else None
            current["total_items"] = int(sizes[-1].replace("_", "")) if len(sizes) > 1 else None
            continue
        m = re.match(r"^(- )?([A-Za-z]+)\s+([\d_]+)\s*\(", body)
        if not m:
            continue
        sub, name, size = m.group(1), m.group(2), int(m.group(3).replace("_", ""))
        if sub:  # a variant row carries no item size of its own
            continue
        current["rows"].append({"class": name, "bytes": size})
    out = {}
    for key, block in blocks.items():
        out[key] = {
            "crate": block.get("crate"),
            "total_bytes": block.get("total_bytes"),
            "total_items": block.get("total_items"),
            "by_class": {r["class"]: r["bytes"] for r in block["rows"]},
        }
    return out


# ---- meta-stats -----------------------------------------------------------

def parse_meta_stats(path):
    sections, total = {}, None
    for line in open(path, errors="replace"):
        if not line.startswith("meta-stats "):
            continue
        body = line[len("meta-stats "):].rstrip("\n")
        m = re.match(r"^(\S.*?)\s{2,}([\d_]+)(?:\s+\(\s*([\d.]+)%)?", body)
        if not m:
            continue
        name, size = m.group(1).strip(), int(m.group(2).replace("_", ""))
        if name == "Total":
            total = size
        elif name != "Section":
            sections[name] = sections.get(name, 0) + size
    return {"sections": sections, "total_bytes": total if total is not None
            else sum(sections.values()), "section_count": len(sections)}


# ---- self profile ---------------------------------------------------------

def self_profile_dir(argv):
    for i, tok in enumerate(argv):
        value = None
        if tok in ("-Z", "--") and i + 1 < len(argv):
            value = argv[i + 1]
        elif tok.startswith("-Z") and len(tok) > 2:
            value = tok[2:]
        if value and value.startswith("self-profile="):
            return value.split("=", 1)[1] or None
    return None


def self_profile_labels(directory):
    """The labels the self profiler wrote, read out of its own string table.

    measureme's event stream needs the `summarize` tool to decode and it is not
    in this toolchain; its string table is plain text in the same file, so the
    *inventory* of names it recorded is readable. That is what this returns: a
    second writer's list, which is what catches a table that stopped before
    codegen -- or shows that the second writer stopped there itself.
    """
    files = sorted(f for f in os.listdir(directory) if f.endswith(".mm_profdata"))
    if not files:
        return {"files": [], "labels": []}
    path = os.path.join(directory, files[-1])
    data = open(path, "rb").read()
    labels = []

    def printable(blob):
        return blob and all(32 <= c < 127 for c in blob) and b"\xff" not in blob

    for chunk in data.split(b"\xff"):
        if printable(chunk) and len(chunk) > 2:
            labels.append(chunk.decode())
    # The event stream and the string table share the file; a label is a
    # printable run between 0xff separators, and the header strings are longer
    # prose. Keep the runs that are identifier-shaped.
    ident = re.compile(r"^[A-Za-z_][A-Za-z0-9_:<>, ]*$")
    labels = [l for l in labels if ident.match(l) and len(l) < 120]
    return {"file": files[-1], "bytes": os.path.getsize(path), "labels": labels}


# ---- the runner -----------------------------------------------------------

def run_arm(cmd, log_path, timeout, env):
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
        "exit_code": (os.waitstatus_to_exitcode(status) if status is not None else None),
        "timed_out": killed,
    }


def digest(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main(argv=None):
    ap = argparse.ArgumentParser(prog="arms", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fixture", required=True, help="rendered tree with src/lib.rs")
    ap.add_argument("--lines", required=True, type=int)
    ap.add_argument("--out", required=True, help="directory for the JSON and raw/"
                    " stderr; one file per tier")
    ap.add_argument("--rustc", default=os.path.expanduser("~/.cargo/bin/rustc"))
    ap.add_argument("--arms", default="frontend,rlib,metadata")
    ap.add_argument("--timeout", type=float, default=2400)
    ap.add_argument("--crate-name", help="defaults to fixture_<lines>")
    ap.add_argument("--expect-digest", help="fail (exit 2) unless the tree digests so")
    args = ap.parse_args(argv)

    src = os.path.join(args.fixture, "src", "lib.rs")
    if not os.path.exists(src):
        print(json.dumps({"error": "no src/lib.rs in %s" % args.fixture}))
        return 2
    name = args.crate_name or "fixture_%d" % args.lines
    raw = os.path.join(args.out, "raw")
    os.makedirs(raw, exist_ok=True)

    fingerprint = tree_fingerprint(args.fixture)
    if args.expect_digest and fingerprint["tree_digest"] != args.expect_digest:
        print(json.dumps({"error": "fixture digest %s is not %s"
                          % (fingerprint["tree_digest"], args.expect_digest)}))
        return 2

    env = dict(os.environ, RUSTC_BOOTSTRAP="1")
    version = subprocess.run([args.rustc, "-Vv"], capture_output=True, text=True).stdout
    result = {
        "tier_lines": args.lines,
        "crate_name": name,
        "fixture": fingerprint,
        "runtime": runtime(),
        "rustc": {"path": args.rustc,
                  "verbose": version.strip().replace("\n", " | ")},
        "arms": {},
    }

    base = [args.rustc, "--edition", "2024", "--crate-name", name, "--crate-type", "lib", src]

    for arm in [a.strip() for a in args.arms.split(",") if a.strip()]:
        outdir = os.path.join(args.out, "out", "%s-%d" % (arm, args.lines))
        os.makedirs(outdir, exist_ok=True)
        log = os.path.join(raw, "%s-%d.stderr" % (arm, args.lines))
        if arm == "frontend":
            spdir = os.path.join(args.out, "self-profile-%d" % args.lines)
            extra = ["-Z", "time-passes", "-Z", "time-passes-format=json",
                     "-Z", "input-stats", "-Z", "self-profile=%s" % spdir,
                     "-Z", "self-profile-events=default"]
            artifact = os.path.join(outdir, "%s.rlib" % name)
        elif arm == "frontend_no_profile":
            # The ledger's arm. `-Zself-profile` records an event per query and
            # at 1M lines that costs ~2 GB: measured, it makes this arm's peak
            # 10,393 MB against the plain build's 8,394 MB. The pass table and
            # input-stats do not need it, so the map is measured without it.
            extra = ["-Z", "time-passes", "-Z", "time-passes-format=json",
                     "-Z", "input-stats"]
            artifact = os.path.join(outdir, "%s.rlib" % name)
        elif arm == "rlib":
            extra, artifact = [], os.path.join(outdir, "%s.rlib" % name)
        elif arm == "metadata":
            extra = ["--emit", "metadata", "-Z", "meta-stats"]
            artifact = os.path.join(outdir, "%s.rmeta" % name)
        else:
            print(json.dumps({"error": "unknown arm: %s" % arm}))
            return 2
        cmd = base + ["-o", artifact] + extra
        before = mem_available_mb()
        print(">>> %s" % " ".join(cmd), flush=True)
        res = run_arm(cmd, log, args.timeout, env)
        row = dict(res)
        row.update({"cmd": cmd, "artifact": artifact,
                    "artifact_bytes": os.path.getsize(artifact) if os.path.exists(artifact) else 0,
                    "stderr_bytes": os.path.getsize(log),
                    "stderr_sha256": digest(log),
                    "stderr": os.path.relpath(log, args.out),
                    "mem_available_before_mb": before,
                    "mem_available_after_mb": mem_available_mb()})
        if arm in ("frontend", "frontend_no_profile"):
            row["time_passes"] = parse_pass_table(log)
            row["input_stats"] = parse_input_stats(log)
            sp = self_profile_dir(cmd)
            row["self_profile"] = self_profile_labels(sp) if sp else None
        if arm == "frontend" and row.get("self_profile"):
            if row["self_profile"]:
                labels = set(row["self_profile"]["labels"])
                names = row["time_passes"]["names"]
                row["self_profile"]["table_names_present"] = [n for n in names if n in labels]
                row["self_profile"]["table_names_missing"] = [n for n in names if n not in labels]
        elif arm == "metadata":
            row["meta_stats"] = parse_meta_stats(log)
        result["arms"][arm] = row
        print("RESULT " + json.dumps({k: v for k, v in row.items()
                                      if k not in ("cmd",)}), flush=True)

    out = os.path.join(args.out, "arms-%d.json" % args.lines)
    with open(out, "w") as f:
        json.dump(result, f, indent=1)
        f.write("\n")
    print("WROTE %s" % out, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
