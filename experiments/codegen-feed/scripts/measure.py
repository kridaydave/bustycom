#!/usr/bin/env python3
"""Measure the per-item LLVM feed against the one-module batch control.

Every arm is its own process. The binary reports its own ``VmHWM`` (the process
high-water, which resets at ``exec``), and this driver also records ``ru_maxrss``
from ``wait4`` beside it — the kernel's exact per-process peak, which survives
``exec`` and therefore carries the driver image's mark; the two are printed on
different rows and never mixed.

Arms per rung, one at a time:

  floor0   an LLVM context and a target machine, no module: the process floor
  floor1   one trivial module through verify + optimize + emit: the constant a
           feed pays once
  feed     one bundle item at a time: read, decode, build, verify, optimize,
           emit one object, dispose the module, next
  batch    every item's functions in one module, then one verify/optimize/emit

The claim under test: the feed's peak is constant in item count while the batch
arm's grows with it. Both arms consume the same rows — their ``row_fold`` and
``function_hash`` must agree or the rung fails — and every row is a property of
this prototype at the rung it names.

One JSON object on stdout, also written to ``<out>/feed.json``. Exit 0 when
every row was measured and every check passed, 2 when a row is missing or a
check failed, 3 when the wall budget ran out.

  ./scripts/measure.py run --tiers 100k,250k --reps 2 --out results
  ./scripts/measure.py verify --artifact results/feed.json --tiers 100k,250k
  ./scripts/measure.py render --artifact results/feed.json --text
"""

import argparse
import hashlib
import json
import os
import statistics
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
sys.path.insert(0, ROOT)

from harness.core import exec as ex  # noqa: E402
from harness.core import fixture  # noqa: E402

FEED_CRATE = os.path.join(ROOT, "experiments", "codegen-feed")
FEED_BIN = os.path.join(FEED_CRATE, "target", "release", "codegen-feed")
SHAPE_CRATE = os.path.join(ROOT, "experiments", "target-shape")
SHAPE_BIN = os.path.join(SHAPE_CRATE, "target", "release", "target-shape")
MIB = float(2 ** 20)
MIN_SOURCE_BYTES = 1000
ARMS = ("floor0", "floor1", "feed", "feedfresh", "batch")


def trim():
    """Return the fixture's text to the OS before the next fork."""
    import ctypes
    import gc
    gc.collect()
    try:
        libc = ctypes.CDLL("libc.so.6")
        libc.malloc_trim(0)
    except OSError:
        pass


def tree_digest(root):
    h = hashlib.sha256()
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames.sort()
        for name in sorted(filenames):
            path = os.path.join(dirpath, name)
            rel = os.path.relpath(path, root).encode()
            h.update(len(rel).to_bytes(4, "little"))
            h.update(rel)
            with open(path, "rb") as f:
                for chunk in iter(lambda: f.read(1 << 20), b""):
                    h.update(chunk)
    return h.hexdigest()


def file_sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def build():
    env = dict(os.environ)
    if not any(k.startswith("LLVM_SYS_") and k.endswith("_PREFIX") for k in env):
        env["LLVM_SYS_231_PREFIX"] = "/usr"
    for crate in (SHAPE_CRATE, FEED_CRATE):
        rec = ex.run(["cargo", "build", "--release", "--offline"], cwd=crate,
                     env=env, timeout=1800, capture_head=1 << 20)
        if rec.get("exit") != 0:
            # Offline needs every crate already vendored; a fresh runtime does
            # not have them. One online retry, and its cost is printed.
            online = ex.run(["cargo", "build", "--release"], cwd=crate, env=env,
                            timeout=1800, capture_head=1 << 20)
            if online.get("exit") == 0:
                rec = online
            else:
                raise SystemExit(json.dumps({
                    "error": "build failed in %s" % crate,
                    "exit": online.get("exit"),
                    "stdout": (online.get("stdout_head") or "")[-3000:],
                    "stderr": (online.get("stderr_head") or "")[-3000:],
                }))


def tier_lines(name):
    known = {t["name"]: int(t["lines"]) for t in fixture.definitions(ROOT)["tiers"]}
    if name in known:
        return name, known[name]
    try:
        return str(name), int(name.rstrip("kK")) * 1000 if name.rstrip("kK").isdigit() else int(name)
    except ValueError:
        return name, None


def prepare(name, work_dir):
    """Generate the tier and its bundle; return the fixture's fingerprints."""
    key, lines = tier_lines(name)
    if lines is None:
        raise ValueError("%s: not a tier and not a line count" % name)
    if key in {t["name"] for t in fixture.definitions(ROOT)["tiers"]}:
        gen = fixture.generate(ROOT, key)
    else:
        gen = fixture.generate(ROOT, None, lines=lines)
    size = sum(os.path.getsize(os.path.join(dp, fn))
               for dp, _, fns in os.walk(gen["dir"]) for fn in fns)
    if size < MIN_SOURCE_BYTES or gen["files"] <= 0 or gen["lines"] <= 0:
        raise ValueError("%s: fixture wrote %d B in %d files for %d lines"
                         % (name, size, gen["files"], gen["lines"]))
    os.makedirs(work_dir, exist_ok=True)
    bundle = os.path.join(work_dir, key + ".bundle")
    rec = ex.run([SHAPE_BIN, "front", "--root", gen["dir"], "--bundle-out", bundle,
                  "--mode", "stream", "--shape", "folded", "--compact"],
                 cwd=ROOT, timeout=1800, capture_head=1 << 20)
    payload = json.loads((rec.get("stdout_head") or "{}").strip() or "{}")
    if rec.get("exit") != 0:
        raise ValueError("%s: front half failed: %s" % (name, payload.get("error") or rec))
    if not payload.get("items"):
        raise ValueError("%s: the front half wrote zero items" % name)
    stats_rec = ex.run([FEED_BIN, "stats", "--bundle", bundle], cwd=ROOT, timeout=1800,
                       capture_head=1 << 20)
    stats = json.loads((stats_rec.get("stdout_head") or "{}").strip() or "{}")
    if stats_rec.get("exit") != 0 or not stats.get("items"):
        raise ValueError("%s: bundle stats failed: %s" % (name, stats))
    return {
        "tier": key,
        "lines": gen["lines"],
        "files": gen["files"],
        "source_bytes": size,
        "source_sha256": tree_digest(gen["dir"]),
        "bundle_sha256": file_sha256(bundle),
        "bundle_bytes": os.path.getsize(bundle),
        "items": stats["items"],
        "bodies": stats["bodies"],
        "stmts": stats["stmts"],
        "index_bytes": 40 * stats["items"],
        "max_block_bytes": stats["max_block_bytes"],
        "fold": stats["fold"],
        "bundle": bundle,
        "dir": gen["dir"],
    }


def run_arm(arm, tier, bundle, work_dir, rep):
    obj = os.path.join(work_dir, "out.o")
    if arm in ("floor0", "floor1"):
        cmd = [FEED_BIN, "floor", "--trivial", "0" if arm == "floor0" else "1",
               "--object", obj, "--opt", "O2"]
    elif arm == "feed":
        cmd = [FEED_BIN, "feed", "--bundle", bundle, "--object", obj,
               "--opt", "O2", "--context", "reuse"]
    elif arm == "feedfresh":
        cmd = [FEED_BIN, "feed", "--bundle", bundle, "--object", obj,
               "--opt", "O2", "--context", "fresh"]
    else:
        cmd = [FEED_BIN, "batch", "--bundle", bundle, "--object", obj, "--opt", "O2"]
    trim()
    rec = ex.run(cmd, cwd=ROOT, timeout=3600, capture_head=1 << 20)
    text = (rec.get("stdout_head") or "").strip()
    payload = None
    try:
        payload = json.loads(text)
    except json.JSONDecodeError:
        payload = None
    row = {
        "tier": tier["tier"],
        "lines": tier["lines"],
        "arm": arm,
        "rep": rep,
        "exit": rec.get("exit"),
        "maxrss_kb": rec.get("maxrss_kb"),
        "maxrss_instrument": "wait4 ru_maxrss; survives exec, so it carries the "
                             "driver image's mark and is printed beside VmHWM",
    }
    if payload is None:
        row["error"] = "no JSON on stdout"
        row["stdout_head"] = text[:2000]
        row["stderr_head"] = (rec.get("stderr_head") or "")[:2000]
        return row
    for key in ("peak_kb", "peak_mib", "stage_peak_mib", "items", "bodies",
                "stmts", "functions", "objects_emitted", "object_bytes",
                "function_hash", "row_fold", "elapsed_s", "context", "opt",
                "samples", "llvm"):
        if key in payload:
            row[key] = payload[key]
    row["peak_instrument"] = "the binary's own VmHWM from /proc/self/status at exit"
    row["error"] = payload.get("error")
    if rec.get("exit") != 0:
        row["error"] = row["error"] or "exit %s" % rec.get("exit")
    return row


def _arm_llvm(rows):
    for r in rows:
        if r.get("llvm"):
            return r["llvm"]
    return None


def empty(value):
    return value is None or value == 0


def analyze(artifact):
    rows = artifact.get("rows") or []
    fixtures = artifact.get("fixtures") or {}
    per_rung, problems = [], []
    for tier in sorted(fixtures.values(), key=lambda t: t["lines"]):
        name = tier["tier"]
        own = [r for r in rows if r["tier"] == name]
        by_arm = {}
        for arm in ARMS:
            got = [r for r in own if r["arm"] == arm and r.get("peak_mib")]
            if not got:
                problems.append("%s: no %s row with a peak" % (name, arm))
                continue
            by_arm[arm] = {
                "peak_mib": round(statistics.median(r["peak_mib"] for r in got), 3),
                "reps": len(got),
                "spread_mib": round(max(r["peak_mib"] for r in got)
                                    - min(r["peak_mib"] for r in got), 3),
                "stage_peak_mib": got[0].get("stage_peak_mib"),
            }
        if "feed" not in by_arm or "batch" not in by_arm:
            continue

        feeds = [r for r in own if r["arm"] == "feed" and r.get("items")]
        batches = [r for r in own if r["arm"] == "batch" and r.get("items")]
        if not feeds or not batches:
            problems.append("%s: feed or batch measured no items" % name)
            continue
        if any(r.get("objects_emitted") != tier["items"] for r in feeds):
            problems.append("%s: feed emitted %s objects for %s items"
                            % (name, [r.get("objects_emitted") for r in feeds], tier["items"]))
        if empty(feeds[0].get("stmts")) or empty(batches[0].get("stmts")):
            problems.append("%s: an arm consumed zero statements" % name)
        if not feeds[0].get("row_fold") or not feeds[0].get("function_hash"):
            problems.append("%s: an arm reported no row_fold/function_hash; "
                            "equality would hold vacuously" % name)
        elif any(r.get("row_fold") != feeds[0]["row_fold"] for r in batches):
            problems.append("%s: feed and batch consumed different rows" % name)
        elif any(r.get("function_hash") != feeds[0]["function_hash"] for r in batches):
            problems.append("%s: feed and batch built different functions" % name)

        floor0 = by_arm.get("floor0", {}).get("peak_mib")
        floor1 = by_arm.get("floor1", {}).get("peak_mib")
        fresh = by_arm.get("feedfresh")
        per_rung.append({
            "tier": name,
            "llvm": _arm_llvm(own),
            "lines": tier["lines"],
            "items": tier["items"],
            "bodies": tier["bodies"],
            "stmts": tier["stmts"],
            "floor0_mib": floor0,
            "floor1_mib": floor1,
            "feed_peak_mib": by_arm["feed"]["peak_mib"],
            "batch_peak_mib": by_arm["batch"]["peak_mib"],
            "feed_over_floor_mib": (round(by_arm["feed"]["peak_mib"] - floor1, 3)
                                    if floor1 is not None else None),
            "batch_over_floor_mib": (round(by_arm["batch"]["peak_mib"] - floor1, 3)
                                     if floor1 is not None else None),
            "feedfresh_peak_mib": fresh["peak_mib"] if fresh else None,
            "feedfresh_over_floor_mib": (round(fresh["peak_mib"] - floor1, 3)
                                         if fresh and floor1 is not None else None),
            "feed_spread_mib": by_arm["feed"]["spread_mib"],
            "batch_spread_mib": by_arm["batch"]["spread_mib"],
            "batch_over_feed": round(by_arm["batch"]["peak_mib"] / by_arm["feed"]["peak_mib"], 3),
            "feed_stage_peak_mib": by_arm["feed"]["stage_peak_mib"],
            "batch_stage_peak_mib": by_arm["batch"]["stage_peak_mib"],
        })

    def slope(arm, rows):
        pts = [(r["items"], r[arm]) for r in rows if r.get(arm) is not None]
        if len(pts) < 2:
            return None
        n = len(pts)
        mx = sum(p[0] for p in pts) / n
        my = sum(p[1] for p in pts) / n
        den = sum((p[0] - mx) ** 2 for p in pts)
        if den == 0:
            return None
        b = sum((p[0] - mx) * (p[1] - my) for p in pts) / den
        fitted = [my + b * (p[0] - mx) for p in pts]
        resid = [abs(p[1] - f) for p, f in zip(pts, fitted)]
        slope_lines = b * 100000.0 / (sum(r["lines"] for r in rows) / n)
        return {
            "mib_per_kitem": round(b * 1000.0, 4),
            "mib_per_100k_lines": round(slope_lines, 4),
            "rungs": [r["tier"] for r in rows],
            "model": "least squares over (items, peak MiB)",
            "max_abs_residual_mib": round(max(resid), 3),
        }

    groups = {}
    for r in per_rung:
        groups.setdefault(r.get("llvm") or "unknown", []).append(r)
    slopes_by_llvm = {
        llvm: {"feed": slope("feed_peak_mib", grp),
               "feedfresh": slope("feedfresh_peak_mib", grp),
               "batch": slope("batch_peak_mib", grp)}
        for llvm, grp in groups.items()
    }
    largest = max(groups, key=lambda k: len(groups[k])) if groups else None
    summary = {
        "per_rung": per_rung,
        "slopes": slopes_by_llvm.get(largest, {}),
        "slopes_by_llvm": slopes_by_llvm,
        "claim": "the feed's peak is near-constant in item count (flat with a fresh context); the batch arm's grows",
    }
    verdict = {"ok": not problems, "fail_on_empty": True, "problems": problems,
               "reads": "peak_mib is the binary's VmHWM; ru_maxrss is recorded beside it"}
    return summary, verdict, problems


def noise_block():
    rec = ex.run([os.path.join(ROOT, "busty"), "doctor", "--json"], cwd=ROOT, timeout=120,
                 capture_head=1 << 20)
    try:
        doc = json.loads((rec.get("stdout_head") or "{}").strip())
    except json.JSONDecodeError:
        doc = {}
    n = doc.get("noise") or {}
    return {
        "level": n.get("level"),
        "can_claim_differences": n.get("claimable"),
        "source": "./busty doctor --json",
        "claim_basis": "RSS and item counts only; wall time is recorded, never claimed",
    }


def run(tiers, reps, out_dir, budget_s, host_label, arms=None):
    os.makedirs(out_dir, exist_ok=True)
    work = os.path.join(out_dir, "work")
    os.makedirs(work, exist_ok=True)
    build()
    deadline = time.time() + budget_s if budget_s else None
    fixtures, rows = {}, []
    for name in tiers:
        if deadline and time.time() > deadline:
            return {"error": "budget exhausted", "rows": rows, "fixtures": fixtures}, 3
        tier = prepare(name, os.path.join(work, name))
        fixtures[tier["tier"]] = {k: v for k, v in tier.items() if k != "bundle"}
        for rep in range(1, reps + 1):
            for arm in (arms or ARMS):
                if deadline and time.time() > deadline:
                    return {"error": "budget exhausted", "rows": rows, "fixtures": fixtures}, 3
                row = run_arm(arm, tier, tier["bundle"], os.path.join(work, name), rep)
                row["host"] = host_label
                row["run_at"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
                rows.append(row)
    artifact = {
        "experiment": "codegen-feed",
        "instrument": {
            "peak": "VmHWM from /proc/self/status at process exit (the feed's own "
                    "high-water; resets at exec)",
            "per_stage": "a 1 ms in-process sampler keeps max VmRSS inside each stage",
            "ru_maxrss": "wait4 ru_maxrss, recorded beside VmHWM, never used as the basis",
            "basis": "MiB = KiB / 1024, one basis per row",
        },
        "noise": noise_block(),
        "host": {"name": host_label, "nproc": os.cpu_count(),
                 "measured_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())},
        "fixtures": fixtures,
        "rows": rows,
    }
    summary, verdict, problems = analyze(artifact)
    artifact["summary"] = summary
    artifact["verdict"] = verdict
    path = os.path.join(out_dir, "feed.json")
    with open(path, "w") as f:
        json.dump(artifact, f, indent=1, sort_keys=True)
    print(json.dumps({"artifact": path, "summary": summary, "verdict": verdict}, indent=1))
    return artifact, 0 if not problems else 2


def verify(artifact_path, tiers, out_dir):
    build()
    artifact = json.load(open(artifact_path))
    drift, fatal = [], []
    work = os.path.join(out_dir, "verify")
    for name in tiers:
        key, _ = tier_lines(name)
        recorded = (artifact.get("fixtures") or {}).get(key)
        if not recorded:
            drift.append("tier %s: in the artifact, not regenerated by this run" % name)
            continue
        try:
            fresh = prepare(name, os.path.join(work, key))
        except ValueError as e:
            fatal.append(str(e))
            continue
        for field in ("lines", "files", "source_bytes", "source_sha256",
                      "bundle_sha256", "bundle_bytes", "items", "bodies",
                      "stmts", "fold"):
            a, b = recorded.get(field), fresh.get(field)
            if a != b:
                drift.append("tier %s %s: measured %r, artifact recorded %r"
                             % (name, field, b, a))
    out = {"drift": drift, "fatal": fatal, "tiers": list(tiers)}
    print(json.dumps(out, indent=1))
    return 0 if not drift and not fatal else 2


def merge(paths, out_path):
    merged = None
    for path in paths:
        art = json.load(open(path))
        if merged is None:
            merged = art
            merged["rows"] = list(art.get("rows") or [])
            merged["fixtures"] = dict(art.get("fixtures") or {})
            merged["merged_from"] = [path]
            continue
        merged["rows"].extend(art.get("rows") or [])
        merged["fixtures"].update(art.get("fixtures") or {})
        merged["merged_from"].append(path)
    # Later artifacts win a duplicate (tier, arm, rep): a re-measured arm
    # replaces the stale reading instead of being averaged with it.
    seen, deduped = set(), []
    for row in reversed(merged["rows"]):
        key = (row.get("tier"), row.get("arm"), row.get("rep"))
        if key in seen:
            continue
        seen.add(key)
        deduped.append(row)
    merged["rows"] = list(reversed(deduped))
    summary, verdict, problems = analyze(merged)
    merged["summary"] = summary
    merged["verdict"] = verdict
    with open(out_path, "w") as f:
        json.dump(merged, f, indent=1, sort_keys=True)
    print(json.dumps({"artifact": out_path, "summary": summary, "verdict": verdict}, indent=1))
    return 0 if not problems else 2


def render_block(art):
    summary, verdict, problems = analyze(art)
    rows = summary["per_rung"]

    def m(v):
        return "—" if v is None else "%.1f" % v

    lines = []
    lines.append("| rung | LLVM | lines | items | empty context | 1 module | feed, one context | feed, fresh context | batch | feed − floor | batch / feed |")
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for r in rows:
        lines.append("| %s | %s | %d | %d | %s | %s | %s | %s | %s | %s | %.2f |" % (
            r["tier"], r.get("llvm") or "—", r["lines"], r["items"],
            m(r.get("floor0_mib")), m(r["floor1_mib"]),
            m(r["feed_peak_mib"]), m(r.get("feedfresh_peak_mib")),
            m(r["batch_peak_mib"]), m(r["feed_over_floor_mib"]),
            r["batch_over_feed"]))
    by_llvm = summary.get("slopes_by_llvm") or {"": summary.get("slopes") or {}}
    for llvm, slopes in sorted(by_llvm.items()):
        fs = slopes.get("feed") or {}
        ff = slopes.get("feedfresh") or {}
        bs = slopes.get("batch") or {}
        if not fs:
            continue
        ratio_feed = (bs.get("mib_per_kitem", 0) / fs["mib_per_kitem"]
                      if fs.get("mib_per_kitem") and bs.get("mib_per_kitem") else None)
        ratio_fresh = (bs.get("mib_per_kitem", 0) / ff["mib_per_kitem"]
                       if ff.get("mib_per_kitem") and bs.get("mib_per_kitem") else None)
        lines.append("")
        lines.append("LLVM %s: feed, one context: **%s MiB per 1,000 items**; feed, fresh context: "
                     "**%s MiB per 1,000 items**; batch: **%s MiB per 1,000 items** — over %s, one basis (MiB = KiB / 1024). "
                     "Batch is %s the reused-context slope and %s the fresh-context one."
                     % (llvm or "—", fs.get("mib_per_kitem", "—"),
                        ff.get("mib_per_kitem", "—"), bs.get("mib_per_kitem", "—"),
                        ", ".join(fs.get("rungs") or []),
                        "%.1fx" % ratio_feed if ratio_feed else "—",
                        "%.0fx" % ratio_fresh if ratio_fresh else "—"))
    # Where each arm's sampled peak sits, at the largest rung, from the same rows.
    if rows:
        top = rows[-1]
        lines.append("")
        lines.append("Stage-max VmRSS at %s (MiB), feed and batch, from the bin's 1 ms sampler:" % top["tier"])
        lines.append("")
        lines.append("| arm | init | read | decode | build | verify | opt | emit | drop |")
        lines.append("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
        for arm, key in (("feed", "feed_stage_peak_mib"), ("batch", "batch_stage_peak_mib")):
            st = top.get(key) or {}
            lines.append("| %s | %s |" % (arm, " | ".join(
                m(st.get(stage)) for stage in
                ("init", "read", "decode", "build", "verify", "opt", "emit", "drop"))))
    return "\n".join(lines), summary, verdict


def render(artifact_path):
    art = json.load(open(artifact_path))
    block, summary, verdict = render_block(art)
    print(block)
    return block, summary, verdict


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("command", choices=("run", "verify", "merge", "render"))
    ap.add_argument("--tiers", default="100k,250k")
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--out", default=os.path.join(FEED_CRATE, "results"))
    ap.add_argument("--budget-s", type=float, default=None)
    ap.add_argument("--host", default="device")
    ap.add_argument("--arms", default=",".join(ARMS))
    ap.add_argument("--artifact", default=os.path.join(FEED_CRATE, "results", "feed.json"))
    ap.add_argument("--artifacts", default="")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args()
    tiers = [t.strip() for t in args.tiers.split(",") if t.strip()]
    if args.command == "run":
        _, code = run(tiers, args.reps, args.out, args.budget_s, args.host,
                      arms=[a.strip() for a in args.arms.split(",") if a.strip()])
        return code
    if args.command == "verify":
        return verify(args.artifact, tiers, args.out)
    if args.command == "merge":
        paths = [p.strip() for p in args.artifacts.split(",") if p.strip()]
        return merge(paths, args.artifact)
    if args.command == "render":
        render(args.artifact)
        return 0
    return 2


if __name__ == "__main__":
    sys.exit(main())
