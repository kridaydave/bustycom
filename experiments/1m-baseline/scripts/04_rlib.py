import os, sys, json, time, signal

ROOT = os.path.expanduser("~/busty1m")
RUSTC = os.path.expanduser("~/.cargo/bin/rustc")

def mem_avail_mb():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024
    return -1

def run(cmd, env, logpath):
    pid = os.fork()
    if pid == 0:
        fd = os.open(logpath, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
        os.dup2(fd, 1); os.dup2(fd, 2)
        try:
            os.execvpe(cmd[0], cmd, env)
        except Exception:
            os._exit(127)
    t0 = time.time(); peak, peak_at = 0, 0.0; status = ru = None
    while True:
        wpid, st, r = os.wait4(pid, os.WNOHANG)
        if wpid == pid:
            status, ru = st, r; break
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
        time.sleep(0.02)
    return {"wall_s": round(time.time() - t0, 2), "ru_maxrss_kb": ru.ru_maxrss,
            "sampler_peak_kb": peak, "sampler_peak_at_s": round(peak_at, 2),
            "exit_code": os.waitstatus_to_exitcode(status)}

env = dict(os.environ, RUSTC_BOOTSTRAP="1")
for TIER in ("750000", "1000000"):
    SRC = os.path.join(ROOT, "bench", "fixture", TIER, "src", "lib.rs")
    outdir = os.path.join(ROOT, "out", TIER, "rlib")
    os.makedirs(outdir, exist_ok=True)
    artifact = "fixture-%s.rlib" % TIER
    cmd = [RUSTC, "--edition", "2024", "--crate-name", "fixture_" + TIER,
           "--crate-type", "lib", SRC, "-o", os.path.join(outdir, artifact)]
    before = mem_avail_mb()
    print(">>> " + " ".join(cmd), flush=True)
    res = run(cmd, env, os.path.join(ROOT, "out", TIER, "rlib.stderr"))
    res.update({"arm": "rlib", "cmd": " ".join(cmd), "mem_before_mb": before,
                "mem_after_mb": mem_avail_mb(),
                "artifact_bytes": os.path.getsize(os.path.join(outdir, artifact))})
    print("RESULT " + json.dumps(res), flush=True)
print("DONE", flush=True)
