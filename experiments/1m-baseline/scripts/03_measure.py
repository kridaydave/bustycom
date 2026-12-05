import os, sys, json, time, signal

ROOT = os.path.expanduser("~/busty1m")
TIER = os.environ.get("TIER", "750000")
SRC = os.path.join(ROOT, "bench", "fixture", TIER, "src", "lib.rs")
RUSTC = os.path.expanduser("~/.cargo/bin/rustc")
TIMEOUT = float(os.environ.get("ARM_TIMEOUT", "2400"))

def mem_avail_mb():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024
    return -1

ARMS = [
    ("time_passes", ["-Z", "time-passes", "-Z", "time-passes-format=json"], "fixture-%s.tp.rlib" % TIER),
    ("metadata",    ["-Copt-level=0", "--emit=metadata"], "fixture-%s.rmeta" % TIER),
    ("obj",         ["-Copt-level=0", "--emit=obj"],      "fixture-%s.o" % TIER),
]

def run(cmd, env, logpath):
    pid = os.fork()
    if pid == 0:
        fd = os.open(logpath, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
        os.dup2(fd, 1); os.dup2(fd, 2)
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
        if not killed and time.time() - t0 > TIMEOUT:
            os.kill(pid, signal.SIGKILL); killed = True
        time.sleep(0.02)
    return {"wall_s": round(time.time() - t0, 2),
            "ru_maxrss_kb": ru.ru_maxrss,
            "ru_utime_s": round(ru.ru_utime, 2), "ru_stime_s": round(ru.ru_stime, 2),
            "sampler_peak_kb": peak, "sampler_peak_at_s": round(peak_at, 2),
            "exit_code": (os.waitstatus_to_exitcode(status) if status is not None else None),
            "timed_out": killed}

env = dict(os.environ, RUSTC_BOOTSTRAP="1")
print(json.dumps({"src": SRC, "src_bytes": os.path.getsize(SRC), "mem_available_mb": mem_avail_mb(),
                  "rustc": os.popen(RUSTC + " -Vv").read().strip().replace("\n", " | ")}), flush=True)
for arm, extra, artifact in ARMS:
    outdir = os.path.join(ROOT, "out", TIER, arm)
    os.makedirs(outdir, exist_ok=True)
    cmd = [RUSTC, "--edition", "2024", "--crate-name", "fixture_" + TIER,
           "--crate-type", "lib", SRC, "-o", os.path.join(outdir, artifact)] + extra
    logpath = os.path.join(ROOT, "out", TIER, arm + ".stderr")
    before = mem_avail_mb()
    print(">>> " + " ".join(cmd), flush=True)
    res = run(cmd, env, logpath)
    res.update({"arm": arm, "cmd": " ".join(cmd), "mem_before_mb": before,
                "mem_after_mb": mem_avail_mb(),
                "artifact_bytes": (os.path.getsize(os.path.join(outdir, artifact))
                                   if os.path.exists(os.path.join(outdir, artifact)) else 0),
                "log_bytes": os.path.getsize(logpath)})
    print("RESULT " + json.dumps(res), flush=True)
    with open(logpath, "rb") as f:
        f.seek(max(0, os.path.getsize(logpath) - 600))
        tail = f.read().decode("utf-8", "replace")
    print("TAIL " + tail.replace("\n", " \\n ")[-600:], flush=True)
print("DONE", flush=True)
