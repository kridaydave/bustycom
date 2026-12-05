#!/usr/bin/env python3
"""Run the repository's codegen-split driver on a remote CPU runtime.

Builds a tarball of the files the driver needs out of this checkout, base64s it
into the remote program, and prints the artifact's `gate` plus the path of the
JSON it wrote. The remote runtime never sees the repository's history or the
network: the tarball is the only input, so the run is exactly this head's code.

    python3 experiments/codegen-1m/scripts/remote_run.py --session cgsplit \
        --tiers 100k,250k,500k --out /root/out
"""

import argparse
import base64
import gzip
import io
import json
import os
import subprocess
import sys
import tarfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
# Exactly what `scripts/codegen_split.py` imports and executes: the CLI, the
# harness core, the driver, the tier definitions.
FILES = ("busty", "harness", "scripts/codegen_split.py", "scripts/gen_fixture.py",
         "fixtures/tiers.json", "AGENTS.md")


def tarball(root: str) -> bytes:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        for rel in FILES:
            path = os.path.join(root, rel)
            tar.add(path, arcname=rel)
    return buf.getvalue()


REMOTE = r'''
import base64, gzip, io, json, os, subprocess, sys, tarfile, time
REPO = os.path.expanduser("~/busty-cg")
os.makedirs(REPO, exist_ok=True)
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(PAYLOAD)), mode="r:gz") as tar:
    tar.extractall(REPO)
os.chmod(os.path.join(REPO, "busty"), 0o755)
env = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"])
print("HOST " + json.dumps({"nproc": subprocess.run("nproc", shell=True, capture_output=True, text=True).stdout.strip(),
      "mem_kb": open("/proc/meminfo").read().split("MemTotal:")[1].split()[0],
      "rustc": subprocess.run("rustc -Vv", shell=True, capture_output=True, text=True, env=env).stdout.splitlines()[0]}), flush=True)
cmd = [sys.executable, os.path.join(REPO, "scripts/codegen_split.py"),
       "--tiers", TIERS, "--out", OUT, "--progress", "--budget-s", BUDGET]
p = subprocess.run(cmd, cwd=REPO, env=env, capture_output=True, text=True)
sys.stderr.write(p.stderr[-4000:])
print("DRIVER_EXIT " + str(p.returncode), flush=True)
print("ARTIFACT " + os.path.join(OUT, "codegen-split.json"), flush=True)
'''


def main(argv=None):
    ap = argparse.ArgumentParser(prog="remote_run", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--session", required=True)
    ap.add_argument("--tiers", default="100k")
    ap.add_argument("--out", default="/root/out")
    ap.add_argument("--budget-s", type=int, default=5400)
    ap.add_argument("--timeout", type=int, default=3600)
    ap.add_argument("--colab", default=os.path.expanduser("~/.local/bin/colab"))
    ap.add_argument("--keep-script", help="write the generated remote program here")
    args = ap.parse_args(argv)

    payload = base64.b64encode(tarball(ROOT)).decode()
    program = (f"PAYLOAD = {payload!r}\nTIERS = {args.tiers!r}\n"
               f"OUT = {args.out!r}\nBUDGET = {str(args.budget_s)!r}\n" + REMOTE)
    if args.keep_script:
        with open(args.keep_script, "w") as f:
            f.write(program)
    path = args.keep_script or "/tmp/busty-remote-run.py"
    if not args.keep_script:
        with open(path, "w") as f:
            f.write(program)
    res = subprocess.run([args.colab, "exec", "-s", args.session, "-f", path,
                          "--timeout", str(args.timeout)],
                         capture_output=True, text=True, timeout=args.timeout + 300)
    sys.stderr.write(res.stderr[-3000:])
    print(res.stdout[-8000:])
    return 0 if res.returncode == 0 else 2


if __name__ == "__main__":
    sys.exit(main())
