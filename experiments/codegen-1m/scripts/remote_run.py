#!/usr/bin/env python3
"""Run the repository's codegen-split driver on a remote CPU runtime.

Builds a tarball of the files the driver needs out of this checkout, base64s it
into the remote program, and starts the driver **detached** in the remote kernel
with its output on a log file. The client can die (a 30-minute shell cap, a dropped
connection) without taking the measurement with it: `--poll` reads the log and the
artifact afterwards.

    python3 experiments/codegen-1m/scripts/remote_run.py --session cg2 \
        --tiers 1m --out /root/out-b --detach
    python3 experiments/codegen-1m/scripts/remote_run.py --session cg2 \
        --out /root/out-b --poll
"""

import argparse
import base64
import io
import json
import os
import subprocess
import sys
import tarfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
FILES = ("busty", "harness", "scripts/codegen_split.py", "scripts/gen_fixture.py",
         "fixtures/tiers.json", "AGENTS.md")


def tarball(root: str) -> bytes:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        for rel in FILES:
            tar.add(os.path.join(root, rel), arcname=rel)
    return buf.getvalue()


LAUNCH = r'''
import base64, io, json, os, subprocess, sys, tarfile
REPO = os.path.expanduser("~/busty-cg")
os.makedirs(REPO, exist_ok=True)
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(PAYLOAD)), mode="r:gz") as tar:
    tar.extractall(REPO)
os.chmod(os.path.join(REPO, "busty"), 0o755)
os.makedirs(OUT, exist_ok=True)
env = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"])
host = {"nproc": subprocess.run("nproc", shell=True, capture_output=True, text=True).stdout.strip(),
        "mem_kb": open("/proc/meminfo").read().split("MemTotal:")[1].split()[0],
        "rustc": subprocess.run("rustc -Vv", shell=True, capture_output=True, text=True,
                                env=env).stdout.splitlines()[0]}
print("HOST " + json.dumps(host), flush=True)
log = open(os.path.join(OUT, "driver.log"), "w")
proc = subprocess.Popen(
    [sys.executable, os.path.join(REPO, "scripts/codegen_split.py"),
     "--tiers", TIERS, "--out", OUT, "--progress", "--budget-s", BUDGET,
     *(["--arms", ARMS] if ARMS else [])],
    cwd=REPO, env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
open(os.path.join(OUT, "pid"), "w").write(str(proc.pid))
print("PID %d" % proc.pid, flush=True)
'''

POLL = r'''
import json, os, subprocess
pid = None
try:
    pid = int(open(os.path.join(OUT, "pid")).read().strip())
except (OSError, ValueError):
    pass
alive = False
if pid:
    try:
        os.kill(pid, 0)
        alive = True
    except OSError:
        alive = False
log = os.path.join(OUT, "driver.log")
tail = ""
if os.path.exists(log):
    with open(log, errors="replace") as f:
        tail = f.read()[-1800:]
print("ALIVE " + str(alive), flush=True)
print("LOG_TAIL\n" + tail, flush=True)
path = os.path.join(OUT, "codegen-split.json")
if os.path.exists(path):
    d = json.load(open(path))
    print("GATE " + json.dumps(d.get("gate")), flush=True)
    for tier, parts in (d.get("tiers") or {}).items():
        s = parts.get("split") or {}
        print("RUNG %-4s lines %-8s peak %-8s front %-8s ir %-8s" % (
            tier, parts.get("lines"), s.get("process_peak_mb"),
            s.get("frontend_at_codegen_start_mb"), s.get("ir_build_increment_mb")), flush=True)
else:
    print("ARTIFACT missing", flush=True)
'''


def exec_remote(colab: str, session: str, program: str, timeout: int = 600) -> int:
    path = "/tmp/busty-remote-%d.py" % os.getpid()
    with open(path, "w") as f:
        f.write(program)
    res = subprocess.run([colab, "exec", "-s", session, "-f", path, "--timeout", str(timeout)],
                         capture_output=True, text=True, timeout=timeout + 120)
    sys.stderr.write(res.stderr[-1500:])
    print(res.stdout[-6000:])
    return res.returncode


def main(argv=None):
    ap = argparse.ArgumentParser(prog="remote_run", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--session", required=True)
    ap.add_argument("--tiers")
    ap.add_argument("--arms")
    ap.add_argument("--out", default="/root/out")
    ap.add_argument("--budget-s", type=int, default=9000)
    ap.add_argument("--timeout", type=int, default=900)
    ap.add_argument("--poll", action="store_true")
    ap.add_argument("--colab", default=os.path.expanduser("~/.local/bin/colab"))
    args = ap.parse_args(argv)
    if args.poll:
        return exec_remote(args.colab, args.session,
                           f"OUT = {args.out!r}\n" + POLL, args.timeout)
    if not args.tiers:
        ap.error("--tiers is required unless --poll")
    payload = base64.b64encode(tarball(ROOT)).decode()
    program = (f"PAYLOAD = {payload!r}\nTIERS = {args.tiers!r}\n"
               f"ARMS = {(args.arms or '')!r}\n"
               f"OUT = {args.out!r}\nBUDGET = {str(args.budget_s)!r}\n" + LAUNCH)
    return exec_remote(args.colab, args.session, program, args.timeout)


if __name__ == "__main__":
    sys.exit(main())
