#!/usr/bin/env python3
"""Run the composed pipeline's rungs on the free Colab CPU runtime.

The 1M tier is never built on the device: 8,570 files and a bundle with 181k
items are more than a laptop session should hold. This script tars the
measurement's sources, starts ``measure.py run`` detached in the remote kernel
with its output on a log file, and polls or fetches the artifact afterwards.

The remote image ships LLVM 20 (``libLLVM-20.so``) and no headers; ``llvm-20-dev``
is installed there and both binaries are built against ``llvm-sys 201``. Every row
the remote run writes therefore carries ``llvm: 20.x``, distinct from the device's
23.1.3, which is why the artifact's slopes are computed per host and per LLVM name
and never across one.

    python3 experiments/pipeline/scripts/remote_run.py --session pl1 --tiers 250k,1m --detach
    python3 experiments/pipeline/scripts/remote_run.py --session pl1 --poll
    python3 experiments/pipeline/scripts/remote_run.py --session pl1 --fetch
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
    "experiments/target-shape/results",
    "experiments/target-shape/scripts",
    "experiments/codegen-feed/Cargo.toml",
    "experiments/codegen-feed/src",
    "experiments/codegen-feed/results",
    "experiments/pipeline/Cargo.toml",
    "experiments/pipeline/src",
    "experiments/pipeline/scripts",
    "experiments/pipeline/results",
)
REMOTE = "~/busty-pipeline"

LAUNCH = r'''
import base64, io, json, os, subprocess, sys, tarfile
REPO = os.path.expanduser("~/busty-pipeline")
os.makedirs(REPO, exist_ok=True)
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(PAYLOAD)), mode="r:gz") as tar:
    tar.extractall(REPO)
os.chmod(os.path.join(REPO, "busty"), 0o755)
os.makedirs(OUT, exist_ok=True)

def sh(cmd, env=None, check=False):
    return subprocess.run(cmd, shell=True, env=env, check=check,
                          capture_output=True, text=True)

env = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" +
           "/usr/lib/llvm-20/bin:" + os.environ["PATH"])
env["LLVM_SYS_201_PREFIX"] = "/usr/lib/llvm-20"

if sh("command -v rustc", env=env).returncode != 0:
    sh('curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rustup.sh && '
       'sh /tmp/rustup.sh -y --profile minimal --default-toolchain stable --no-modify-path',
       env=env, check=True)
if sh("command -v /usr/lib/llvm-20/bin/llvm-config").returncode != 0:
    sh("apt-get update -qq", env=env, check=True)
    sh("DEBIAN_FRONTEND=noninteractive apt-get install -y -qq llvm-20-dev", env=env, check=True)

# The checkout pins llvm-sys 231; this image has LLVM 20. Keep the code and
# change the binding major, so the artifact says which LLVM built each row.
for rel in ("experiments/pipeline/Cargo.toml", "experiments/codegen-feed/Cargo.toml"):
    path = os.path.join(REPO, rel)
    text = open(path).read().replace(
        'llvm-sys = "231.0.3"',
        'llvm-sys = { version = "201.1.1", features = ["prefer-dynamic"] }')
    assert "201.1.1" in text, "the llvm-sys pin moved; update this swap before running"
    open(path, "w").write(text)
for rel in ("experiments/pipeline/Cargo.lock", "experiments/codegen-feed/Cargo.lock"):
    try:
        os.remove(os.path.join(REPO, rel))
    except OSError:
        pass

host = {"nproc": sh("nproc").stdout.strip(),
        "mem_kb": open("/proc/meminfo").read().split("MemTotal:")[1].split()[0],
        "llvm": sh("/usr/lib/llvm-20/bin/llvm-config --version", env=env).stdout.strip(),
        "rustc": sh("rustc -Vv", env=env).stdout.splitlines()[0]}
print("HOST " + json.dumps(host), flush=True)
log = open(os.path.join(OUT, "driver.log"), "w")
proc = subprocess.Popen(
    [sys.executable, os.path.join(REPO, "experiments/pipeline/scripts/measure.py"),
     "run", "--tiers", TIERS, "--reps", REPS, "--arms", ARMS, "--out", OUT,
     "--host", LABEL, "--budget-s", BUDGET],
    cwd=REPO, env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
open(os.path.join(OUT, "pid"), "w").write(str(proc.pid))
print("PID %d" % proc.pid, flush=True)
'''

POLL = r'''
import os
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
        tail = "\n".join(handle.read().splitlines()[-14:])
artifact = os.path.join(OUT, "pipeline.json")
print("ALIVE %s" % alive)
print("TAIL %s" % tail[-4000:])
print("ARTIFACT %s" % (os.path.getsize(artifact) if os.path.exists(artifact) else 0))
'''


def tarball():
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        for rel in FILES:
            path = os.path.join(ROOT, rel)
            if os.path.exists(path):
                tar.add(path, arcname=rel)
    return buf.getvalue()


def remote(session, program, name):
    path = os.path.join("/tmp", "pl-remote-%s-%s.py" % (session, name))
    with open(path, "w") as handle:
        handle.write(program)
    done = subprocess.run([COLAB, "exec", "-s", session, "-f", path],
                          capture_output=True, text=True)
    return done.returncode, done.stdout, done.stderr


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--session", required=True)
    parser.add_argument("--tiers", default="250k,1m")
    parser.add_argument("--reps", default="1")
    parser.add_argument("--arms", default="join,join-fresh,join-batch,join-module-batch")
    parser.add_argument("--out", default="/root/pl-out")
    parser.add_argument("--label", default="colab-cpu")
    parser.add_argument("--budget", default="7200")
    parser.add_argument("--detach", action="store_true")
    parser.add_argument("--poll", action="store_true")
    parser.add_argument("--fetch", action="store_true")
    args = parser.parse_args()

    if args.detach:
        program = ("PAYLOAD = %r\nOUT = %r\nTIERS = %r\nREPS = %r\nARMS = %r\nLABEL = %r\nBUDGET = %r\n"
                   % (base64.b64encode(tarball()).decode(), args.out, args.tiers,
                      args.reps, args.arms, args.label, args.budget)) + LAUNCH
        code, out, err = remote(args.session, program, "launch")
        print(out.strip() or err.strip())
        return code
    if args.poll:
        program = "OUT = %r\n" % args.out + POLL
        code, out, err = remote(args.session, program, "poll")
        print(out.strip() or err.strip())
        return code
    if args.fetch:
        program = ("OUT = %r\nimport base64, os\n" % args.out
                   + "p = OUT + '/pipeline.json'\n"
                   + "p = p if os.path.exists(p) else OUT + '/pipeline.partial.json'\n"
                   + "print('ARTIFACT ' + base64.b64encode(open(p,'rb').read()).decode())")
        code, out, err = remote(args.session, program, "fetch")
        line = [l for l in out.splitlines() if l.startswith("ARTIFACT ")]
        if not line:
            print(out.strip() or err.strip())
            return 2
        data = base64.b64decode(line[0].split(" ", 1)[1])
        target = os.path.join(ROOT, "experiments", "pipeline", "results", "pipeline-1m.json")
        with open(target, "wb") as handle:
            handle.write(data)
        print("wrote %s (%d bytes)" % (target, len(data)))
        return 0
    parser.error("pass --detach, --poll or --fetch")
    return 2


if __name__ == "__main__":
    sys.exit(main())
