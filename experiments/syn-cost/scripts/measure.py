#!/usr/bin/env python3
"""Measure what syn costs the parse phase, and write the artifact.

Two arms over one tree:

- **stream** parses each file, drops its AST, and keeps the running peak of live
  allocation. This is the design's arm: the parse phase holds one file.
- **hold** keeps every parsed `syn::File` until the tree is consumed. This is the
  arm the design rejects, and it is what prices a crate-wide parse.

Both arms read the same files in the same order and report the *occupied* bytes
(the probe's own counting allocator, so the number is the AST and its containers,
not the process's page cache) beside `VmHWM`. A counting allocator omits
allocator headers and size-class rounding, so every occupied figure is a lower
bound; `VmHWM` includes the probe's own image.

  ./scripts/measure.py --tiers 100k,500k --real regex-automata-0.4.19
  ./scripts/measure.py render            # rewrite the README block only

One JSON object on stdout; exit 2 on bad input, 4 when a gate fails.
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
EXPERIMENT = os.path.dirname(HERE)
ROOT = os.path.dirname(os.path.dirname(EXPERIMENT))
sys.path.insert(0, HERE)
import render  # noqa: E402

BEGIN = "<!-- syn-cost:claims"
END = "<!-- /syn-cost:claims -->"
TARGET_MB = 150.0


def run(cmd, **kw):
    return subprocess.run(cmd, check=True, capture_output=True, text=True, **kw)


def registry_root():
    base = os.path.expanduser("~/.cargo/registry/src")
    for entry in sorted(os.listdir(base)):
        path = os.path.join(base, entry)
        if os.path.isdir(path):
            return path
    return None


def generate(tier, out):
    data = run([os.path.join(ROOT, "scripts", "gen_fixture.py"), "--tier", tier, "--out", out])
    return json.loads(data.stdout)


def source_bytes(root):
    total = 0
    files = 0
    for base, _, names in os.walk(root):
        for n in names:
            if n.endswith(".rs"):
                total += os.path.getsize(os.path.join(base, n))
                files += 1
    return total, files


def arm(binary, root, mode):
    out = run([binary, "parse", root] + (["--hold"] if mode == "hold" else []))
    rows = [json.loads(line) for line in out.stdout.splitlines() if line.strip()]
    parsed = [r for r in rows if r["kind"] == "parse"][0]
    parsed.pop("root", None)
    return parsed


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--tiers", default="100k,500k")
    ap.add_argument("--real", default="regex-automata-0.4.19",
                    help="a crate in the local cargo cache, priced per file")
    ap.add_argument("--out", default=os.path.join(EXPERIMENT, "results"))
    ap.add_argument("--render", action="store_true", help="rewrite the README block")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    artifact_path = os.path.join(args.out, "syn-cost.json")
    if args.render:
        artifact = json.load(open(artifact_path))
        write_block(artifact)
        print(json.dumps({"ok": True, "rendered": artifact_path}))
        return 0

    subprocess.run(["cargo", "build", "--release", "--offline",
                    "--manifest-path", os.path.join(EXPERIMENT, "Cargo.toml")], check=True)
    binary = os.path.join(EXPERIMENT, "target", "release", "syn-cost")

    sizes = [json.loads(line) for line in
             run([binary, "sizes"]).stdout.splitlines() if line.strip()]

    rows = []
    fixtures = {}
    work = tempfile.mkdtemp(prefix="syn-cost-")
    try:
        for tier in [t for t in args.tiers.split(",") if t]:
            out = os.path.join(work, tier)
            fixture = generate(tier, out)
            src, nfiles = source_bytes(out)
            fixtures[tier] = {
                "lines": int(fixture["lines"]),
                "files": nfiles,
                "source_bytes": src,
                "sha256": fixture["sha256"],
            }
            for mode in ("stream", "hold"):
                row = arm(binary, out, mode)
                row["arm"] = mode
                row["tier"] = tier
                row["lines"] = fixtures[tier]["lines"]
                row["source_bytes"] = fixtures[tier]["source_bytes"]
                rows.append(row)
            shutil.rmtree(out, ignore_errors=True)
    finally:
        shutil.rmtree(work, ignore_errors=True)

    real = {"crate": args.real, "peak_live_bytes": 0, "worst": [], "files": 0,
            "source_bytes": 0, "items": 0}
    reg = registry_root()
    real_dir = os.path.join(reg, args.real) if reg else None
    if real_dir and os.path.isdir(real_dir):
        parsed = arm(binary, real_dir, "stream")
        top = [json.loads(line) for line in
               run([binary, "parse", real_dir]).stdout.splitlines() if line.strip()]
        real = {
            "crate": os.path.basename(real_dir.rstrip("/")),
            "files": parsed["files"],
            "source_bytes": parsed["source_bytes"],
            "items": parsed["items"],
            "peak_live_bytes": parsed["peak_live_bytes"],
            "worst": [r for r in top if r["kind"] == "worst"][:3],
        }

    artifact = {
        "experiment": "syn-cost",
        "syn": "2.0.119",
        "proc_macro2": "1.0.107",
        "target_mb": TARGET_MB,
        "instrument": {
            "occupied": "a counting global allocator: bytes returned by alloc minus bytes returned "
                        "to dealloc, sampled after each file and peaked over the run; a lower bound "
                        "(no allocator headers, no size-class rounding)",
            "peak": "VmHWM from /proc/self/status at exit, KiB, MiB = KiB / 1024",
            "host": subprocess.run(["uname", "-n"], capture_output=True, text=True).stdout.strip(),
        },
        "fixtures": fixtures,
        "rows": rows,
        "sizes": sizes,
        "real": real,
    }
    artifact["verdict"] = render.verdict(artifact)
    os.makedirs(args.out, exist_ok=True)
    with open(artifact_path, "w") as f:
        json.dump(artifact, f, indent=1, sort_keys=False)
        f.write("\n")
    write_block(artifact)

    ok = artifact["verdict"]["ok"]
    payload = {"ok": ok, "artifact": artifact_path, "problems": artifact["verdict"]["problems"],
               "rows": [{k: r[k] for k in ("arm", "tier", "lines", "items", "peak_live_bytes")}
                        for r in rows]}
    if args.text:
        print(open(os.path.join(EXPERIMENT, "README.md")).read().split(BEGIN)[1].split(END)[0])
    print(json.dumps(payload))
    return 0 if ok else 4


def write_block(artifact):
    readme = os.path.join(EXPERIMENT, "README.md")
    text = open(readme).read()
    start = text.index("\n", text.index(BEGIN)) + 1
    end = text.index(END)
    open(readme, "w").write(text[:start] + render.block(artifact) + text[end:])


if __name__ == "__main__":
    sys.exit(main())
