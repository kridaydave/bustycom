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
import hashlib
import http.client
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
    """Run a child, returning (exit code, stdout). Its code is the tool's code."""
    p = subprocess.run(cmd, capture_output=True, text=True, **kw)
    return p.returncode, p.stdout + (p.stderr or "")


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
        code, head = run(["git", "-C", tree, "rev-parse", "HEAD"])
        code2, dirty = run(["git", "-C", tree, "status", "--porcelain"])
        if code == 0 and code2 == 0 and head.strip() == rev and not dirty.strip():
            return tree
        shutil.rmtree(tree)
    if os.path.isdir(tree):
        shutil.rmtree(tree)
    code, out = run(["git", "clone", "--quiet", "--filter=blob:none", repo, tree])
    if code != 0:
        raise RuntimeError(f"git clone failed: {out.strip()[:300]}")
    code, out = run(["git", "-C", tree, "checkout", "--quiet", rev])
    if code != 0:
        raise RuntimeError(f"git checkout {rev} failed: {out.strip()[:300]}")
    return tree


def unpack(archive, vendor, dest):
    """Extract into a sibling temp directory and rename, so a killed run leaves no
    half-populated crate behind for the next one to trust."""
    tmp = dest + ".part"
    if os.path.isdir(tmp):
        shutil.rmtree(tmp)
    with tarfile.open(archive) as t:
        t.extractall(tmp)
    inner = os.path.join(tmp, os.path.basename(dest))
    if not os.path.exists(os.path.join(inner, "Cargo.toml")):
        raise RuntimeError(f"{os.path.basename(dest)} has no Cargo.toml after extraction")
    if os.path.isdir(dest):
        shutil.rmtree(dest)
    os.replace(inner, dest)
    shutil.rmtree(tmp, ignore_errors=True)


def stage_vendor(crates, work):
    vendor = os.path.join(work, "vendor")
    os.makedirs(vendor, exist_ok=True)
    for name, version in crates:
        d = os.path.join(vendor, f"{name}-{version}")
        if os.path.isdir(d) and os.path.exists(os.path.join(d, "Cargo.toml")):
            continue
        archive = crate_archive(name, version, work)
        try:
            unpack(archive, vendor, d)
        except (tarfile.TarError, EOFError, RuntimeError):
            # a truncated download wedges every later run until someone deletes it
            if archive.startswith(os.path.join(work, "crates")):
                os.remove(archive)
                unpack(crate_archive(name, version, work), vendor, d)
            else:
                raise
    return vendor


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--census", default=CENSUS, help="compiled-crate census artifact")
    ap.add_argument("--work", default="~/.capy/work/std-inventory",
                    help="scratch root for the clone and extracted crates")
    ap.add_argument("--report", default=os.path.join(ROOT, "reports", "std-inventory.md"))
    ap.add_argument("--summary", default=None, help="JSON summary path (default: <work>/summary.json)")
    ap.add_argument("--template", default=os.path.join(HERE, "template.md"))
    ap.add_argument("--check", action="store_true",
                    help="compare with the committed report, write nothing")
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

    # The cfg facts are this host's. Running the census on another triple and
    # quietly evaluating linux/x86_64 predicates against it would be a lie.
    host = prov.get("host_triple", "")
    if host != "x86_64-unknown-linux-gnu":
        print(json.dumps({"error": f"the extractor's cfg facts are {host}-independent only for "
                                   f"x86_64-unknown-linux-gnu; this census is {host}"}))
        return 2

    os.makedirs(work, exist_ok=True)
    try:
        tree = stage_tree(prov["blueline_repo"], prov["blueline_rev"], work)
        vendor = stage_vendor(crates, work)
    except (RuntimeError, OSError, http.client.HTTPException, urllib.error.URLError) as e:
        print(json.dumps({"error": f"staging failed: {e}"}))
        return 2
    if time.time() - started > a.budget_s:
        print(json.dumps({"error": "wall budget ran out while staging"}))
        return 3

    lock = os.path.join(tree, "Cargo.lock")
    want = prov.get("cargo_lock_sha256")
    if not want:
        # the page claims the pin; a census that cannot prove one is not usable
        print(json.dumps({"error": "the census artifact carries no cargo_lock_sha256 to bind to"}))
        return 2
    with open(lock, "rb") as f:
        got = hashlib.sha256(f.read()).hexdigest()
    if got != want:
        print(json.dumps({"error": "the checked-out lockfile is not the census's",
                          "want": want, "got": got}))
        return 2

    counts = os.path.join(work, "counts.json")
    unfiltered = os.path.join(work, "counts-unfiltered.json")
    budget = lambda: str(max(60, a.budget_s - int(time.time() - started)))
    for out, extra in ((counts, []), (unfiltered, ["--no-cfg"])):
        code, text = run([sys.executable, os.path.join(HERE, "extract.py"), "--vendor", vendor,
                          "--tree", tree, "--census", a.census, "--out", out,
                          "--budget-s", budget()] + extra)
        if code != 0:
            # 3 is the scan's wall budget and must stay 3
            sys.stdout.write(text)
            return code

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
