#!/usr/bin/env python3
"""What rustc costs, as a process, across rungs — the denominator for the 10x bar.

Every figure the programme quotes is a ratio, so this script measures the
denominator with one instrument on every rung:

  * the whole build's peak, three ways — the sum of every live process's own
    `VmHWM` (an additive high-water, so it can never understate), the 10 ms
    tree-PSS curve (shared pages split by mapping, so a parallel build is not
    double-counted), and `ru_maxrss` from `wait4` (what `/usr/bin/time -v`
    prints), which cross-checks the sampler against the kernel's own field;
  * per-crate peaks, from a `RUSTC_WRAPPER` that records each rustc's own
    `ru_maxrss` — the sum of crates is not the build peak, it is the
    distribution that names which crates dominate;
  * dependency counts and artifact bytes, from `cargo metadata` and the target
    directory.

The compiler is whatever `RUSTC` says. A rung is data in `plan.json`; nothing
here names rustc, so the same plan measures the busty compiler with one
environment variable changed.

Rungs are of two kinds. `fixture` compiles one generated crate with `$RUSTC`
directly — the line-count ladder from `fixtures/tiers.json` plus intermediate
sizes. `cargo` runs `cargo build` over a pinned repository, where the per-crate
wrapper applies too.

One JSON object on stdout. Exit 0 when every selected rung measured, 2 when a
rung failed or an input is wrong (the JSON says which), 3 when the budget ran
out before a rung started.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import threading
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
sys.path.insert(0, ROOT)

from harness.core import fixture, host as hostmod, sampler  # noqa: E402

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLAN_PATH = os.path.join(HERE, "plan.json")
ARTIFACT = os.path.join(HERE, "results", "denominator.json")
README = os.path.join(HERE, "README.md")
WRAPPER = os.path.join(HERE, "scripts", "rustc_wrap.py")
INTERVAL_MS = 10
# What the sampler needs left over for the rest of the machine after a build's
# peak. A rung whose peak lands inside this reserve is reported as not fitting:
# the kernel would have to swap or kill to hold it.
RESERVE_KB = 1024 * 1024

_VMHWM = re.compile(r"^VmHWM:\s+(\d+)\s+kB", re.M)


def read_json(path):
    with open(path) as f:
        return json.load(f)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def mib(kb):
    return None if kb is None else round(kb / 1024, 1)


def hwm_kb(pid: int) -> int:
    try:
        with open(f"/proc/{pid}/status", errors="replace") as f:
            m = _VMHWM.search(f.read())
            return int(m.group(1)) if m else 0
    except OSError:
        return 0


def children_all(pid: int) -> list:
    """Every child of a process, whichever thread spawned it.

    `harness/core/sampler.children` reads the main thread's `children` file and
    is right for rustc, which spawns from its main thread. cargo does not: it
    spawns rustc from jobserver worker threads, so a walk through
    `/proc/<pid>/task/<pid>/children` sees cargo alone and reports a 690 MiB
    build peak as 65 MiB. Measured 2026-12-06 on `blueline-dev` — the `wait4`
    cross-check caught it, which is the reason the cross-check exists.
    """
    out = []
    base = f"/proc/{pid}/task"
    try:
        tids = os.listdir(base)
    except OSError:
        return out
    for tid in tids:
        try:
            with open(f"{base}/{tid}/children") as f:
                out.extend(int(w) for w in f.read().split())
        except (OSError, ValueError):
            continue
    return out


def tree_once(root_pid: int) -> dict:
    """One reading of the whole tree: byte sums, and who held the largest share."""
    seen, stack = set(), [root_pid]
    rss = hwm = pss = 0
    parts = []
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        r, h = sampler.rss_kb(pid), hwm_kb(pid)
        p = sampler.pss_kb(pid)
        rss += r
        hwm += h
        pss += p
        if p:
            parts.append((p, pid))
        stack.extend(children_all(pid))
    top = max(parts) if parts else (0, None)
    return {"rss_kb": rss, "hwm_kb": hwm, "pss_kb": pss,
            "procs": len(seen), "top_pid": top[1], "top_pss_kb": top[0]}


def _proc_label(pid):
    if pid is None:
        return None
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as f:
            parts = f.read().split(b"\0")
        with open(f"/proc/{pid}/comm") as f:
            comm = f.read().strip()
    except OSError:
        return None
    argv = [p.decode("utf-8", "replace") for p in parts if p]
    crate = None
    for i, a in enumerate(argv):
        if a == "--crate-name" and i + 1 < len(argv):
            crate = argv[i + 1]
    return {"comm": comm, "crate": crate,
            "argv_head": " ".join(argv[:3])[:120]}


class TreeSampler(threading.Thread):
    """Samples the tree every `interval_ms`, keeping the curve and three peaks."""

    def __init__(self, root_pid, interval_ms=INTERVAL_MS):
        super().__init__(daemon=True)
        self.root_pid = root_pid
        self.interval = interval_ms / 1000.0
        self.stop = threading.Event()
        self.rows = []
        self.peaks = {"pss": (0, None), "hwm": (0, None), "rss": (0, None)}
        self.single = (0, None, None)
        self.t0 = time.perf_counter_ns()

    def run(self):
        eager_until = self.t0 + 20_000_000
        while not self.stop.is_set():
            t_ms = round((time.perf_counter_ns() - self.t0) / 1e6, 1)
            s = tree_once(self.root_pid)
            self.rows.append((t_ms, s["rss_kb"], s["pss_kb"], s["hwm_kb"]))
            for key, field in (("pss", "pss_kb"), ("hwm", "hwm_kb"), ("rss", "rss_kb")):
                best, snap = self.peaks[key]
                if s[field] > best:
                    self.peaks[key] = (s[field], dict(s, t_ms=t_ms,
                                                      label=_proc_label(s["top_pid"])))
            pid = s["top_pid"]
            if pid is not None and s["top_pss_kb"] > self.single[0]:
                self.single = (s["top_pss_kb"], dict(s, t_ms=t_ms),
                               _proc_label(pid))
            time.sleep(0.001 if time.perf_counter_ns() < eager_until else self.interval)

    def stop_and_collect(self):
        self.stop.set()
        self.join(timeout=10)
        return {
            "peaks": {k: {"kb": v[0], "at": _snapshot(v[1])} for k, v in self.peaks.items()},
            "single_process": {"pid": self.single[1]["top_pid"] if self.single[1] else None,
                               "kb": self.single[0],
                               "label": self.single[2] if len(self.single) > 2 else None},
            "rows": self.rows,
            "samples": len(self.rows),
            "t_end_ms": self.rows[-1][0] if self.rows else 0,
        }


def _snapshot(s):
    if not s:
        return None
    out = {k: s[k] for k in ("t_ms", "rss_kb", "pss_kb", "hwm_kb", "procs", "top_pss_kb")}
    # The label was read while the process was alive; re-reading it afterwards
    # would find nothing and print a peak with no owner.
    out["top"] = s.get("label")
    return out


def write_curve(rows, path):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write("t_ms,rss_kb,pss_kb,vmhwm_sum_kb\n")
        for t, rss, pss, hwm in rows:
            f.write(f"{t},{rss},{pss},{hwm}\n")
    return sha256_file(path)


def read_curve(path):
    """(rows, peaks) re-read from the file the artifact names, for the gate."""
    rows = []
    with open(path) as f:
        next(f)
        for line in f:
            t, rss, pss, hwm = (int(float(x)) for x in line.split(","))
            rows.append((t, rss, pss, hwm))
    if not rows:
        return rows, {}
    peaks = {"pss_kb": max(r[2] for r in rows), "rss_kb": max(r[1] for r in rows),
             "hwm_kb": max(r[3] for r in rows)}
    return rows, peaks


# --------------------------------------------------------------------- rungs


def plan_load(path=PLAN_PATH) -> dict:
    data = read_json(path)
    if not data.get("rungs"):
        raise SystemExit(f"denominator: {path} names no rungs")
    return data


def compiler_env(plan):
    """The one swap point: `RUSTC` (plus the toolchain pin that makes it real)."""
    env = dict(os.environ)
    spec = plan.get("compiler") or {}
    env["RUSTC"] = os.environ.get("RUSTC") or spec.get("default") or "rustc"
    if os.environ.get("RUSTUP_TOOLCHAIN") is None and spec.get("toolchain"):
        env["RUSTUP_TOOLCHAIN"] = spec["toolchain"]
    # RUSTC_WRAPPER is ours alone: an inherited one would either double-wrap or
    # be silently replaced, and either way the per-crate rows would not come from
    # the compiler this artifact names.
    env.pop("RUSTC_WRAPPER", None)
    env.pop("RUSTC_WORKSPACE_WRAPPER", None)
    return env


def compiler_version(env, cwd=ROOT):
    out = {}
    for key, cmd in (("rustc", [env["RUSTC"], "-V"]), ("cargo", ["cargo", "-V"])):
        try:
            r = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=60)
            out[key] = r.stdout.strip() or r.stderr.strip()
        except (OSError, subprocess.SubprocessError) as exc:
            out[key] = f"unavailable: {exc}"
    try:
        r = subprocess.run([env["RUSTC"], "-vV"], cwd=cwd, env=env, capture_output=True,
                           text=True, timeout=60)
        out["host"] = dict(l.split(": ", 1) for l in r.stdout.splitlines() if ": " in l).get("host")
        out["llvm"] = dict(l.split(": ", 1) for l in r.stdout.splitlines() if ": " in l).get("LLVM version")
    except (OSError, subprocess.SubprocessError):
        out["host"] = out["llvm"] = None
    return out


def prepare_checkout(plan, work):
    """Clone the pinned repository at the pinned commit, or reuse the checkout."""
    repo = plan["repo"]
    pin = plan["pin"]
    dest = os.path.join(work, "src", pin["commit"][:12])
    if os.path.isdir(os.path.join(dest, ".git")):
        head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=dest, capture_output=True,
                              text=True).stdout.strip()
        if head == pin["commit"]:
            return dest
        shutil.rmtree(dest)
    os.makedirs(os.path.dirname(dest), exist_ok=True)
    run(["git", "init", "-q", dest])
    run(["git", "-C", dest, "remote", "add", "origin", repo])
    run(["git", "-C", dest, "fetch", "-q", "--depth", "1", "origin", pin["commit"]])
    run(["git", "-C", dest, "checkout", "-q", "FETCH_HEAD"])
    run(["git", "-C", dest, "checkout", "-q", "-B", "denominator", pin["commit"]])
    return dest


def run(cmd, cwd=None, env=None, check=True):
    r = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
    if check and r.returncode != 0:
        raise SystemExit(f"denominator: {' '.join(cmd[:3])} failed: {r.stderr.strip()[:400]}")
    return r


def measure_process(cmd, cwd, env, curve_path, timeout_s, label="build"):
    """Run one build under the tree sampler and return its record.

    fork + execvpe + wait4, so `ru_maxrss` is the kernel's own high-water for
    the widest process in the tree — the field `/usr/bin/time -v` prints. The
    sampler runs alongside from the same instant; one process tree, two
    instruments.
    """
    # Scratch output never lands beside the curves: a curve directory holds
    # evidence, and a run that died mid-build would otherwise leave its pipes
    # there for the next `git add -A`.
    scratch = tempfile.mkdtemp(prefix="denominator-io-")
    out_path, err_path = os.path.join(scratch, "out"), os.path.join(scratch, "err")
    # GNU time's `-v` prints `ru_maxrss` for the whole reaped tree; it is a
    # second instrument on the same run, not an extra build. Where it is absent
    # (this device), the wait4 reading is the same kernel field and the row says
    # so through `crosscheck.basis`.
    timetool = "/usr/bin/time"
    tv_path = os.path.join(scratch, "time.txt")
    use_tv = os.path.exists(timetool)
    spawn = [timetool, "-v", "-o", tv_path] + list(cmd) if use_tv else list(cmd)
    t0 = time.perf_counter()
    pid = os.fork()
    if pid == 0:  # child
        try:
            os.setsid()
            fo = os.open(out_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
            fe = os.open(err_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
            os.dup2(fo, 1)
            os.dup2(fe, 2)
            os.chdir(cwd)
            os.execvpe(spawn[0], spawn, env)
        finally:
            os._exit(127)
    s = TreeSampler(pid)
    s.start()
    timed_out, status, ru = False, None, None
    deadline = t0 + timeout_s
    while True:
        wpid, st, rusage = os.wait4(pid, os.WNOHANG)
        if wpid == pid:
            status, ru = st, rusage
            break
        if time.perf_counter() > deadline:
            timed_out = True
            for sig in (signal.SIGTERM, signal.SIGKILL):
                try:
                    os.killpg(pid, sig)
                except ProcessLookupError:
                    pass
                time.sleep(0.2)
                wpid, st, rusage = os.wait4(pid, os.WNOHANG)
                if wpid == pid:
                    status, ru = st, rusage
                    break
            if status is None:
                _wp, status, ru = os.wait4(pid, 0)
            break
        time.sleep(0.005)
    wall_s = round(time.perf_counter() - t0, 2)
    got = s.stop_and_collect()
    curve_sha = write_curve(got["rows"], curve_path)
    def slurp(path):
        try:
            with open(path, errors="replace") as f:
                return f.read()
        except OSError:
            return ""
    stdout, stderr = slurp(out_path), slurp(err_path)
    exit_code = os.waitstatus_to_exitcode(status)
    tv_maxrss_kb = None
    if use_tv:
        try:
            with open(tv_path, errors="replace") as f:
                for line in f:
                    if "Maximum resident set size" in line:
                        tv_maxrss_kb = int(line.rsplit(":", 1)[1].strip())

        except OSError:
            pass

    shutil.rmtree(scratch, ignore_errors=True)
    rec = {
        "exit": exit_code,
        "timed_out": timed_out,
        "wall_s": wall_s,
        # CPU seconds from the same `wait4` that gives `ru_maxrss`. Wall time on
        # a busy host is an observation, but user+sys time is what the compiler
        # spent and does not move with the load it shared the box with.
        "cpu_s": round(ru.ru_utime + ru.ru_stime, 2),
        "samples": got["samples"],
        "ru_maxrss_kb": ru.ru_maxrss,
        "gnu_time_maxrss_kb": tv_maxrss_kb,

        "curve": {"path": os.path.relpath(curve_path, HERE), "sha256": curve_sha,
                  "interval_ms": INTERVAL_MS, "samples": got["samples"],
                  "t_end_ms": got["t_end_ms"]},
        # Basis A: every live process's own high-water, summed at one instant,
        # maxed over the run. Basis B: tree PSS at 10 ms. Basis C is the kernel's
        # single largest process, which is what wait4/`time -v` reports.
        "peaks": {"sum_vmhwm_kb": got["peaks"]["hwm"]["kb"],
                  "tree_pss_kb": got["peaks"]["pss"]["kb"],
                  "tree_rss_kb": got["peaks"]["rss"]["kb"],
                  "at_pss": got["peaks"]["pss"]["at"],
                  "at_vmhwm": got["peaks"]["hwm"]["at"]},
        "single_process": got["single_process"],
        "stderr_tail": stderr[-2000:] if stderr else "",
        "stdout_tail": stdout[-1000:] if stdout else "",
    }
    return rec


def cargo_metadata(checkout, env, arm, plan):
    r = run(["cargo", "metadata", "--format-version", "1", "--locked"], cwd=checkout, env=env)
    meta = json.loads(r.stdout)
    pkgs = meta.get("packages") or []
    nodes = (meta.get("resolve") or {}).get("nodes") or []
    # A workspace can hold several members; the crate under measurement is the
    # one the plan names, else the member that pulls the most dependencies.
    root_names = set(meta.get("workspace_members") or [])
    members = [p for p in pkgs if p["id"] in root_names]
    wanted = os.path.basename(plan.get("repo") or "").removesuffix(".git")
    root = next((p for p in members if p["name"] == wanted),
                max(members, key=lambda p: len(p.get("dependencies") or []), default=None))
    return {
        "lock_packages": len(pkgs),
        "unique_names": len({p["name"] for p in pkgs}),
        "resolve_nodes": len(nodes),
        "workspace_members": len(root_names),
        "direct_deps": len((root or {}).get("dependencies") or []),
        "members": [p["name"] for p in members],
        "package": (root or {}).get("name"),
        "edition": (root or {}).get("edition"),
    }


def dir_bytes(path):
    total, by_ext = 0, {}
    for dirpath, _dirs, files in os.walk(path):
        for name in files:
            try:
                size = os.path.getsize(os.path.join(dirpath, name))
            except OSError:
                continue
            total += size
            ext = os.path.splitext(name)[1] or "(none)"
            by_ext[ext] = by_ext.get(ext, 0) + size
    return total, by_ext


def crate_rows(log_path, arm):
    """Per-crate rows from the wrapper's log, and the count of cargo's probes.

    `rustc -vV` and `--print cfg` run through the wrapper too; they carry no
    `--crate-name`, compile nothing, and are counted apart so no row claims a
    crate that was never built.
    """
    rows, seen = [], {}
    if not os.path.exists(log_path):
        return rows, {"invocations": 0, "probes": 0}
    invocations = probes = 0
    with open(log_path) as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                rec = json.loads(line)
            except json.JSONDecodeError:
                continue
            if rec.get("probe"):
                probes += 1
                continue
            invocations += 1
            key = rec["crate"]
            cur = seen.get(key)
            row = {"crate": key, "arm": arm, "peak_kb": rec["maxrss_kb"],
                   "wall_ms": rec["wall_ms"], "opt": rec["opt"],
                   "types": rec["types"], "argv_sha": rec["argv_sha"],
                   "calls": 1, "exit": rec["exit"]}
            if cur is None:
                seen[key] = row
            else:
                cur["calls"] += 1
                cur["wall_ms"] = round(cur["wall_ms"] + rec["wall_ms"], 1)
                if rec["maxrss_kb"] > cur["peak_kb"]:
                    cur.update({k: row[k] for k in ("peak_kb", "argv_sha", "opt", "types")})
    rows = sorted(seen.values(), key=lambda r: -r["peak_kb"])
    return rows, {"invocations": invocations, "probes": probes}


def identity_of(rec):
    """The fields that must not move for the numbers to belong to this tree.

    Timing and peak move with the host on every run; what may not move is what
    was compiled, by which compiler, from which bytes. The dictionary is kept
    beside its hash so a mismatch can name the field instead of the hash.
    """
    command = rec.get("command")
    if rec.get("kind") == "fixture" and command:
        # The fixture command is a function of its flags and its generated
        # source, never of where this host put either: argv[0] is whatever
        # `RUSTC` was set to (the version identifies the compiler), and the
        # source and output paths are scratch. Keeping them made two hosts
        # disagree about a fingerprint they share.
        flags, skip = [], False
        for arg in command[1:]:
            if skip:
                skip = False
                continue
            if arg == "-o":
                skip = True
                continue
            if arg.startswith("/") or arg.endswith(".rs") or arg.endswith(".rlib"):
                continue
            flags.append(arg)
        command = [os.path.basename(command[0])] + flags
    keep = {"id": rec.get("id"), "kind": rec.get("kind"), "lines": rec.get("lines"),
            "command": command, "arm": rec.get("arm"),
            "compiler": (rec.get("compiler") or {}).get("rustc")}
    if rec.get("kind") == "fixture":
        keep["source_sha256"] = (rec.get("source") or {}).get("sha256")
    else:
        keep["crate_set_sha256"] = (rec.get("rustc") or {}).get("crate_set_sha256")
        keep["cargo_lock_sha256"] = (rec.get("bytes") or {}).get("cargo_lock_sha256")
    return keep


def fingerprint_of(identity):
    return sha256_bytes(json.dumps(identity, sort_keys=True).encode())


def rung_fixture(rung, plan, work, env, timeout_s, curves, host):
    tier = rung.get("tier")
    lines = int(rung["lines"])
    dest = os.path.join(work, "fixture", f"{rung['id']}")
    if os.path.isdir(dest):
        shutil.rmtree(dest)
    gen = fixture.generate(ROOT, tier, lines=None if tier else lines, dest_dir=dest)
    src = os.path.join(dest, "src", "lib.rs")
    out_dir = os.path.join(work, "out", rung["id"])
    os.makedirs(out_dir, exist_ok=True)
    artifact = os.path.join(out_dir, f"fixture_{rung['id']}.rlib")
    cname = "fixture_" + str(rung["id"]).replace("-", "_")
    argv = [env["RUSTC"], "--edition", "2024", "--crate-name", cname,
            "--crate-type", "lib", src, "-o", artifact]
    rec = measure_process(argv, ROOT, env,
                          os.path.join(curves, f"{host}-{rung['id']}.csv"), timeout_s)
    rec.update({"id": rung["id"], "kind": "fixture", "lines": lines,
                "source": {"sha256": gen["sha256"], "files": gen.get("files"),
                           "lines": gen.get("lines", lines)},
                "command": argv, "cwd": ROOT, "jobs": 1})
    total, by_ext = dir_bytes(out_dir)
    rec["bytes"] = {"total": total, "by_ext": by_ext}
    # One crate, one rustc: its own peak is the kernel's high-water for that
    # process, which is also the build's single-process basis.
    rows = [{"crate": cname, "arm": "fixture",
             "peak_kb": rec["ru_maxrss_kb"], "wall_ms": round(rec["wall_s"] * 1000, 1),
             "opt": None, "types": ["lib"], "argv_sha": sha256_bytes(
                 "\x00".join(argv[1:]).encode())[:16], "calls": 1, "exit": rec["exit"]}]
    rec["rustc"] = {"invocations": 1, "crates": rows,
                    "crate_peak_sum_kb": rec["ru_maxrss_kb"],
                    "crate_set_sha256": sha256_bytes(
                        f"{rows[0]['crate']}:{rows[0]['argv_sha']}".encode())}
    rec["deps"] = {"lock_packages": None, "unique_names": None}
    return rec


def rung_cargo(rung, plan, work, env, timeout_s, checkout, curves, host):
    arm = rung["arm"]
    target = os.path.join(work, "target", f"{rung['id']}")
    if os.path.isdir(target):
        shutil.rmtree(target)
    log = os.path.join(work, "crates", f"{rung['id']}.jsonl")
    os.makedirs(os.path.dirname(log), exist_ok=True)
    if os.path.exists(log):
        os.remove(log)
    penv = dict(env)
    penv["CARGO_INCREMENTAL"] = "0"
    penv["CARGO_TARGET_DIR"] = target
    penv["CARGO_TERM_COLOR"] = "never"
    penv["RUSTC_WRAPPER"] = WRAPPER
    penv["DENOM_CRATE_LOG"] = log
    penv["DENOM_ARM"] = arm
    jobs = str(rung.get("jobs") or plan.get("jobs") or os.cpu_count() or 1)
    penv["CARGO_BUILD_JOBS"] = jobs
    argv = ["cargo", "build", "--locked"]
    if arm == "release":
        argv.append("--release")
    rec = measure_process(argv, checkout, penv,
                          os.path.join(curves, f"{host}-{rung['id']}.csv"), timeout_s)
    rows, counts = crate_rows(log, arm)
    meta = cargo_metadata(checkout, env, arm, plan)
    total, by_ext = dir_bytes(target)
    lock = os.path.join(checkout, "Cargo.lock")
    rec.update({
        "id": rung["id"], "kind": "cargo", "lines": plan["pin"].get("lines"),
        "arm": arm, "command": argv, "cwd": checkout, "jobs": int(jobs),
        "deps": meta,
        "bytes": {"target_total": total,
                  "by_ext": {k: v for k, v in sorted(by_ext.items(), key=lambda kv: -kv[1])[:10]},
                  "cargo_lock_sha256": sha256_file(lock),
                  "cargo_lock_bytes": os.path.getsize(lock)},
        "rustc": {"invocations": counts["invocations"], "probes": counts["probes"],
                  "crates": rows,
                  "crate_peak_sum_kb": sum(r["peak_kb"] for r in rows),
                  "crate_set_sha256": sha256_bytes("\n".join(
                      f"{r['crate']}:{r['argv_sha']}" for r in sorted(
                          rows, key=lambda r: r["crate"])).encode())},
    })
    return rec


def host_block(env):
    info = hostmod.host_info()
    noise = hostmod.noise(0.5)
    mem = info.get("memory") or {}
    total = _kb_field(mem.get("MemTotal") or mem.get("MemTotal:"))
    avail = _kb_field(mem.get("MemAvailable") or mem.get("MemAvailable:"))
    return {
        "label": os.environ.get("DENOM_HOST_LABEL") or ("ci" if os.environ.get("CI") else "device"),
        "hostname": info.get("hostname"), "kernel": info.get("kernel"),
        "cpu": (info.get("cpu") or {}).get("Model name"),
        "threads": info.get("threads"),
        "mem_total_kb": total, "mem_available_kb_at_start": avail,
        "mem_ceiling_kb": (total - RESERVE_KB) if total else None,
        "noise": {"level": noise["level"], "claimable": noise["claimable"],
                  "flags": noise["flags"], "load": noise["load"]},
        "compiler": compiler_version(env),
    }


def _kb_field(value):
    m = re.match(r"(\d+)", value or "")
    return int(m.group(1)) if m else None


# -------------------------------------------------------------------- driver


def cmd_run(args):
    plan = plan_load(args.plan)
    work = args.work or os.path.join(os.environ.get("HOME", "/tmp"), "busty-denominator")
    os.makedirs(work, exist_ok=True)
    env = compiler_env(plan)
    host = host_block(env)
    wanted = None if args.rungs in (None, "", "all") else [r.strip() for r in args.rungs.split(",")]
    rungs = [r for r in plan["rungs"] if wanted is None or r["id"] in wanted]
    if not rungs:
        raise SystemExit("denominator: the rung selection resolved to nothing")
    checkout = None
    if any(r["kind"] == "cargo" for r in rungs):
        checkout = prepare_checkout(plan, work)
        lock = os.path.join(checkout, "Cargo.lock")
        want = plan["pin"]["cargo_lock_sha256"]
        got = sha256_file(lock)
        if got != want:
            raise SystemExit(f"denominator: Cargo.lock sha256 is {got}, plan pins {want}")

    out_path = os.path.abspath(args.out or ARTIFACT)
    # The committed artifact is the page's data. A run must not silently drop
    # the rungs this host already holds: a plan's full selection is fine even
    # when it is a subset of the plan (this device cannot hold 500k), but a
    # narrower one has to say --merge.
    if out_path == os.path.abspath(ARTIFACT) and not args.merge and os.path.exists(out_path):
        existing = {r["id"] for r in (read_json(out_path).get("rungs") or [])
                    if r.get("host") == host["label"]}
        dropped = sorted(existing - {r["id"] for r in rungs})
        if dropped:
            raise SystemExit("refusing to drop committed rungs from the artifact: "
                             f"{', '.join(dropped)}; pass --merge to keep them")
    curves = os.path.join(os.path.dirname(os.path.dirname(out_path)), "curves")
    os.makedirs(curves, exist_ok=True)
    artifact = read_json(args.out) if (args.merge and os.path.exists(args.out)) else None
    held = {(r.get("host"), r["id"]): r for r in (artifact or {}).get("rungs", [])}
    rows = [r for r in (artifact or {}).get("rungs", []) if r.get("host") != host["label"]]
    deadline = time.time() + args.budget_s if args.budget_s else None
    errors, budget_out = [], False
    for rung in rungs:
        if deadline and time.time() > deadline:
            budget_out = True
            errors.append(f"{rung['id']}: budget exhausted before it started")
            continue
        if args.progress:
            print(f"=== {rung['id']} ===", file=sys.stderr, flush=True)
        try:
            if rung["kind"] == "fixture":
                rec = rung_fixture(rung, plan, work, env, rung.get("timeout_s") or 3600,
                                   curves, host["label"])
            else:
                rec = rung_cargo(rung, plan, work, env, rung.get("timeout_s") or 3600,
                                 checkout, curves, host["label"])
        except SystemExit as exc:
            errors.append(str(exc))
            continue
        rec["host"] = host["label"]
        carried(held.get((host["label"], rec["id"])), rec)
        rec["compiler"] = {"rustc": host["compiler"].get("rustc"),
                           "path": env["RUSTC"], "toolchain": env.get("RUSTUP_TOOLCHAIN")}
        rows.append(rec)
        if rec["exit"] != 0:
            errors.append(f"{rung['id']}: exited {rec['exit']}")
        if args.progress:
            p = rec["peaks"]
            print(f"    peak PSS {mib(p['tree_pss_kb'])} MiB, sum VmHWM "
                  f"{mib(p['sum_vmhwm_kb'])} MiB, wall {rec['wall_s']} s",
                  file=sys.stderr, flush=True)

    artifact = artifact or {}
    artifact.update({
        "experiment": "denominator",
        "compiler": {"env": "RUSTC", "path": env["RUSTC"],
                     "toolchain": env.get("RUSTUP_TOOLCHAIN"),
                     "version": host["compiler"].get("rustc"),
                     "cargo": host["compiler"].get("cargo")},
        "pin": plan["pin"],
        "hosts": [h for h in (artifact.get("hosts") or []) if h.get("label") != host["label"]]
                 + [host],
        "rungs": rows,
    })
    artifact.pop("arm_rows", None)
    render_artifact(artifact)
    write_json(args.out or ARTIFACT, artifact)
    payload = {"ok": not errors, "rungs": len(rows), "host": host["label"],
               "budget_exhausted": budget_out,
               "artifact": os.path.relpath(args.out or ARTIFACT, ROOT), "errors": errors}
    emit(payload, args)
    if budget_out:
        return 3
    return 0 if not errors else 2


def write_json(path, data):
    # A bare file name has no directory to make; CI writes `denominator.json`
    # in the workspace root and makedirs("") is an error.
    directory = os.path.dirname(path)
    if directory:
        os.makedirs(directory, exist_ok=True)
    with open(path, "w") as f:
        json.dump(data, f, indent=2, sort_keys=False)
        f.write("\n")


def render_artifact(artifact):
    """Derived fields, so the README never computes anything the gate does not."""
    for rec in artifact["rungs"]:
        p = rec["peaks"]
        lines = rec.get("lines") or 0
        rec["derived"] = {
            "tree_pss_mib": mib(p["tree_pss_kb"]),
            "sum_vmhwm_mib": mib(p["sum_vmhwm_kb"]),
            "tree_rss_mib": mib(p["tree_rss_kb"]),
            "kib_per_line_tree_pss": (round(p["tree_pss_kb"] / lines, 3) if lines else None),
            "kib_per_line_sum_vmhwm": (round(p["sum_vmhwm_kb"] / lines, 3) if lines else None),
            "crate_peak_sum_mib": mib((rec.get("rustc") or {}).get("crate_peak_sum_kb")),
            "crates_compiled": len((rec.get("rustc") or {}).get("crates") or []),
            "crosscheck_delta_pct": crosscheck_delta(rec),
        }
        rec["identity"] = identity_of(rec)
        rec["fingerprint"] = fingerprint_of(rec["identity"])
        rec["crosscheck"] = {
            "wait4_ru_maxrss_kb": rec.get("ru_maxrss_kb"),
            "gnu_time_maxrss_kb": rec.get("gnu_time_maxrss_kb"),
            "sampler_largest_process_kb": (rec.get("single_process") or {}).get("kb"),
            "delta_pct": crosscheck_delta(rec),
            "basis": ("gnu time -v on the same run" if rec.get("gnu_time_maxrss_kb")
                      else "wait4 ru_maxrss in-process (the field GNU time prints)"),
        }
        rec["fits"] = fits(rec, artifact)


def crosscheck_delta(rec):
    """How far the sampler's largest single process is from wait4's ru_maxrss.

    `wait4`'s number is the kernel's own high-water for the widest process in
    the tree (GNU time prints the same field). The sampler never sees a process
    that has already exited, so a small sampler reading is the instrument's
    known blind spot, not a disagreement about the build.
    """
    single = (rec.get("single_process") or {}).get("kb") or 0
    ref = rec.get("ru_maxrss_kb") or 0
    if not single or not ref:
        return None
    return round(100.0 * (ref - single) / ref, 1)


def fits(rec, artifact):
    total = None
    for h in artifact.get("hosts") or []:
        if h.get("label") == rec.get("host"):
            total = h.get("mem_ceiling_kb")
    peak = rec["peaks"]["tree_pss_kb"]
    if not total or not peak:
        return {"verdict": "unknown", "ceiling_kb": total, "headroom_kb": None}
    head = total - peak
    return {"verdict": "fits" if head >= 0 else "does not fit",
            "ceiling_kb": total, "headroom_kb": head,
            "peak_over_ceiling_pct": round(100.0 * peak / total, 1)}


# -------------------------------------------------------------------- render

BLOCKS = ("pin", "ladder", "blueline", "crates", "hostfit")


def _num(v, digits=1, suffix=""):
    if v is None:
        return "—"
    if isinstance(v, float):
        return f"{v:.{digits}f}{suffix}"
    return f"{v}{suffix}"


def _priors(rec):
    """Every earlier reading of this (host, rung), or an em dash when it is the first."""
    prior = rec.get("prior") or []
    if not prior:
        return "—"
    return ", ".join(_num(p.get("tree_pss_mib")) for p in prior)


def _group(rungs, kind, arm=None):
    out = [r for r in rungs if r["kind"] == kind]
    if arm is not None:
        out = [r for r in out if r.get("arm") == arm]
    return sorted(out, key=lambda r: (r.get("lines") or 0))


def slope(rungs, key):
    """Least squares over the synthetic ladder, and each row's residual.

    A projection is not a measurement: the README prints the fit and the
    residual of every rung it was fitted on, and any rung it names without a
    measurement is labelled `extrapolated`.
    """
    pts = [(r["lines"], r["peaks"][key] / 1024.0) for r in rungs if r.get("lines")]
    if len(pts) < 3:
        return None
    xs = [p[0] / 1000.0 for p in pts]
    ys = [p[1] for p in pts]
    n = len(xs)
    mx, my = statistics.fmean(xs), statistics.fmean(ys)
    sxx = sum((x - mx) ** 2 for x in xs)
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    a = sxy / sxx
    b = my - a * mx
    resid = [round(100.0 * (y - (a * x + b)) / y, 1) for x, y in zip(xs, ys)]
    return {"slope_mib_per_kloc": round(a, 2), "intercept_mib": round(b, 1),
            "residual_pct": resid, "points": n,
            "model": "peak_MiB = a * kLOC + b, least squares over the measured rows",
            "max_abs_residual_pct": round(max(abs(x) for x in resid), 1)}


def render_block(name, artifact):
    rungs = artifact["rungs"]
    hosts = {h["label"]: h for h in artifact.get("hosts") or []}
    if name == "pin":
        pin = artifact["pin"]
        lines = [f"| field | value |", "|---|---|",
                 f"| repository | `{pin['repo']}` |",
                 f"| commit | `{pin['commit']}` |",
                 f"| `Cargo.lock` sha256 | `{pin['cargo_lock_sha256']}` |",
                 f"| lines of Rust | {pin.get('lines'):,} |",
                 f"| compiler (`RUSTC`) | `{artifact['compiler']['version']}` |",
                 f"| toolchain pin | `{artifact['compiler'].get('toolchain') or '—'}` |"]
        blueline = next((r for r in rungs if r.get("kind") == "cargo"), None)
        edition = ((blueline or {}).get("deps") or {}).get("edition")
        if edition:
            lines.append(f"| edition | {edition} |")
        for label, h in hosts.items():
            comp = h.get("compiler") or {}
            avail = h.get("mem_available_kb_at_start")
            lines.append(f"| host `{label}` | {h['cpu']} · {h['threads']} threads · "
                         f"{_num(mib(h['mem_total_kb']), 1)} MiB total, "
                         f"{_num(mib(avail), 1)} MiB available at the start · "
                         f"kernel {h['kernel']} · noise {h['noise']['level']} · "
                         f"`{comp.get('rustc') or '—'}` · `{comp.get('cargo') or '—'}` |")
        return "\n".join(lines)
    if name == "ladder":
        rows = _group(rungs, "fixture")
        if not rows:
            return "| rung | lines |\n|---|---:|\n| (none measured) | — |"
        out = ["| rung | host | lines | sum of `VmHWM` (MiB) | tree PSS 10 ms (MiB) | "
               "PSS KiB/line | fitted residual | own peaks, sum over crates (MiB) | "
               "wall (s, unclaimable) | prior readings (MiB) | bytes |",
               "|---|---|---:|---:|---:|---:|---:|---:|---:|---|---:|"]
        # A fit is a property of one series on one host: two hosts on one line
        # would be a slope across machines, so each host gets its own fit and
        # each row its own host's residual.
        fits = {h: slope([r for r in rows if r["host"] == h], "tree_pss_kb")
                for h in {r["host"] for r in rows}}
        resid_of = {}
        for h, fit in fits.items():
            host_rows = [r for r in rows if r["host"] == h]
            for r, res in zip(host_rows, (fit or {}).get("residual_pct") or []):
                resid_of[(r["host"], r["id"])] = res
        for r in rows:
            d = r["derived"]
            res = (f"{resid_of[(r['host'], r['id'])]:+.1f}%"
                   if (r["host"], r["id"]) in resid_of else "—")
            out.append(f"| `{r['id']}` | {r['host']} | {r['lines']:,} | **{_num(d['sum_vmhwm_mib'])}** | "
                       f"{_num(d['tree_pss_mib'])} | {_num(d['kib_per_line_tree_pss'], 2)} | {res} | "
                       f"{_num(d['crate_peak_sum_mib'])} | {_num(r['wall_s'], 1)} | "
                       f"{_priors(r)} | {_num((r['bytes'].get('total') or 0) / 2**20)} MiB |")
        for key, label in (("tree_pss_kb", "tree PSS"), ("sum_vmhwm_kb", "sum VmHWM")):
            for h, hrows in sorted({r["host"]: [x for x in rows if x["host"] == r["host"]]
                                    for r in rows}.items()):
                fit = slope(hrows, key)
                if fit:
                    out.append(f"| **fit {label}, `{h}`** | {h} | | | | "
                               f"{_num(fit['slope_mib_per_kloc'], 2)} MiB/kLOC · b="
                               f"{_num(fit['intercept_mib'])} MiB · max residual "
                               f"{_num(fit['max_abs_residual_pct'], 1)}% over {fit['points']} rows | | | | |")
        return "\n".join(out)
    if name == "blueline":
        rows = _group(rungs, "cargo")
        if not rows:
            return "| arm |\n|---|\n| (none measured) |"
        out = ["| arm | host | sum of `VmHWM` (MiB) | tree PSS 10 ms (MiB) | `wait4` maxrss (MiB) | "
               "`time -v` maxrss (MiB) | sampler's largest process (MiB) | largest process at the peak | "
               "rustc units | crates | wall (s, unclaimable) | prior readings (MiB) |",
               "|---|---|---:|---:|---:|---:|---:|---|---:|---:|---|---|"]
        for r in rows:
            d = r["derived"]
            single = (r.get("single_process") or {}).get("kb")
            top = ((r["peaks"].get("at_pss") or {}).get("top") or {})
            owner = f"`{top.get('comm')}`" if top.get("comm") else "—"
            if top.get("crate"):
                owner += f" (`{top['crate']}`)"
            out.append(f"| `{r['arm']}` | {r['host']} | **{_num(d['sum_vmhwm_mib'])}** | "
                       f"{_num(d['tree_pss_mib'])} | {_num(mib(r.get('ru_maxrss_kb')))} | "
                       f"{_num(mib(r.get('gnu_time_maxrss_kb')))} | {_num(mib(single))} | {owner} | "
                       f"{(r.get('rustc') or {}).get('invocations', 0)} | "
                       f"{d['crates_compiled']} | {_num(r['wall_s'], 1)} | {_priors(r)} |")
        first = rows[0]
        dep = first.get("deps") or {}
        out += ["", f"| dependency figure | value |", "|---|---|",
                f"| packages in `Cargo.lock` | {dep.get('lock_packages')} |",
                f"| unique crate names | {dep.get('unique_names')} |",
                f"| resolve nodes | {dep.get('resolve_nodes')} |",
                f"| direct dependencies of `{dep.get('package')}` | {dep.get('direct_deps')} |",
                f"| workspace members | {', '.join(dep.get('members') or []) or '—'} |",
                f"| `Cargo.lock` sha256 | `{((first.get('bytes') or {}).get('cargo_lock_sha256'))}` |"]
        out += ["", "| artefacts under `target/` | " + " | ".join(
            f"`{r['host']}` {r['arm']} (MiB)" for r in rows) + " |", "|---|" + "---:|" * len(rows)]
        for label, key in (("total bytes", None), ("`.rlib`", ".rlib"),
                           ("`.rmeta`", ".rmeta"), ("`.o`", ".o")):
            cells = []
            for r in rows:
                b = r.get("bytes") or {}
                size = b.get("target_total") if key is None else (b.get("by_ext") or {}).get(key)
                cells.append(_num(((size or 0) / 2**20), 1))
            out.append(f"| {label} | " + " | ".join(cells) + " |")
        return "\n".join(out)
    if name == "crates":
        rows = _group(rungs, "cargo")
        if not rows:
            return "| crate |\n|---|\n| (none measured) |"
        # A column is one host's arm: two boxes' crate peaks are two series.
        arms = sorted({(r["host"], r["arm"]) for r in rows})
        by = {}
        for r in rows:
            for c in (r.get("rustc") or {}).get("crates") or []:
                by.setdefault(c["crate"], {})[(r["host"], r["arm"])] = c
        ranked = sorted(by.items(), key=lambda kv: -max((v.get("peak_kb") or 0) for v in kv[1].values()))
        head = ("| crate | " + " | ".join(f"`{h}` {a} own peak (MiB)" for h, a in arms)
                + " | share of that arm's build peak |")
        sep = "|---|" + "---:|" * len(arms) + "---:|"
        out = [head, sep]
        total = {(r["host"], r["arm"]): r["peaks"]["tree_pss_kb"] for r in rows}
        for crate, per in ranked[:15]:
            cells, shares = [], []
            for h, a in arms:
                kb = (per.get((h, a)) or {}).get("peak_kb")
                cells.append(_num(mib(kb)))
                if kb and total.get((h, a)):
                    shares.append(f"`{h}` {a} {100.0 * kb / total[(h, a)]:.1f}%")
            out.append(f"| `{crate}` | " + " | ".join(cells) + " | " + ", ".join(shares) + " |")
        head15 = {name for name, _ in ranked[:15]}
        out.append("| _other crates_ | " + " | ".join(
            _num(mib(sum(((by[n].get(a) or {}).get("peak_kb") or 0)
                         for n in by if n not in head15)))
            for a in arms) + " | — |")
        return "\n".join(out)
    if name == "hostfit":
        out = ["| rung | host | peak tree PSS (MiB) | host ceiling (MiB) | headroom (MiB) | verdict |",
               "|---|---|---:|---:|---:|---|"]
        for r in sorted(rungs, key=lambda r: (r["host"], r.get("lines") or 0)):
            f = r.get("fits") or {}
            out.append(f"| `{r['id']}` | {r['host']} | {_num(r['derived']['tree_pss_mib'])} | "
                       f"{_num(mib(f.get('ceiling_kb')), 0)} | {_num(mib(f.get('headroom_kb')), 1)} | "
                       f"{f.get('verdict')} |")
        return "\n".join(out)
    raise SystemExit(f"denominator: unknown block {name}")


MARK_OPEN = "<!-- denominator:{name} (rendered from results/denominator.json by scripts/measure.py; re-derived by --check) -->"
MARK_CLOSE = "<!-- /denominator:{name} -->"


def cmd_render(args):
    artifact = read_json(args.artifact or ARTIFACT)
    text = assemble(artifact)
    if args.out:
        with open(args.out, "w") as f:
            f.write(text)
        emit({"ok": True, "wrote": os.path.relpath(args.out, ROOT)}, args)
    else:
        sys.stdout.write(text)
    return 0


def assemble(artifact):
    if not artifact.get("rungs"):
        raise SystemExit("denominator: the artifact has no rungs; refusing to render an empty table")
    if not os.path.exists(README):
        raise SystemExit(f"denominator: no README at {README}")
    with open(README) as f:
        text = f.read()
    for name in BLOCKS:
        body = render_block(name, artifact)
        start = MARK_OPEN.format(name=name)
        end = MARK_CLOSE.format(name=name)
        if start not in text or end not in text:
            raise SystemExit(f"denominator: README has no `{name}` block markers")
        head, rest = text.split(start, 1)
        _old, tail = rest.split(end, 1)
        text = head + start + "\n" + body + "\n" + end + tail
    return text



def carried(previous, new):
    """The readings this (host, rung) already had, kept beside the new one.

    A build peak is a range: how many units cargo overlaps decides it, so two
    readings of one clean build differ. Replacing a row silently would throw
    that away; the page prints the priors instead.
    """
    priors = list((previous or {}).get("prior") or [])
    if previous and previous.get("peaks"):
        priors.append({"tree_pss_mib": previous["derived"]["tree_pss_mib"],
                       "sum_vmhwm_mib": previous["derived"]["sum_vmhwm_mib"],
                       "wall_s": previous.get("wall_s")})
    new["prior"] = priors[-5:]
    return new


def cmd_merge(args):
    """Combine artifacts from two hosts into one, without measuring anything.

    A CI run and a device run are two hosts on the same plan; the page carries
    both so a rung can be read against the memory of the box it ran on. A rung
    present in both keeps the later artifact's row for its own host and the
    other host's row untouched.
    """
    base = read_json(args.artifact) if os.path.exists(args.artifact) else {"rungs": [], "hosts": []}
    add = read_json(args.add)
    if not add.get("rungs"):
        raise SystemExit(f"denominator: {args.add} has no rungs; nothing to merge")
    if base.get("pin") and add.get("pin") and base["pin"] != add["pin"]:
        raise SystemExit("denominator: the two artifacts are pinned to different trees; "
                         "merging them would put two pins under one table")
    labels = {h["label"] for h in add.get("hosts") or []}
    held = {(r.get("host"), r["id"]): r for r in base.get("rungs") or []}
    rungs = [r for r in base.get("rungs") or [] if r.get("host") not in labels]
    for rec in add["rungs"]:
        rungs.append(carried(held.get((rec.get("host"), rec["id"])), rec))
    order = {r["id"]: i for i, r in enumerate(plan_load(args.plan)["rungs"])}
    rungs.sort(key=lambda r: (order.get(r["id"], 99), r.get("host") or ""))
    hosts = [h for h in base.get("hosts") or [] if h.get("label") not in labels] + (add.get("hosts") or [])
    out = dict(base)
    out.update({"experiment": "denominator", "pin": add.get("pin") or base.get("pin"),
                "compiler": add.get("compiler") or base.get("compiler"),
                "hosts": hosts, "rungs": rungs})
    render_artifact(out)
    write_json(args.out or args.artifact, out)
    emit({"ok": True, "rungs": len(rungs), "hosts": [h["label"] for h in hosts],
          "artifact": os.path.relpath(args.out or args.artifact, ROOT)}, args)
    return 0


def cmd_check(args):
    """Re-derive the page and every derived field from the measurement.

    The artifact caches `derived` and `fits` so the renderer cannot invent a
    figure, but a cached field is exactly what a hand edit would touch: this
    recomputes both from `rungs[]` and `hosts[]`, fails when the artifact's
    copies disagree, and renders the page from the recomputed copy. It also
    refuses an artifact that measured no rung, no crate, or an output too small
    to be a compile — a stub `RUSTC` that writes 9 KB and exits 0 is not a
    measurement, and a job that reads it as one is a red result wearing green.
    """
    artifact = read_json(args.artifact or ARTIFACT)
    plan = plan_load(args.plan)
    floors = {r["id"]: int(r.get("min_bytes") or 0) for r in plan["rungs"]}
    problems = []
    if not artifact.get("rungs"):
        problems.append("the artifact has no rungs")
    fresh = json.loads(json.dumps(artifact))
    if fresh.get("rungs"):
        render_artifact(fresh)
        for old, new in zip(artifact["rungs"], fresh["rungs"]):
            for key in ("derived", "fits", "crosscheck", "identity", "fingerprint"):
                if old.get(key) != new.get(key):
                    bad = sorted(k for k in set(old.get(key) or {}) | set(new.get(key) or {})
                                 if (old.get(key) or {}).get(k) != (new.get(key) or {}).get(k))
                    problems.append(f"{old.get('id')}: artifact's `{key}` disagrees with the "
                                    f"measurement on {', '.join(bad) or 'its contents'}")
    for rec in artifact.get("rungs") or []:
        curve_path = os.path.join(HERE, (rec.get("curve") or {}).get("path") or "")
        if not os.path.exists(curve_path):
            problems.append(f"{rec.get('id')}: curve {curve_path} is missing")
            continue
        digest = sha256_file(curve_path)
        if digest != rec["curve"]["sha256"]:
            problems.append(f"{rec.get('id')}: curve sha256 {digest[:12]} != artifact's "
                            f"{rec['curve']['sha256'][:12]}")
        rows, peaks = read_curve(curve_path)
        if not rows:
            problems.append(f"{rec.get('id')}: curve is empty")
        for field in ("tree_pss_kb", "tree_rss_kb", "sum_vmhwm_kb"):
            column = {"tree_pss_kb": "pss_kb", "tree_rss_kb": "rss_kb",
                      "sum_vmhwm_kb": "hwm_kb"}[field]
            if rec["peaks"][field] != peaks.get(column):
                problems.append(f"{rec.get('id')}: artifact says peaks.{field}="
                                f"{rec['peaks'][field]}, the curve's maximum is "
                                f"{peaks.get(column)}")
        if not rec["peaks"]["tree_pss_kb"] or not rec["peaks"]["sum_vmhwm_kb"]:
            problems.append(f"{rec.get('id')}: a peak basis is zero")
        if rec.get("exit") != 0:
            problems.append(f"{rec.get('id')}: exited {rec.get('exit')}")
        crates = (rec.get("rustc") or {}).get("crates") or []
        if not crates:
            problems.append(f"{rec.get('id')}: measured zero crates")
        if int((rec.get("rustc") or {}).get("crate_peak_sum_kb") or 0) <= 0:
            problems.append(f"{rec.get('id')}: every crate peak is zero")
        size = (rec.get("bytes") or {}).get("target_total") or (rec.get("bytes") or {}).get("total")
        floor = floors.get(rec.get("id")) or 0
        if floor and (size or 0) < floor:
            problems.append(f"{rec.get('id')}: wrote {size} bytes, below the {floor}-byte floor "
                            f"for this rung; the compiler produced no real output")
        if not ((rec.get("compiler") or {}).get("rustc") or "").startswith("rustc"):
            problems.append(f"{rec.get('id')}: compiler version "
                            f"{(rec.get('compiler') or {}).get('rustc')!r} is not a rustc build")
    if args.no_readme:
        emit({"ok": not problems, "problems": problems,
              "rungs": len(artifact.get("rungs") or [])}, args)
        return 0 if not problems else 2
    try:
        rendered = assemble(fresh)
    except SystemExit as exc:
        problems.append(str(exc))
        rendered = None
    if rendered is not None:
        with open(args.readme or README) as f:
            on_disk = f.read()
        if rendered != on_disk:
            for name in BLOCKS:
                start = MARK_OPEN.format(name=name)
                a = rendered.split(start, 1)[1].split(MARK_CLOSE.format(name=name), 1)[0]
                b = on_disk.split(start, 1)[1].split(MARK_CLOSE.format(name=name), 1)[0]
                if a != b:
                    problems.append(f"README block `{name}` does not match the artifact")
    emit({"ok": not problems, "problems": problems, "rungs": len(artifact.get("rungs") or [])}, args)
    return 0 if not problems else 2

def cmd_compare(args):
    """Two artifacts: do they describe the same tree, rung by rung?

    Peaks move with the host and are printed, never gated. The fingerprint is
    the gate: a rung whose identity moved is a different measurement, and the
    failure names the field that moved.
    """
    old = read_json(args.artifact)
    new = read_json(args.new)
    problems, rows = [], []
    # A rung id repeats across hosts; the comparison is per (host, rung).
    new_by_id = {(r.get("host"), r["id"]): r for r in new.get("rungs") or []}
    for rec in old.get("rungs") or []:
        other = new_by_id.get((rec.get("host"), rec["id"]))
        if other is None:
            problems.append(f"{rec['id']} on `{rec.get('host')}`: the new artifact never "
                            f"measured this rung")
            continue
        if other.get("exit") != 0:
            problems.append(f"{rec['id']}: the new run exited {other.get('exit')} — that rung did "
                            f"not build, so its peaks are not a reproduction of anything")
        if (other.get("identity") or {}) != (rec.get("identity") or {}):
            for key in sorted(set(rec.get("identity") or {}) | set(other.get("identity") or {})):
                if (rec.get("identity") or {}).get(key) != (other.get("identity") or {}).get(key):
                    problems.append(f"{rec['id']}: identity.{key} moved: "
                                    f"{(rec.get('identity') or {}).get(key)!r} -> "
                                    f"{(other.get('identity') or {}).get(key)!r}")
        rows.append({"rung": rec["id"],
                     "pss_mib_committed": rec["derived"]["tree_pss_mib"],
                     "pss_mib_now": other["derived"]["tree_pss_mib"],
                     "sum_vmhwm_mib_committed": rec["derived"]["sum_vmhwm_mib"],
                     "sum_vmhwm_mib_now": other["derived"]["sum_vmhwm_mib"],
                     "wall_s_committed": rec["wall_s"], "wall_s_now": other["wall_s"]})
    if not rows and not problems:
        problems.append("the committed artifact has no rungs to compare")
    payload = {"ok": not problems, "problems": problems, "rows": rows}
    emit(payload, args)
    return 0 if not problems else 2


def cmd_verify(args):
    """Fingerprint only: no build, no measurement — does the artifact belong here?"""
    artifact = read_json(args.artifact or ARTIFACT)
    plan = plan_load(args.plan)
    env = compiler_env(plan)
    version = compiler_version(env)
    problems = []
    if artifact.get("pin") != plan["pin"]:
        for key in sorted(set(plan["pin"]) | set((artifact.get("pin") or {}))):
            if plan["pin"].get(key) != (artifact.get("pin") or {}).get(key):
                problems.append(f"pin.{key}: plan {plan['pin'].get(key)!r} != artifact "
                                f"{(artifact.get('pin') or {}).get(key)!r}")
    if (artifact.get("compiler") or {}).get("version") != version.get("rustc"):
        problems.append(f"compiler: artifact {(artifact.get('compiler') or {}).get('version')!r} "
                        f"!= host {version.get('rustc')!r}")
    got = {r["id"]: r for r in artifact.get("rungs") or []}
    for rung in plan["rungs"]:
        rec = got.get(rung["id"])
        if rec is None:
            continue
        if rung["kind"] == "cargo" and rec.get("bytes", {}).get("cargo_lock_sha256") != plan["pin"]["cargo_lock_sha256"]:
            problems.append(f"{rung['id']}: Cargo.lock sha256 moved")
        if rec.get("lines") and rung.get("lines") and rec["lines"] != rung["lines"]:
            problems.append(f"{rung['id']}: artifact measured {rec['lines']} lines, plan says {rung['lines']}")
    emit({"ok": not problems, "problems": problems,
          "pinned": bool(artifact.get("pin")), "rungs": len(got)}, args)
    return 0 if not problems else 2


def emit(payload, args):
    if getattr(args, "text", False):
        print(json.dumps(payload, indent=2))
    else:
        print(json.dumps(payload, indent=None if getattr(args, "compact", False) else 2))


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def add(name, fn, help_text):
        p = sub.add_parser(name, help=help_text)
        p.add_argument("--text", action="store_true")
        p.add_argument("--compact", action="store_true")
        p.set_defaults(fn=fn)
        return p

    p = add("run", cmd_run, "measure the selected rungs and write the artifact")
    p.add_argument("--plan", default=PLAN_PATH)
    p.add_argument("--rungs", default="all")
    p.add_argument("--out", default=ARTIFACT)
    p.add_argument("--work")
    p.add_argument("--merge", action="store_true")
    p.add_argument("--budget-s", type=float, default=0)
    p.add_argument("--progress", action="store_true")

    p = add("render", cmd_render, "render the README blocks from the artifact")
    p.add_argument("--artifact", default=ARTIFACT)
    p.add_argument("--out")

    p = add("check", cmd_check, "re-derive every README block and every peak; exit 2 on drift")
    p.add_argument("--artifact", default=ARTIFACT)
    p.add_argument("--readme", default=README)
    p.add_argument("--plan", default=PLAN_PATH)
    p.add_argument("--no-readme", action="store_true",
                   help="gate the artifact and its curves only; for a CI run the committed "
                        "page was not rendered from")

    p = add("merge", cmd_merge, "combine two artifacts (two hosts) into one")
    p.add_argument("--artifact", default=ARTIFACT)
    p.add_argument("--add", required=True)
    p.add_argument("--out")
    p.add_argument("--plan", default=PLAN_PATH)

    p = add("compare", cmd_compare, "two artifacts: fingerprint per rung, peaks side by side")
    p.add_argument("--artifact", default=ARTIFACT)
    p.add_argument("--new", required=True)

    p = add("verify", cmd_verify, "fingerprint check without building anything")
    p.add_argument("--artifact", default=ARTIFACT)
    p.add_argument("--plan", default=PLAN_PATH)

    args = ap.parse_args(argv)
    try:
        return args.fn(args)
    except SystemExit as exc:
        # The house contract: one JSON object, exit 2 on bad input. A bare
        # `SystemExit("message")` exits 1 with the message on stderr and no
        # object at all, which is the one shape a caller cannot parse.
        if isinstance(exc.code, int) and exc.code in (0, None):
            raise
        message = str(exc.code) if not isinstance(exc.code, int) else "failed"
        payload = {"ok": False, "error": message}
        emit(payload, args)
        return 2


if __name__ == "__main__":
    sys.exit(main())
