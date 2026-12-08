#!/usr/bin/env python3
"""Re-derive `reports/std-inventory.md` end to end, in one command.

    python3 scripts/std_inventory/inventory.py                 # write the report
    python3 scripts/std_inventory/inventory.py --check         # fail on drift

The object is the pinned tree the compatibility inventory already measures:
`kridaydave/blueline` at the commit recorded in
`experiments/compat-inventory/results/inventory.json`, plus the crates that
census says its host build compiles. This script stages both under `--work`
(outside the repository: a git clone and one extracted directory per crate), runs
`extract.py` over them and `analyze.py` over the result, and writes the report.

Sources come from `~/.cargo/registry/cache` when a crate is already there and from
`static.crates.io` otherwise, so a warm machine needs no downloads. Nothing is
installed and no compiler is invoked: the scan reads text.

Exit codes: 0 the report was written (or matched under --check), 2 on bad input or
an inventory too small to be the tree, 3 on a wall budget that ran out.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tarfile
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
CENSUS = os.path.join(ROOT, "experiments", "compat-inventory", "results", "inventory.json")


def run(cmd, **kw):
    p = subprocess.run(cmd, capture_output=True, text=True, **kw)
    if p.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)} failed: {p.stderr.strip()[:400]}")
    return p.stdout


def crate_archive(name, version, work):
    for base in ("~/.cargo/registry/cache",):
        root = os.path.expanduser(base)
        if not os.path.isdir(root):
            continue
        for entry in os.listdir(root):
            p = os.path.join(root, entry, f"{name}-{version}.crate")
            if os.path.exists(p):
                return p
    dest = os.path.join(work, "crates", f"{name}-{version}.crate")
    if not os.path.exists(dest):
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        url = f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
        with urllib.request.urlopen(url, timeout=60) as r, open(dest, "wb") as f:
            shutil.copyfileobj(r, f)
    return dest


def stage_tree(repo, rev, work):
    tree = os.path.join(work, "tree")
    if os.path.isdir(os.path.join(tree, ".git")):
        head = run(["git", "-C", tree, "rev-parse", "HEAD"]).strip()
        if head == rev:
            return tree
        shutil.rmtree(tree)
    if os.path.isdir(tree):
        shutil.rmtree(tree)
    run(["git", "clone", "--quiet", "--filter=blob:none", repo, tree])
    run(["git", "-C", tree, "checkout", "--quiet", rev])
    return tree


def stage_vendor(crates, work):
    vendor = os.path.join(work, "vendor")
    os.makedirs(vendor, exist_ok=True)
    for name, version in crates:
        d = os.path.join(vendor, f"{name}-{version}")
        if os.path.isdir(d):
            continue
        with tarfile.open(crate_archive(name, version, work)) as t:
            t.extractall(vendor)
    return vendor


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--census", default=CENSUS, help="compiled-crate census artifact")
    ap.add_argument("--work", default="~/.capy/work/std-inventory",
                    help="scratch root for the clone and extracted crates")
    ap.add_argument("--report", default=os.path.join(ROOT, "reports", "std-inventory.md"))
    ap.add_argument("--summary", default=None, help="JSON summary path (default: <work>/summary.json)")
    ap.add_argument("--template", default=os.path.join(HERE, "template.md"))
    ap.add_argument("--check", action="store_true", help="compare with the committed report, write nothing")
    ap.add_argument("--budget-s", type=int, default=1800, help="wall budget (default 1800)")
    a = ap.parse_args()
    started = time.time()
    work = os.path.expanduser(a.work)
    summary = a.summary or os.path.join(work, "summary.json")

    try:
        census = json.load(open(a.census))
        prov = census["provenance"]
        crates = [(c["name"], c["version"]) for c in census["crates"] if c["name"] != "blueline"]
    except (OSError, ValueError, KeyError) as e:
        print(json.dumps({"error": f"census artifact unreadable: {e}"}))
        return 2

    os.makedirs(work, exist_ok=True)
    try:
        tree = stage_tree(prov["blueline_repo"], prov["blueline_rev"], work)
        vendor = stage_vendor(crates, work)
    except (RuntimeError, OSError, urllib.error.URLError) as e:
        print(json.dumps({"error": f"staging failed: {e}"}))
        return 2
    if time.time() - started > a.budget_s:
        print(json.dumps({"error": "wall budget ran out while staging"}))
        return 3

    counts = os.path.join(work, "counts.json")
    unfiltered = os.path.join(work, "counts-unfiltered.json")
    budget = lambda: str(max(60, a.budget_s - int(time.time() - started)))
    try:
        run([sys.executable, os.path.join(HERE, "extract.py"), "--vendor", vendor,
             "--tree", tree, "--census", a.census, "--out", counts, "--budget-s", budget()])
        # the same scan with the cfg pass off: the report prices what it removes
        run([sys.executable, os.path.join(HERE, "extract.py"), "--vendor", vendor,
             "--tree", tree, "--census", a.census, "--out", unfiltered, "--no-cfg",
             "--budget-s", budget()])
    except RuntimeError as e:
        print(json.dumps({"error": str(e)}))
        return 2

    cmd = [sys.executable, os.path.join(HERE, "analyze.py"), "--counts", counts,
           "--unfiltered", unfiltered,
           "--census", a.census, "--lock", os.path.join(tree, "Cargo.lock"),
           "--template", a.template, "--out", summary, "--report", a.report]
    if a.check:
        cmd.append("--check")
    p = subprocess.run(cmd, capture_output=True, text=True)
    sys.stdout.write(p.stdout)
    if p.stderr.strip():
        sys.stderr.write(p.stderr)
    return p.returncode


if __name__ == "__main__":
    sys.exit(main())
