#!/usr/bin/env python3
"""Run the 1M rung on the free Colab CPU runtime.

1M is never built on the device: the tier alone is 8,570 files and the store
process peaks above what a laptop session should hold. This script tars the
files the measurement needs out of this checkout, base64s the tarball into the
remote program, and starts `measure.py run` **detached** in the remote kernel
with its output on a log file, so a dropped client does not take the measurement
with it. `--poll` reads the log and the artifact afterwards.

    python3 experiments/target-shape/scripts/remote_run.py --session ts1 --detach
    python3 experiments/target-shape/scripts/remote_run.py --session ts1 --poll
    python3 experiments/target-shape/scripts/remote_run.py --session ts1 --fetch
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
COLAB = os.path.expanduser("~/.local/bin/colab")
FILES = (
    "busty",
    "harness",
    "fixtures/tiers.json",
    "scripts/gen_fixture.py",
    "experiments/flat-store/Cargo.toml",
    "experiments/flat-store/src",
    "experiments/flat-store/tests",
    "experiments/flat-bundle/Cargo.toml",
    "experiments/flat-bundle/bundle",
    "experiments/flat-bundle/worker",
    "experiments/target-shape/Cargo.toml",
    "experiments/target-shape/src",
    "experiments/target-shape/scripts",
)
REMOTE = "~/busty-ts"

LAUNCH = r'''
import base64, io, json, os, subprocess, sys, tarfile
REPO = os.path.expanduser("~/busty-ts")
os.makedirs(REPO, exist_ok=True)
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(PAYLOAD)), mode="r:gz") as tar:
    tar.extractall(REPO)
os.chmod(os.path.join(REPO, "busty"), 0o755)
os.makedirs(OUT, exist_ok=True)
env = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"])
if subprocess.run("command -v cargo", shell=True, env=env, capture_output=True).returncode != 0:
    # A fresh runtime image has no toolchain: the crates are dependency-free, so
    # a minimal stable rustup is the whole install.
    subprocess.run('curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rustup.sh && '
                   'sh /tmp/rustup.sh -y --profile minimal --default-toolchain stable --no-modify-path',
                   shell=True, env=env, check=True)
host = {"nproc": subprocess.run("nproc", shell=True, capture_output=True, text=True).stdout.strip(),
        "mem_kb": open("/proc/meminfo").read().split("MemTotal:")[1].split()[0],
        "rustc": subprocess.run("rustc -Vv", shell=True, capture_output=True, text=True,
                                env=env).stdout.splitlines()[0]}
print("HOST " + json.dumps(host), flush=True)
log = open(os.path.join(OUT, "driver.log"), "w")
proc = subprocess.Popen(
    [sys.executable, os.path.join(REPO, "experiments/target-shape/scripts/measure.py"),
     "run", "--tiers", TIERS, "--reps", REPS, "--out", OUT, "--host", LABEL,
     "--budget-s", BUDGET],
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
    with open(log, errors="replace") as handle:
        lines = handle.read().splitlines()
    tail = "\n".join(lines[-8:])
artifact = os.path.join(OUT, "peak.json")
print("ALIVE %s LOG %s" % (alive, tail[-4000:]))
print("ARTIFACT %s" % (os.path.getsize(artifact) if os.path.exists(artifact) else 0))
'''


def tarball() -> bytes:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        for rel in FILES:
            tar.add(os.path.join(ROOT, rel), arcname=rel)
    return buf.getvalue()


def remote(session, program, name):
    path = os.path.join("/tmp", "ts-remote-%s-%s.py" % (session, name))
    with open(path, "w") as handle:
        handle.write(program)
    done = subprocess.run([COLAB, "exec", "-s", session, "-f", path],
                          capture_output=True, text=True)
    return done.returncode, done.stdout, done.stderr


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--session", required=True)
    parser.add_argument("--tiers", default="1m")
    parser.add_argument("--reps", default="2")
    parser.add_argument("--out", default="/root/ts-out")
    parser.add_argument("--label", default="colab-cpu")
    parser.add_argument("--budget", default="7200")
    parser.add_argument("--detach", action="store_true")
    parser.add_argument("--poll", action="store_true")
    parser.add_argument("--fetch", action="store_true")
    args = parser.parse_args()

    if args.detach:
        program = ("PAYLOAD = %r\nOUT = %r\nTIERS = %r\nREPS = %r\nLABEL = %r\nBUDGET = %r\n"
                   % (base64.b64encode(tarball()).decode(), args.out, args.tiers,
                      args.reps, args.label, args.budget)) + LAUNCH
        code, out, err = remote(args.session, program, "launch")
        print(out.strip() or err.strip())
        return code
    if args.poll:
        program = "OUT = %r\n" % args.out + POLL
        code, out, err = remote(args.session, program, "poll")
        print(out.strip() or err.strip())
        return code
    if args.fetch:
        program = ("OUT = %r\nimport base64\n" % args.out
                   + "print('ARTIFACT ' + base64.b64encode(open(OUT + '/peak.json','rb').read()).decode())")
        code, out, err = remote(args.session, program, "fetch")
        line = [l for l in out.splitlines() if l.startswith("ARTIFACT ")]
        if not line:
            print(out.strip() or err.strip())
            return 2
        data = base64.b64decode(line[0].split(" ", 1)[1])
        target = os.path.join(ROOT, "experiments", "target-shape", "results", "peak-1m.json")
        with open(target, "wb") as handle:
            handle.write(data)
        print("wrote %s (%d bytes)" % (target, len(data)))
        return 0
    parser.error("pass --detach, --poll or --fetch")
    return 2


if __name__ == "__main__":
    sys.exit(main())
