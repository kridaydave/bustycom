#!/usr/bin/env python3
"""Measure rustc, cargo, clippy, rustdoc, and rustfmt on one machine."""

import argparse
import csv
import json
import os
import re
import shutil
import signal
import statistics
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RESULTS = ROOT / "results"
TMP = Path("/tmp/rustc-numbers-bench")
RAW = RESULTS / "raw.csv"
FIELDS = [
    "stage", "variant", "rep", "wall_ms", "user_ms", "sys_ms",
    "maxrss_kb", "tree_rss_kb", "out_bytes", "exit", "note",
]


def log(msg):
    print(msg, flush=True)


def base_env(extra=None):
    env = os.environ.copy()
    env.update({
        "LC_ALL": "C",
        "LANG": "C",
        "CARGO_TERM_COLOR": "never",
        "RUST_BACKTRACE": "0",
        "RUSTC_WRAPPER": "",
    })
    if extra:
        env.update({k: str(v) for k, v in extra.items()})
    return env


def run_text(cmd, cwd=ROOT, env=None, timeout=900):
    p = subprocess.run(
        cmd, cwd=str(cwd), env=env or base_env(),
        text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        timeout=timeout,
    )
    return p.returncode, p.stdout


def proc_children(pid):
    path = Path(f"/proc/{pid}/task/{pid}/children")
    try:
        text = path.read_text().strip()
        return [int(x) for x in text.split()] if text else []
    except OSError:
        return []


def proc_rss_kb(pid):
    try:
        text = Path(f"/proc/{pid}/status").read_text()
    except OSError:
        return 0
    m = re.search(r"^VmRSS:\s+(\d+) kB", text, re.MULTILINE)
    return int(m.group(1)) if m else 0


def tree_rss_kb(root_pid):
    total = 0
    seen = set()
    stack = [root_pid]
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        total += proc_rss_kb(pid)
        stack.extend(proc_children(pid))
    return total


def measure(cmd, cwd=ROOT, env=None, timeout=900, monitor_tree=False, note=""):
    """Run one command and return wall, CPU, and RSS numbers."""
    TMP.mkdir(parents=True, exist_ok=True)
    out_path = TMP / f"stdout-{os.getpid()}-{time.time_ns()}"
    err_path = TMP / f"stderr-{os.getpid()}-{time.time_ns()}"
    env = env or base_env()
    start = time.perf_counter_ns()
    pid = os.fork()
    if pid == 0:
        try:
            os.setsid()
            os.chdir(str(cwd))
            fd = os.open(out_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
            os.dup2(fd, 1)
            os.close(fd)
            fd = os.open(err_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
            os.dup2(fd, 2)
            os.close(fd)
            os.execvpe(cmd[0], cmd, env)
        except BaseException as exc:
            try:
                os.write(2, f"exec failed: {exc}\n".encode())
            finally:
                os._exit(127)

    peak_tree = 0
    timed_out = False
    status = 0
    ru = None
    while True:
        wpid, status, ru = os.wait4(pid, os.WNOHANG)
        if wpid == pid:
            break
        if monitor_tree:
            peak_tree = max(peak_tree, tree_rss_kb(pid))
        elapsed = (time.perf_counter_ns() - start) / 1_000_000_000
        if elapsed > timeout:
            timed_out = True
            try:
                os.killpg(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            _, status, ru = os.wait4(pid, 0)
            break
        time.sleep(0.02)
    wall_ms = (time.perf_counter_ns() - start) / 1_000_000

    stdout = out_path.read_text(errors="replace") if out_path.exists() else ""
    stderr = err_path.read_text(errors="replace") if err_path.exists() else ""
    out_path.unlink(missing_ok=True)
    err_path.unlink(missing_ok=True)

    exit_code = os.waitstatus_to_exitcode(status) if ru is not None else None
    cpu_ms = 0.0
    maxrss = 0
    if ru is not None:
        cpu_ms = (ru.ru_utime + ru.ru_stime) * 1000.0
        maxrss = int(ru.ru_maxrss)
    return {
        "wall_ms": wall_ms,
        "user_ms": (ru.ru_utime * 1000.0) if ru else 0.0,
        "sys_ms": (ru.ru_stime * 1000.0) if ru else 0.0,
        "cpu_ms": cpu_ms,
        "maxrss_kb": maxrss,
        "tree_rss_kb": peak_tree,
        "exit": exit_code,
        "stdout": stdout,
        "stderr": stderr,
        "timed_out": timed_out,
        "note": note,
    }


class Recorder:
    def __init__(self):
        self.rows = []

    def start(self):
        RESULTS.mkdir(parents=True, exist_ok=True)
        with RAW.open("w", newline="") as f:
            writer = csv.DictWriter(f, fieldnames=FIELDS)
            writer.writeheader()

    def add(self, stage, variant, rep, result, out_bytes=0, note=""):
        row = {
            "stage": stage,
            "variant": variant,
            "rep": rep,
            "wall_ms": round(result["wall_ms"], 3),
            "user_ms": round(result["user_ms"], 3),
            "sys_ms": round(result["sys_ms"], 3),
            "maxrss_kb": result["maxrss_kb"],
            "tree_rss_kb": result["tree_rss_kb"],
            "out_bytes": out_bytes,
            "exit": result["exit"],
            "note": note or result.get("note", ""),
        }
        self.rows.append(row)
        with RAW.open("a", newline="") as f:
            csv.DictWriter(f, fieldnames=FIELDS).writerow(row)


def rounded_median(values):
    return round(statistics.median(values), 3) if values else 0


def summarize(rows):
    groups = {}
    order = []
    for row in rows:
        key = (row["stage"], row["variant"])
        if key not in groups:
            groups[key] = []
            order.append(key)
        groups[key].append(row)

    summary = []
    for stage, variant in order:
        rs = groups[(stage, variant)]
        walls = [float(r["wall_ms"]) for r in rs]
        cpus = [float(r["user_ms"]) + float(r["sys_ms"]) for r in rs]
        rss = [float(r["maxrss_kb"]) / 1024.0 for r in rs]
        tree = [float(r["tree_rss_kb"]) / 1024.0 for r in rs if r["tree_rss_kb"]]
        sizes = [int(r["out_bytes"]) for r in rs if int(r["out_bytes"]) > 0]
        summary.append({
            "stage": stage,
            "variant": variant,
            "n": len(rs),
            "ok": sum(1 for r in rs if r["exit"] == 0),
            "wall_med_ms": rounded_median(walls),
            "wall_min_ms": round(min(walls), 3) if walls else 0,
            "wall_max_ms": round(max(walls), 3) if walls else 0,
            "cpu_med_ms": rounded_median(cpus),
            "rss_med_mb": rounded_median(rss),
            "rss_max_mb": round(max(rss), 3) if rss else 0,
            "tree_rss_med_mb": rounded_median(tree),
            "out_bytes_med": int(statistics.median(sizes)) if sizes else 0,
        })

    with (RESULTS / "summary.csv").open("w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(summary[0].keys()))
        writer.writeheader()
        writer.writerows(summary)
    return summary


def collect_inventory():
    log("== inventory ==")
    toolchain = {}
    for key, cmd in {
        "rustc": ["rustc", "-vV"],
        "cargo": ["cargo", "-V"],
        "clippy": ["clippy-driver", "--version"],
        "rustdoc": ["rustdoc", "--version"],
        "rustfmt": ["rustfmt", "--version"],
        "uname": ["uname", "-a"],
        "nproc": ["nproc"],
    }.items():
        code, out = run_text(cmd)
        toolchain[key] = out.strip()
        toolchain[key + "_exit"] = code

    sysroot = run_text(["rustc", "--print", "sysroot"])[1].strip()
    rustc_bin = Path(sysroot) / "bin" / "rustc"
    file_sizes = {}
    for label, path in {
        "rustc_bin": rustc_bin,
        "cargo_bin": Path(sysroot).parent / "bin" / "cargo",
        "rustdoc_bin": Path(sysroot) / "bin" / "rustdoc",
        "clippy_driver": Path(sysroot) / "bin" / "clippy-driver",
    }.items():
        try:
            file_sizes[label] = path.stat().st_size
        except OSError:
            file_sizes[label] = None

    def byte_size(path):
        code, out = run_text(["du", "-sb", str(path)])
        return int(out.split()[0]) if code == 0 and out.strip() else None

    def count_lines(cmd):
        code, out = run_text(cmd)
        return len(out.splitlines()) if code == 0 else None

    target_list = count_lines(["rustc", "--print", "target-list"])
    target_cpus = count_lines(["rustc", "--print", "target-cpus"])
    lint_lines = count_lines(["rustc", "-W", "help"])
    nightly_z = count_lines(["rustc", "+nightly", "-Z", "help"])
    codegen_backends = run_text(["rustc", "--print", "codegen-backends"])[1].strip()

    libdir = Path(sysroot) / "lib" / "rustlib" / "x86_64-unknown-linux-gnu" / "lib"
    rlibs = list(libdir.glob("*.rlib")) if libdir.exists() else []
    rlib_bytes = sum(p.stat().st_size for p in rlibs)

    registry = Path.home() / ".cargo" / "registry"
    inventory = {
        "captured_at_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "cwd": str(ROOT),
        "sysroot": sysroot,
        "toolchain": toolchain,
        "sizes_bytes": file_sizes,
        "toolchain_bytes": byte_size(Path(sysroot)),
        "cargo_registry_bytes": byte_size(registry),
        "sysroot_rlib_count": len(rlibs),
        "sysroot_rlib_bytes": rlib_bytes,
        "target_list_count": target_list,
        "target_cpus_count": target_cpus,
        "lint_help_lines": lint_lines,
        "nightly_z_help_lines": nightly_z,
        "codegen_backends": codegen_backends,
        "cpu": {},
        "memory": {},
        "load": {},
        "hostname": os.uname().nodename,
        "kernel": os.uname().release,
        "machine": os.uname().machine,
    }

    lscpu = run_text(["lscpu"])[1]
    for line in lscpu.splitlines():
        if ":" in line:
            k, v = line.split(":", 1)
            if k.strip() in {
                "Model name", "CPU(s)", "Thread(s) per core", "Core(s) per socket",
                "Socket(s)", "CPU max MHz", "CPU min MHz", "L3 cache", "Virtualization",
            }:
                inventory["cpu"][k.strip()] = v.strip()

    for line in Path("/proc/meminfo").read_text().splitlines():
        if line.startswith(("MemTotal:", "MemAvailable:", "SwapTotal:")):
            k, v = line.split(":", 1)
            inventory["memory"][k] = v.strip()

    inventory["load"] = dict(zip(("1min", "5min", "15min"), os.getloadavg()))
    inventory["governor"] = None
    try:
        inventory["governor"] = Path(
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"
        ).read_text().strip()
    except OSError:
        pass

    (RESULTS / "inventory.json").write_text(json.dumps(inventory, indent=2) + "\n")
    with (RESULTS / "inventory.csv").open("w", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["metric", "value"])
        writer.writerow(["rustc", toolchain["rustc"].splitlines()[0]])
        writer.writerow(["cargo", toolchain["cargo"]])
        writer.writerow(["sysroot", sysroot])
        writer.writerow(["toolchain_bytes", inventory["toolchain_bytes"]])
        writer.writerow(["rustc_bin_bytes", file_sizes["rustc_bin"]])
        writer.writerow(["target_list_count", target_list])
        writer.writerow(["target_cpus_count", target_cpus])
        writer.writerow(["lint_help_lines", lint_lines])
        writer.writerow(["nightly_z_help_lines", nightly_z])
        writer.writerow(["sysroot_rlib_count", len(rlibs)])
        writer.writerow(["sysroot_rlib_bytes", rlib_bytes])
        writer.writerow(["cpu", inventory["cpu"].get("Model name", "")])
        writer.writerow(["cores", inventory["cpu"].get("CPU(s)", "")])
        writer.writerow(["governor", inventory["governor"]])

    run_text(["rustc", "--print", "cfg"], timeout=30)[1]
    (RESULTS / "sysroot.txt").write_text(sysroot + "\n")
    (RESULTS / "rustc-cfg.txt").write_text(
        run_text(["rustc", "--print", "cfg"])[1]
    )


def bench_driver_startup(rec):
    log("== driver startup ==")
    variants = {
        "rustc_version": ["rustc", "--version"],
        "rustc_sysroot": ["rustc", "--print", "sysroot"],
        "rustc_cfg": ["rustc", "--print", "cfg"],
        "cargo_version": ["cargo", "--version"],
    }
    reps = 20
    for variant, cmd in variants.items():
        for rep in range(reps):
            res = measure(cmd, timeout=30)
            rec.add("driver_startup", variant, rep, res, len(res["stdout"]))


def bench_hello(rec):
    log("== hello world matrix ==")
    outdir = TMP / "hello"
    shutil.rmtree(outdir, ignore_errors=True)
    outdir.mkdir(parents=True, exist_ok=True)
    src = ROOT / "bench" / "hello" / "main.rs"

    variants = {
        "default": [],
        "opt0": ["-C", "opt-level=0"],
        "opt1": ["-C", "opt-level=1"],
        "opt2": ["-C", "opt-level=2"],
        "opt3": ["-C", "opt-level=3"],
        "opts": ["-C", "opt-level=s"],
        "optz": ["-C", "opt-level=z"],
        "debug1": ["-C", "debuginfo=1"],
        "debug2": ["-C", "debuginfo=2"],
        "debug2_strip": ["-C", "debuginfo=2", "-C", "strip=symbols"],
        "strip_symbols": ["-C", "strip=symbols"],
        "cgu1": ["-C", "codegen-units=1"],
        "cgu16": ["-C", "codegen-units=16"],
        "lto_thin": ["-C", "opt-level=3", "-C", "lto=thin"],
        "lto_fat": ["-C", "opt-level=3", "-C", "lto=fat"],
        "native_o3": ["-C", "opt-level=3", "-C", "target-cpu=native"],
        "panic_abort_o3": ["-C", "opt-level=3", "-C", "panic=abort"],
        "emit_metadata": ["--emit=metadata"],
        "emit_llvm_ir": ["--emit=llvm-ir"],
        "emit_asm": ["--emit=asm"],
        "emit_obj": ["--emit=obj"],
        "emit_dep_info": ["--emit=dep-info"],
    }
    ext = {
        "emit_metadata": ".rmeta",
        "emit_llvm_ir": ".ll",
        "emit_asm": ".s",
        "emit_obj": ".o",
        "emit_dep_info": ".d",
    }
    reps = 7
    for rep in range(reps):
        for variant, flags in variants.items():
            out = outdir / (variant + ext.get(variant, ""))
            out.unlink(missing_ok=True)
            cmd = ["rustc", "--edition", "2024", str(src), "-o", str(out)] + flags
            res = measure(cmd, cwd=ROOT, timeout=120)
            size = out.stat().st_size if out.exists() else 0
            rec.add("hello_compile", variant, rep, res, size)
        log(f"  rep {rep + 1}/{reps}")


def bench_mid(rec):
    log("== medium crate matrix ==")
    outdir = TMP / "mid"
    shutil.rmtree(outdir, ignore_errors=True)
    outdir.mkdir(parents=True, exist_ok=True)
    src = ROOT / "bench" / "mid" / "src" / "lib.rs"

    variants = {
        "default": [],
        "opt1": ["-C", "opt-level=1"],
        "opt2": ["-C", "opt-level=2"],
        "opt3": ["-C", "opt-level=3"],
        "opts": ["-C", "opt-level=s"],
        "optz": ["-C", "opt-level=z"],
        "debug2": ["-C", "debuginfo=2"],
        "cgu1": ["-C", "codegen-units=1"],
        "cgu16": ["-C", "codegen-units=16"],
        "lto_thin": ["-C", "opt-level=3", "-C", "lto=thin"],
        "lto_fat": ["-C", "opt-level=3", "-C", "lto=fat"],
        "native_o3": ["-C", "opt-level=3", "-C", "target-cpu=native"],
        "emit_metadata": ["--emit=metadata"],
        "emit_llvm_ir": ["--emit=llvm-ir"],
        "emit_asm": ["--emit=asm"],
        "emit_obj": ["--emit=obj"],
    }
    ext = {
        "emit_metadata": ".rmeta",
        "emit_llvm_ir": ".ll",
        "emit_asm": ".s",
        "emit_obj": ".o",
    }
    reps = 3
    for rep in range(reps):
        for variant, flags in variants.items():
            out = outdir / (variant + ext.get(variant, ".rlib"))
            out.unlink(missing_ok=True)
            cmd = [
                "rustc", "--edition", "2024", "--crate-name", "rustc_mid",
                "--crate-type", "lib", str(src), "-o", str(out),
            ] + flags
            res = measure(cmd, cwd=ROOT, timeout=300)
            size = out.stat().st_size if out.exists() else 0
            rec.add("mid_compile", variant, rep, res, size)
        log(f"  rep {rep + 1}/{reps}")

    # Nightly is used only for flags that the stable compiler does not expose.
    for variant, threads in (("nightly_threads1", "1"), ("nightly_threads4", "4")):
        for rep in range(2):
            out = outdir / (variant + ".rlib")
            out.unlink(missing_ok=True)
            cmd = [
                "rustc", "+nightly", "--edition", "2024", "--crate-name", "rustc_mid",
                "--crate-type", "lib", str(src), "-o", str(out),
                "-Z", f"threads={threads}",
            ]
            res = measure(cmd, cwd=ROOT, timeout=300)
            size = out.stat().st_size if out.exists() else 0
            rec.add("mid_compile", variant, rep, res, size, note="nightly")


def bench_phases():
    log("== compiler phases ==")
    outdir = TMP / "phases"
    shutil.rmtree(outdir, ignore_errors=True)
    outdir.mkdir(parents=True, exist_ok=True)
    src = ROOT / "bench" / "mid" / "src" / "lib.rs"
    out = outdir / "libmid.rlib"
    cmd = [
        "rustc", "+nightly", "--edition", "2024", "--crate-name", "rustc_mid",
        "--crate-type", "lib", str(src), "-o", str(out),
        "-Z", "time-passes", "-Z", "time-passes-format=json",
    ]
    res = measure(cmd, cwd=ROOT, timeout=300)
    (RESULTS / "phases.stderr.txt").write_text(res["stderr"])
    passes = []
    for line in res["stderr"].splitlines():
        if not line.startswith("time: "):
            continue
        try:
            item = json.loads(line[6:])
        except json.JSONDecodeError:
            continue
        passes.append({
            "pass": item.get("pass"),
            "seconds": item.get("time"),
            "rss_start_mb": round(item.get("rss_start", 0) / 1e6, 3),
            "rss_end_mb": round(item.get("rss_end", 0) / 1e6, 3),
        })
    passes_sorted = sorted(passes, key=lambda p: p["seconds"] or 0, reverse=True)
    (RESULTS / "phases.json").write_text(json.dumps({
        "wall_ms": round(res["wall_ms"], 3),
        "maxrss_mb": round(res["maxrss_kb"] / 1024.0, 3),
        "passes": passes_sorted,
    }, indent=2) + "\n")

    cmd = [
        "rustc", "+nightly", "--edition", "2024", "--crate-type", "lib",
        str(src), "-o", str(outdir / "libmid2.rlib"), "-Z", "print-codegen-stats",
    ]
    cg = measure(cmd, cwd=ROOT, timeout=300)
    (RESULTS / "codegen-stats.txt").write_text(cg["stdout"] + cg["stderr"])

    cmd = [
        "rustc", "+nightly", "--edition", "2024", "--crate-type", "lib",
        str(src), "-o", str(outdir / "libmid3.rlib"), "-Z", "print-type-sizes",
    ]
    ts = measure(cmd, cwd=ROOT, timeout=300)
    (RESULTS / "type-sizes.txt").write_text(ts["stdout"] + ts["stderr"])
    type_lines = [l for l in (ts["stdout"] + ts["stderr"]).splitlines() if l.startswith("print-type-size type:")]
    (RESULTS / "type-sizes-summary.json").write_text(json.dumps({
        "stderr_lines": len((ts["stdout"] + ts["stderr"]).splitlines()),
        "type_lines": len(type_lines),
        "wall_ms": round(ts["wall_ms"], 3),
        "maxrss_mb": round(ts["maxrss_kb"] / 1024.0, 3),
    }, indent=2) + "\n")
    log(f"  {len(passes)} passes, {len(type_lines)} type records")


def bench_runtime(rec):
    log("== generated-code runtime ==")
    outdir = TMP / "runtime"
    shutil.rmtree(outdir, ignore_errors=True)
    outdir.mkdir(parents=True, exist_ok=True)
    src = ROOT / "bench" / "workload" / "main.rs"
    variants = {
        "opt0": ["-C", "opt-level=0"],
        "opt2": ["-C", "opt-level=2"],
        "opt3": ["-C", "opt-level=3"],
        "native_o3": ["-C", "opt-level=3", "-C", "target-cpu=native"],
    }
    binaries = {}
    for variant, flags in variants.items():
        out = outdir / variant
        res = measure(
            ["rustc", "--edition", "2024", str(src), "-o", str(out)] + flags,
            cwd=ROOT, timeout=300,
        )
        binaries[variant] = out
        rec.add("workload_compile", variant, 0, res, out.stat().st_size if out.exists() else 0)

    for variant, binary in binaries.items():
        for rep in range(3):
            res = measure([str(binary)], cwd=ROOT, timeout=120)
            rec.add("workload_runtime", variant, rep, res, 0)
        log(f"  ran {variant}")


def cargo_env(target, extra=None):
    env = base_env(extra)
    env["CARGO_TARGET_DIR"] = str(target)
    env["CARGO_INCREMENTAL"] = "1"
    return env


def cargo_clean(target):
    shutil.rmtree(target, ignore_errors=True)


def bench_cargo(rec):
    log("== cargo workflows ==")
    app = ROOT / "bench" / "app"
    targets = TMP / "cargo-targets"
    shutil.rmtree(targets, ignore_errors=True)
    targets.mkdir(parents=True, exist_ok=True)

    log("  fetching dependencies")
    code, out = run_text(["cargo", "fetch"], cwd=app, timeout=900)
    if code != 0:
        log(out[-2000:])
        raise SystemExit("cargo fetch failed")
    code, tree_out = run_text(["cargo", "tree", "--prefix", "none"], cwd=app, timeout=120)
    (RESULTS / "cargo-tree.txt").write_text(tree_out)
    package_count = len({line.strip() for line in tree_out.splitlines() if line.strip()})

    # Cold workflows: every sample starts with an empty target directory.
    cold = [
        ("cargo_check_cold", ["check"], "check", 2),
        ("cargo_build_cold", ["build"], "build", 3),
        ("cargo_release_cold", ["build", "--release"], "release", 2),
    ]
    for stage, args, name, reps in cold:
        target = targets / name
        for rep in range(reps):
            cargo_clean(target)
            env = cargo_env(target)
            res = measure(["cargo"] + args + ["--jobs", "4"], cwd=app, env=env, timeout=900, monitor_tree=True)
            rec.add(stage, name, rep, res, 0)
        log(f"  {stage}: {reps}")

    # Warm incremental workflows use a target that already has dependencies.
    warm_target = targets / "build"
    for rep in range(5):
        res = measure(["cargo", "build", "--jobs", "4"], cwd=app, env=cargo_env(warm_target), timeout=300, monitor_tree=True)
        rec.add("cargo_build_noop", "debug", rep, res, 0)

    lib = app / "src" / "lib.rs"
    original = lib.read_text()
    try:
        for rep in range(3):
            with lib.open("a") as f:
                f.write(f"\n// incremental touch {time.time_ns()}\n")
            res = measure(["cargo", "build", "--jobs", "4"], cwd=app, env=cargo_env(warm_target), timeout=300, monitor_tree=True)
            rec.add("cargo_build_touch", "debug", rep, res, 0)
    finally:
        lib.write_text(original)

    # Test, doc, and clippy each get a pre-populated target, then a touched source.
    cases = [
        ("cargo_test_compile", ["test", "--no-run"], "test", ["build"]),
        ("cargo_doc", ["doc", "--no-deps"], "doc", ["build"]),
        ("cargo_clippy", ["clippy", "--all-targets"], "clippy", ["check"]),
    ]
    for stage, args, name, prep in cases:
        target = targets / name
        cargo_clean(target)
        pre = measure(["cargo"] + prep + ["--jobs", "4"], cwd=app, env=cargo_env(target), timeout=900, monitor_tree=True)
        if pre["exit"] != 0:
            log(f"  prep failed for {stage}: {pre['stderr'][-1000:]}")
            continue
        try:
            for rep in range(2):
                with lib.open("a") as f:
                    f.write(f"\n// {stage} touch {time.time_ns()}\n")
                res = measure(["cargo"] + args + ["--jobs", "4"], cwd=app, env=cargo_env(target), timeout=600, monitor_tree=True)
                rec.add(stage, name, rep, res, 0)
        finally:
            lib.write_text(original)
        log(f"  {stage}")

    # Run the already-built test binary, rather than measuring compile cost again.
    test_target = targets / "test"
    test_bins = [
        p for p in (test_target / "debug" / "deps").glob("rustc_numbers_app-*")
        if p.is_file() and not p.suffix and os.access(p, os.X_OK)
    ]
    if test_bins:
        test_bin = max(test_bins, key=lambda p: p.stat().st_mtime)
        for rep in range(3):
            res = measure([str(test_bin)], cwd=app, timeout=120)
            rec.add("cargo_test_run", "warm", rep, res, 0)
    else:
        log("  no test binary found; skipping direct test run")

    for rep in range(10):
        res = measure(["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=app, timeout=60)
        rec.add("cargo_metadata", "no_deps", rep, res, len(res["stdout"]))

    for rep in range(5):
        res = measure(["cargo", "fmt", "--check"], cwd=app, timeout=60)
        rec.add("cargo_fmt_check", "app", rep, res, 0)

    # Cargo's HTML timing report has an embedded UNIT_DATA array.
    timings_target = targets / "timings"
    cargo_clean(timings_target)
    res = measure(["cargo", "build", "--timings", "--jobs", "4"], cwd=app, env=cargo_env(timings_target), timeout=900, monitor_tree=True)
    rec.add("cargo_build_timings", "debug", 0, res, 0)
    parse_cargo_timings(timings_target, package_count)

    # Clean up the large temporary target directories.
    shutil.rmtree(targets, ignore_errors=True)


def parse_cargo_timings(target, package_count):
    files = sorted((target / "cargo-timings").glob("cargo-timing-*.html"))
    if not files:
        log("  no cargo timing html found")
        return
    text = files[-1].read_text(errors="replace")
    data = {}
    for name in ("UNIT_DATA", "CONCURRENCY_DATA", "CPU_USAGE"):
        m = re.search(r"const " + name + r" = (\[.*?\]);", text, re.S)
        if m:
            try:
                data[name] = json.loads(m.group(1))
            except json.JSONDecodeError:
                pass
    units = []
    for unit in data.get("UNIT_DATA", []):
        units.append({
            "name": unit.get("name"),
            "version": unit.get("version"),
            "duration_s": unit.get("duration"),
            "start_s": unit.get("start"),
            "sections": unit.get("sections", []),
        })
    units.sort(key=lambda u: u.get("duration_s") or 0, reverse=True)
    total = max((u["start_s"] + u["duration_s"] for u in units), default=0)
    active = [c.get("active", 0) for c in data.get("CONCURRENCY_DATA", [])]
    cpu = [p[1] for p in data.get("CPU_USAGE", []) if isinstance(p, list) and len(p) > 1]
    report = {
        "cargo_build_total_s": round(total, 3) if total else None,
        "units": len(units),
        "package_count_from_tree": package_count,
        "max_active_units": max(active) if active else None,
        "cpu_usage_max_pct": max(cpu) if cpu else None,
        "top_units": units[:20],
    }
    (RESULTS / "cargo-timings.json").write_text(json.dumps(report, indent=2) + "\n")
    with (RESULTS / "cargo-timings.csv").open("w", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["crate", "version", "duration_s", "start_s"])
        for unit in units:
            writer.writerow([unit["name"], unit["version"], unit["duration_s"], unit["start_s"]])
    log(f"  cargo timings: {len(units)} units, {total:.2f}s")


def bench_rustdoc_fmt(rec):
    log("== rustdoc and rustfmt ==")
    outdir = TMP / "docs"
    shutil.rmtree(outdir, ignore_errors=True)
    outdir.mkdir(parents=True, exist_ok=True)
    src = ROOT / "bench" / "mid" / "src" / "lib.rs"
    for rep in range(2):
        res = measure([
            "rustdoc", "--edition", "2024", "--crate-name", "rustc_mid",
            str(src), "-o", str(outdir), "--cap-lints", "allow",
        ], cwd=ROOT, timeout=300)
        size = sum(p.stat().st_size for p in outdir.rglob("*") if p.is_file())
        rec.add("rustdoc", "mid", rep, res, size)

    for rep in range(5):
        res = measure([
            "rustfmt", "--edition", "2024", "--emit", "stdout", str(src),
        ], cwd=ROOT, timeout=120)
        rec.add("rustfmt", "mid", rep, res, len(res["stdout"]))


def bench_errors(rec):
    log("== diagnostics path ==")
    outdir = TMP / "errors"
    shutil.rmtree(outdir, ignore_errors=True)
    outdir.mkdir(parents=True, exist_ok=True)
    src = outdir / "bad.rs"
    src.write_text(
        "struct Point { x: i32, y: i32 }\n"
        "fn main() {\n"
        "    let p = Point { x: 1, y: \"two\" };\n"
        "    let n: u32 = p.x;\n"
        "    println!(\"{}\", p.z);\n"
        "}\n"
    )
    for rep in range(5):
        res = measure([
            "rustc", "--edition", "2024", str(src), "-o", str(outdir / "bad"),
        ], cwd=ROOT, timeout=60)
        errors = len(re.findall(r"^error(?:\[|:)", res["stderr"], re.MULTILINE))
        rec.add("rustc_error", "three_errors", rep, res, len(res["stderr"]), note=f"diagnostics={errors}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--only", default="", help="comma-separated stage subset")
    parser.add_argument("--reps", type=int, default=0, help="reserved")
    args = parser.parse_args()
    only = {s.strip() for s in args.only.split(",") if s.strip()}

    RESULTS.mkdir(parents=True, exist_ok=True)
    TMP.mkdir(parents=True, exist_ok=True)
    rec = Recorder()
    rec.start()
    started = time.time()

    collect_inventory()
    if not only or "startup" in only:
        bench_driver_startup(rec)
    if not only or "hello" in only:
        bench_hello(rec)
    if not only or "mid" in only:
        bench_mid(rec)
    if not only or "phases" in only:
        bench_phases()
    if not only or "runtime" in only:
        bench_runtime(rec)
    if not only or "cargo" in only:
        bench_cargo(rec)
    if not only or "tools" in only:
        bench_rustdoc_fmt(rec)
    if not only or "errors" in only:
        bench_errors(rec)

    summary = summarize(rec.rows)
    meta = {
        "started_unix": started,
        "finished_unix": time.time(),
        "elapsed_s": round(time.time() - started, 3),
        "rows": len(rec.rows),
        "groups": len(summary),
        "load_end": dict(zip(("1min", "5min", "15min"), os.getloadavg())),
    }
    (RESULTS / "run-meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    log(f"wrote {RAW} ({len(rec.rows)} rows), {len(summary)} groups, {meta['elapsed_s']}s")


if __name__ == "__main__":
    main()
