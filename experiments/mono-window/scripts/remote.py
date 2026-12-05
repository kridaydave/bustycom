#!/usr/bin/env python3
"""Run the tier probe on a Colab session and bring its artifact home.

The 250k and 500k rungs are measured on the free Colab CPU runtime (2 cores,
12,975 MB), which is the host shape `experiments/frontend-1m` measured its map
on — so the window this probe reports is comparable with the map's own. No 1M
crate is built on the device.

The payload is this repository's generator and arm runner, tarred and inlined as
base64, so the session runs the bytes in this checkout rather than whatever it
happened to have. The remote run prints its artifact as one `###ARTIFACT###`
line; the local run writes `cells-tier-<lines>.json` from it.

  ./remote.py --lines 250000 --session cg4 --out ~/mono --arm all
  ./remote.py --lines 1000000 --session cg4 --out ~/mono --arm nongen,tiny

Exit 2 on bad input or when the session returned no artifact, 3 when the remote
run itself failed.
"""

import argparse
import base64
import io
import json
import os
import subprocess
import sys
import tarfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
COLAB = os.path.expanduser("~/.local/bin/colab")
REMOTE = "/root/mono/repo"
INCLUDE = ["fixtures", "harness/__init__.py", "harness/core", "busty",
           "experiments/frontend-1m/scripts/arms.py",
           "experiments/mono-window/scripts"]

PAYLOAD = '''import base64, io, os, shutil, sys, tarfile, json
BLOB = "%(blob)s"
DEST = "%(dest)s"
# A stale copy in the session is how a payload runs yesterday's generator: the
# tree is rebuilt from this checkout every run.
shutil.rmtree(DEST, ignore_errors=True)
os.makedirs(DEST, exist_ok=True)
with tarfile.open(fileobj=io.BytesIO(base64.b64decode(BLOB)), mode="r:gz") as tar:
    tar.extractall(DEST)
sys.path.insert(0, DEST)
os.chdir(DEST)
# The kernel keeps modules alive between payloads; a stale `harness` import is
# how this probe once ran a generator from an earlier checkout.
import importlib
for name in [n for n in list(sys.modules)
             if n == "harness" or n.startswith("harness.")
             or n in ("arms", "tier_probe", "gen_cell")]:
    del sys.modules[name]
importlib.invalidate_caches()
args = %(args)s
import importlib.util
spec = importlib.util.spec_from_file_location(
    "tier_probe", os.path.join(DEST, "experiments/mono-window/scripts/tier_probe.py"))
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
rc = mod.main(args)
path = os.path.join("%(remote_out)s", "cells-tier-%%d.json" %% %(lines)d)
if os.path.exists(path):
    with open(path, "rb") as f:
        print("###ARTIFACT###" + base64.b64encode(f.read()).decode())
print("###EXIT###%%d" %% rc)
'''


def tarball():
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        for rel in INCLUDE:
            path = os.path.join(ROOT, rel)
            if os.path.isdir(path):
                for name in sorted(os.listdir(path)):
                    full = os.path.join(path, name)
                    if os.path.isfile(full) and not name.endswith(".pyc"):
                        tar.add(full, arcname=os.path.join(rel, name))
            elif os.path.isfile(path):
                tar.add(path, arcname=rel)
    return base64.b64encode(buf.getvalue()).decode()


def main(argv=None):
    ap = argparse.ArgumentParser(prog="remote", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--lines", required=True, type=int)
    ap.add_argument("--session", required=True)
    ap.add_argument("--out", required=True, help="local directory for the artifact")
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--arm", default="both",
                    help="comma separated subset of generic,nongen,tiny; 'both' is "
                         "generic+nongen, 'all' is all three")
    ap.add_argument("--note", default="Colab CPU runtime")
    ap.add_argument("--merge", action="store_true",
                    help="merge these arms into the artifact the rung already has")
    ap.add_argument("--timeout", type=float, default=0,
                    help="seconds the CLI waits without output (0 = no limit)")
    args = ap.parse_args(argv)

    remote_out = "/root/mono/out"
    remote_args = ["--lines", str(args.lines), "--out", remote_out,
                   "--reps", str(args.reps),
                   "--rustc", "/root/.cargo/bin/rustc", "--note", args.note]
    if args.arm == "all":
        remote_args += ["--only", "generic,nongen,tiny"]
    elif args.arm != "both":
        remote_args += ["--only", args.arm]
    payload = PAYLOAD % {"blob": tarball(), "dest": REMOTE,
                         "args": json.dumps(remote_args), "lines": args.lines,
                         "remote_out": remote_out}
    work = os.path.join(os.path.expanduser("~"), ".capy", "work", "mono")
    os.makedirs(work, exist_ok=True)
    path = os.path.join(work, "payload_%d_%s.py" % (args.lines, args.arm))
    with open(path, "w") as f:
        f.write(payload)
    print(">>> colab exec -s %s -f %s" % (args.session, path), flush=True)
    p = subprocess.run([COLAB, "exec", "-s", args.session, "-f", path,
                        "--timeout", str(args.timeout)],
                       capture_output=True, text=True)
    art = None
    code = None
    for line in (p.stdout + p.stderr).splitlines():
        if line.startswith("###ARTIFACT###"):
            art = json.loads(base64.b64decode(line[len("###ARTIFACT###"):]))
        elif line.startswith("###EXIT###"):
            code = int(line[len("###EXIT###"):])
    if art is not None and art.get("failed_arms"):
        print(json.dumps({"error": "arms failed on the session: %s" % art["failed_arms"]}))
        return 3
    if art is None:
        print(json.dumps({"error": "no artifact from session %s" % args.session,
                          "exit": code, "tail": (p.stdout + p.stderr)[-2000:]}))
        return 2
    os.makedirs(args.out, exist_ok=True)
    out = os.path.join(args.out, "cells-tier-%d.json" % args.lines)
    # A rung can be measured in two passes (the map already has one arm at 1M),
    # so arms merge into the committed artifact rather than replace it. The
    # fixture identity is checked: two arms of one rung must be the same crate.
    if os.path.exists(out) and args.merge:
        with open(out) as f:
            have = json.load(f)
        if have.get("lines") == art.get("lines"):
            for name, arm in art.get("arms", {}).items():
                if name in have.get("arms", {}):
                    sig = lambda a: (a["fixture"]["sha256"], a["fixture"]["lines"])
                    if sig(have["arms"][name]) != sig(arm):
                        print(json.dumps({"error": "arm %s moved: %s vs %s"
                                          % (name, sig(have["arms"][name]), sig(arm))}))
                        return 2
                have["arms"][name] = arm
            art = have
    with open(out, "w") as f:
        json.dump(art, f, indent=1)
        f.write("\n")
    print(json.dumps({"lines": args.lines, "exit": code, "out": out,
                      "arms": sorted(art.get("arms", {}))}))
    return 0 if code == 0 else 3


if __name__ == "__main__":
    sys.exit(main())
