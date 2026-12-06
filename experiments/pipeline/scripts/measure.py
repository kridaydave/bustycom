#!/usr/bin/env python3
"""Measure the composed pipeline — the streaming front half feeding LLVM — as one
process, per stage.

The two halves were measured apart: `target-shape` priced a front half whose read
pass was a stand-in, `codegen-feed` priced a feed over a bundle another process
had already written. This driver runs both in one process over one crate and
records what that process holds:

  ingest+lower   one file at a time through `flat_store::stream_with_store_shape`
                 into the store and the bundle; the store stays resident
  read+feed      walk the bundle one item at a time, one module per item, verify,
                 optimise, emit one object, dispose the module, next

Arms, so the three isolated measurements can be read against their composed
counterparts:

  join              stream front + per-item feed, one reused LLVMContext
  join-fresh        the same, a fresh LLVMContext per item (codegen-feed's
                    fresh-context control)
  join-batch        the front in `batch` mode, holding every item's block
                    (target-shape's batch control) + per-item feed
  join-module-batch the feed's one-module control (codegen-feed's batch arm)

The basis is the binary's own `VmHWM`, which resets at `exec`: it is this
process's high-water, not the driver's. The 10 ms whole-tree `Pss` curve runs
beside it, and each stage stamps a `time: {...}` row so a window peak can be
attributed to it. Wall is recorded and never claimed.

Equivalence is checked in the same run and written to the artifact, not asserted:
the store digest and the bundle digest against `experiments/target-shape`'s
committed rows, `pipeline verify` row for row against the store, and the per-item
object digests against `codegen-feed feed` on the same bundle.

One JSON object on stdout, also written to `<out>/pipeline.json`. Exit 0 when
every row was measured and every check passed, 2 when a row is missing or a check
failed, 3 when the wall budget ran out.

  ./scripts/measure.py run --tiers 100k,250k --reps 2 --out results
  ./scripts/measure.py run --tiers 250k,1m --reps 1 --out /root/out --host colab-cpu
  ./scripts/measure.py verify --artifact results/pipeline.json --tiers 100k,250k
  ./scripts/measure.py render --artifact results/pipeline.json --text
"""

import argparse
import hashlib
import json
import os
import statistics
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
sys.path.insert(0, ROOT)

from harness.core import exec as ex  # noqa: E402
from harness.core import fixture  # noqa: E402
from harness.core import probes  # noqa: E402

PIPE_CRATE = os.path.join(ROOT, "experiments", "pipeline")
PIPE_BIN = os.path.join(PIPE_CRATE, "target", "release", "pipeline")
FEED_CRATE = os.path.join(ROOT, "experiments", "codegen-feed")
FEED_BIN = os.path.join(FEED_CRATE, "target", "release", "codegen-feed")
SHAPE_CRATE = os.path.join(ROOT, "experiments", "target-shape")
SHAPE_BIN = os.path.join(SHAPE_CRATE, "target", "release", "target-shape")
SHAPE_ARTIFACT = os.path.join(ROOT, "experiments", "target-shape", "results", "peak.json")
FEED_ARTIFACT = os.path.join(ROOT, "experiments", "codegen-feed", "results", "feed.json")
MIB = float(2 ** 20)
SAMPLE_INTERVAL_S = 0.010
MIN_SOURCE_BYTES = 1000
ARMS = ("join", "join-fresh", "join-batch", "join-module-batch")
# The flags each arm runs with, so the arm's name and its argv cannot drift.
ARM_FLAGS = {
    "join": [],
    "join-fresh": ["--context", "fresh"],
    "join-batch": ["--mode", "batch"],
    "join-module-batch": ["--llvm", "batch"],
}
BLOCK_BEGIN = ("<!-- pipeline:claims (rendered from results/pipeline.json by "
               "scripts/measure.py; re-derived by scripts/check_render.py) -->")
BLOCK_END = "<!-- /pipeline:claims -->"
# The internal target the programme carries, in decimal MB. Every row that
# converts to it says so and prints both operands.
TARGET_MB = 150.0
MB_PER_MIB = 1.048576


def trim():
    """Return the fixture's text to the OS before the next fork."""
    import ctypes
    import gc
    gc.collect()
    try:
        ctypes.CDLL("libc.so.6").malloc_trim(0)
    except (OSError, AttributeError):
        pass


def mib_of_kb(kb):
    return None if kb is None else kb / 1024.0


def read_json(path):
    with open(path) as handle:
        return json.load(handle)


def file_sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def tree_digest(root):
    listing = subprocess.run(
        ["bash", "-c", "find . -name '*.rs' | LC_ALL=C sort | xargs sha256sum | sha256sum"],
        cwd=root, capture_output=True, text=True)
    return listing.stdout.split()[0] if listing.stdout else ""


def lines_for(name):
    name = name.strip()
    if name.endswith("k") and name[:-1].isdigit():
        return int(name[:-1]) * 1000
    if name.endswith("m") and name[:-1].isdigit():
        return int(name[:-1]) * 1000000
    if name.isdigit():
        return int(name)
    return None


def build():
    """Build the pipeline and the feed. Offline first: a fresh runtime needs one
    online pass, and its cost is printed rather than hidden."""
    env = dict(os.environ)
    if not any(k.startswith("LLVM_SYS_") and k.endswith("_PREFIX") for k in env):
        env["LLVM_SYS_231_PREFIX"] = "/usr"
    for crate in (PIPE_CRATE, FEED_CRATE, SHAPE_CRATE):
        rec = ex.run(["cargo", "build", "--release", "--offline"], cwd=crate,
                     env=env, timeout=1800, capture_head=1 << 20)
        if rec.get("exit") != 0:
            online = ex.run(["cargo", "build", "--release"], cwd=crate, env=env,
                            timeout=1800, capture_head=1 << 20)
            if online.get("exit") != 0:
                raise SystemExit("cargo build failed in %s:\n%s\n%s" % (
                    crate, (rec.get("stderr_head") or "")[-2000:],
                    (online.get("stderr_head") or "")[-3000:]))
    for binary in (PIPE_BIN, FEED_BIN, SHAPE_BIN):
        if not os.path.exists(binary):
            raise SystemExit("no binary at %s" % binary)


def shape_rows(artifact, tier):
    """The committed `target-shape` rows this rung's digests are read against."""
    try:
        data = read_json(artifact)
    except (OSError, ValueError):
        return {}
    out = {}
    for row in data.get("rows") or []:
        if row.get("tier") != tier:
            continue
        if row.get("stage") == "check-store-digest":
            out["store_stream"] = row.get("stream")
            out["store_audited"] = row.get("audited")
        if row.get("stage") == "check-bundles-identical":
            out["bundle"] = row.get("bundle_sha256")
    return out


def pss_window_peak(series, start_s, end_s):
    inside = [row for row in series or [] if start_s <= row[0] <= end_s]
    if not inside:
        return {"pss_peak_kb": None, "pss_samples": 0}
    return {"pss_peak_kb": max(row[2] or 0 for row in inside), "pss_samples": len(inside)}


def stage_windows(rec):
    """The two coarse stage windows, read off the driver's own stamp rows."""
    rows, _skipped = probes.parse_row_stamps(rec.get("row_stamps"))
    series = rec.get("rss_series") or []
    out = {}
    for row in rows:
        rss = probes.window_peak(series, row["start_at_s"], row["end_at_s"])
        pss = pss_window_peak(series, row["start_at_s"], row["end_at_s"])
        out[row["pass"]] = {
            "start_at_s": row["start_at_s"],
            "end_at_s": row["end_at_s"],
            "seconds": row["seconds"],
            "rss_start_kb": row["rss_start_kb"],
            "rss_end_kb": row["rss_end_kb"],
            "window_rss_peak_kb": rss["window_peak_kb"],
            "window_pss_peak_kb": pss["pss_peak_kb"],
            "samples": rss["samples"],
        }
    return out


def payload_of(rec):
    text = (rec.get("stdout_head") or "").strip()
    if not text:
        return None
    try:
        return json.loads(text)
    except json.JSONDecodeError:
        return None


def run_binary(cmd, timeout=7200):
    trim()
    rec = ex.run(cmd, cwd=ROOT, timeout=timeout, monitor_tree=True,
                 rss_interval_s=SAMPLE_INTERVAL_S, rss_keep=2_000_000,
                 series_path=None, stamp_rows=True, return_series=True,
                 capture_head=1 << 20)
    return rec, payload_of(rec)


def prepare(name, work_dir):
    """Generate the tier and return the fingerprints every later row is read
    against. A fixture that wrote no source is a failed rung, not an empty one."""
    lines = lines_for(name)
    if lines is None:
        raise ValueError("%s: not a line count" % name)
    known = {t["name"] for t in fixture.definitions(ROOT)["tiers"]}
    # A named tier generates with its own name in the fixture header, which is
    # part of the source text and therefore part of every digest below.
    if name in known:
        gen = fixture.generate(ROOT, name)
    else:
        gen = fixture.generate(ROOT, None, lines=lines)
    size = sum(os.path.getsize(os.path.join(dp, fn))
               for dp, _, fns in os.walk(gen["dir"]) for fn in fns)
    if size < MIN_SOURCE_BYTES or gen["files"] <= 0 or gen["lines"] <= 0:
        raise ValueError("%s: fixture wrote %d B in %d files for %d lines"
                         % (name, size, gen["files"], gen["lines"]))
    return {"tier": name, "lines": gen["lines"], "files": gen["files"],
            "source_bytes": size, "source_sha256": tree_digest(gen["dir"]),
            "dir": gen["dir"]}


def shape_live(tier, work):
    """`target-shape`'s own binary on the same tier, when its committed artifact
    has no row for this rung: the published front end, built from the same tree.

    A rung `target-shape` never measured (`100k` among them) has no committed
    digest to compare against, and comparing against nothing is how a gate turns
    green on an empty plan. So the other experiment's binary is run instead, and
    the row says which of the two it was read from.
    """
    bundle = os.path.join(work, "shape.bundle")
    store = os.path.join(work, "shape.store")
    rec, payload = run_binary([SHAPE_BIN, "front", "--root", tier["dir"],
                               "--bundle-out", bundle, "--mode", "stream",
                               "--shape", "folded", "--store-out", store, "--compact"])
    rec2, audited = run_binary([SHAPE_BIN, "digest", "--root", tier["dir"],
                                "--shape", "folded", "--audited", "--compact"])
    if rec.get("exit") != 0 or not payload:
        raise RuntimeError("%s: target-shape front failed: %s" % (
            tier["tier"], (payload or {}).get("error") or rec.get("stderr_head")))
    return {"store_stream": payload.get("store_sha256"),
            "store_audited": (audited or {}).get("store_sha256"),
            "bundle": file_sha256(bundle)}


def equivalence(tier, work, host):
    """The gates, in the same session as the measurement: store digest, bundle
    digest, row-for-row verify, and the object digests against codegen-feed."""
    bundle = os.path.join(work, "eq.bundle")
    store = os.path.join(work, "eq.store")
    hashes = os.path.join(work, "eq-objects.txt")
    obj = os.path.join(work, "eq.o")
    rec, payload = run_binary([
        PIPE_BIN, "join", "--root", tier["dir"], "--bundle-out", bundle,
        "--mode", "stream", "--llvm", "feed", "--context", "reuse", "--opt", "O2",
        "--object", obj, "--object-hashes", hashes, "--store-out", store,
        "--compact"])
    if rec.get("exit") != 0 or not payload:
        raise RuntimeError("%s: the equivalence join failed: %s" % (
            tier["tier"], (payload or {}).get("error") or rec.get("stderr_head")))
    committed = shape_rows(SHAPE_ARTIFACT, tier["tier"])
    source = "committed artifact"
    if not committed.get("store_stream"):
        committed = shape_live(tier, work)
        source = "target-shape binary, this session"
    store_digest = payload.get("store_sha256")
    bundle_digest = file_sha256(bundle)
    digest_rec, audited = run_binary([PIPE_BIN, "digest", "--root", tier["dir"],
                                      "--shape", "folded", "--audited", "--compact"])
    verify_rec, verified = run_binary([PIPE_BIN, "verify", "--root", tier["dir"],
                                       "--bundle", bundle, "--shape", "folded", "--compact"])
    feed_rec, feed = run_binary([
        FEED_BIN, "feed", "--bundle", bundle, "--object", os.path.join(work, "cf.o"),
        "--object-hashes", os.path.join(work, "cf-objects.txt"), "--opt", "O2",
        "--context", "reuse"])
    cf_hashes = os.path.join(work, "cf-objects.txt")
    objects_equal = (os.path.exists(hashes) and os.path.exists(cf_hashes)
                     and open(hashes, "rb").read() == open(cf_hashes, "rb").read())
    row = {
        "tier": tier["tier"], "lines": tier["lines"], "host": host,
        "items": payload.get("items"),
        "store_sha256": store_digest,
        "store_sha256_target_shape": committed.get("store_stream"),
        "target_shape_source": source,
        "store_digest_equal": bool(store_digest) and store_digest == committed.get("store_stream"),
        "store_audited_sha256": (audited or {}).get("store_sha256"),
        "store_audited_equal": bool((audited or {}).get("store_sha256"))
        and (audited or {}).get("store_sha256") == committed.get("store_audited"),
        "bundle_sha256": bundle_digest,
        "bundle_sha256_target_shape": committed.get("bundle"),
        "bundle_digest_equal": bool(bundle_digest) and bundle_digest == committed.get("bundle"),
        "verify": verified,
        "verify_ok": bool(verified and verified.get("ok") is True),
        "feed": {k: (feed or {}).get(k) for k in
                 ("items", "stmts", "functions", "objects_emitted", "object_bytes",
                  "function_hash", "row_fold", "llvm")},
        "join": {k: payload.get(k) for k in
                 ("fed_items", "fed_stmts", "functions", "objects_emitted",
                  "object_bytes", "function_hash", "row_fold", "llvm")},
        "objects_equal": bool(objects_equal),
        "objects_sha256": file_sha256(hashes) if os.path.exists(hashes) else None,
        "feed_objects_sha256": file_sha256(cf_hashes) if os.path.exists(cf_hashes) else None,
    }
    row["same_functions"] = (row["feed"].get("function_hash")
                             and row["feed"].get("function_hash") == row["join"].get("function_hash"))
    row["same_rows"] = (row["feed"].get("row_fold")
                        and row["feed"].get("row_fold") == row["join"].get("row_fold"))
    row["same_objects"] = (row["feed"].get("objects_emitted") == row["join"].get("objects_emitted")
                           and row["feed"].get("object_bytes") == row["join"].get("object_bytes")
                           and row["objects_equal"])
    # Computed after every gate is assigned: a flag read before its input is a
    # false failure, not a passing one.
    row["gates_ok"] = all(row.get(k) is True for k in (
        "store_digest_equal", "store_audited_equal", "bundle_digest_equal",
        "verify_ok", "same_functions", "same_rows", "same_objects"))
    return row


def run_arm(arm, tier, work, rep, host):
    obj = os.path.join(work, "arm.o")
    cmd = [PIPE_BIN, "join", "--root", tier["dir"],
           "--bundle-out", os.path.join(work, arm + ".bundle"),
           "--opt", "O2", "--object", obj] + ARM_FLAGS[arm] + ["--compact"]
    rec, payload = run_binary(cmd)
    windows = stage_windows(rec)
    row = {
        "tier": tier["tier"], "lines": tier["lines"], "items": (payload or {}).get("items"),
        "arm": arm, "rep": rep, "host": host, "exit": rec.get("exit"),
        "maxrss_kb": rec.get("maxrss_kb"),
        "maxrss_instrument": "wait4 ru_maxrss; survives exec, printed beside VmHWM",
        "tree_rss_peak_kb": rec.get("tree_rss_peak_kb"),
        "tree_pss_peak_kb": rec.get("tree_pss_kb"),
        "rss_samples": rec.get("rss_samples"),
        "stage_windows": windows,
        "elapsed_s": rec.get("wall_ms", 0) / 1000.0,
    }
    if payload is None:
        row["error"] = "no JSON on stdout"
        row["stdout_head"] = (rec.get("stdout_head") or "")[:2000]
        row["stderr_head"] = (rec.get("stderr_head") or "")[:2000]
        return row
    for key in ("arm", "mode", "llvm_mode", "context", "opt", "llvm", "shape",
                "items", "bundle_bytes", "index_bytes", "block_bytes",
                "max_block_bytes", "held_block_bytes", "store_reserved_bytes",
                "store_payload_bytes", "store_defs", "store_hir", "store_bodies",
                "store_stmts", "store_scopes", "store_locals", "store_strings",
                "store_hir_node_bytes", "store_rows", "store_arenas", "store_interners",
                "bundle_hir", "bundle_bodies", "bundle_stmts",
                "fed_items", "fed_bodies", "fed_stmts", "functions",
                "objects_emitted", "object_bytes", "function_hash", "row_fold",
                "object_fold", "stage_peak_mib", "samples", "elapsed_s", "ok"):
        if key in payload:
            row[key] = payload[key]
    row["ingest_peak_mib"] = (payload.get("ingest") or {}).get("peak_mib")
    row["feed_peak_mib"] = (payload.get("feed") or {}).get("peak_mib")
    row["peak_mib"] = payload.get("peak_mib")
    row["ingest_seconds"] = (payload.get("ingest") or {}).get("seconds")
    row["feed_seconds"] = (payload.get("feed") or {}).get("seconds")
    row["error"] = payload.get("error")
    if rec.get("exit") != 0:
        row["error"] = row["error"] or "exit %s" % rec.get("exit")
    if (payload.get("fed_items") or 0) == 0:
        row["error"] = row["error"] or "the feed consumed zero items"
    return row


def noise_block():
    rec = ex.run([os.path.join(ROOT, "busty"), "doctor", "--json"], cwd=ROOT,
                 timeout=120, capture_head=1 << 20)
    try:
        doc = json.loads((rec.get("stdout_head") or "{}").strip())
    except json.JSONDecodeError:
        doc = {}
    n = doc.get("noise") or {}
    return {"level": n.get("level"), "can_claim_differences": n.get("claimable"),
            "source": "./busty doctor --json",
            "claim_basis": "RSS and byte counts only; wall is recorded, never claimed"}


def median_of(rows, key):
    got = [r[key] for r in rows if r.get(key) is not None]
    return round(statistics.median(got), 3) if got else None


def analyze(artifact):
    rows = artifact.get("rows") or []
    tiers = artifact.get("fixtures") or {}
    checks = artifact.get("checks") or []
    per_rung, problems = [], []
    for name in sorted(tiers, key=lambda t: (tiers[t]["lines"], tiers[t]["host"])):
        tier = tiers[name]
        own = [r for r in rows if r["tier"] == name and not r.get("error")]
        arms = {}
        for arm in ARMS:
            got = [r for r in own if r["arm"] == arm]
            if not got:
                continue
            arms[arm] = {
                "reps": len(got),
                "ingest_mib": median_of(got, "ingest_peak_mib"),
                "feed_mib": median_of(got, "feed_peak_mib"),
                "composed_mib": median_of(got, "peak_mib"),
                "tree_pss_peak_mib": round(mib_of_kb(
                    statistics.median(r["tree_pss_peak_kb"] for r in got
                                      if r.get("tree_pss_peak_kb"))), 3)
                if any(r.get("tree_pss_peak_kb") for r in got) else None,
                "store_reserved_mib": round((got[0].get("store_reserved_bytes") or 0) / MIB, 3),
                "hir_node_b": got[0].get("store_hir_node_bytes"),
                "store_rows": got[0].get("store_rows"),
                "store_arenas": got[0].get("store_arenas"),
                "items": got[0].get("items"),
                "objects": got[0].get("objects_emitted"),
                "llvm": got[0].get("llvm"),
                "host": got[0].get("host"),
            }
        if "join" not in arms:
            problems.append("%s: no join row with a peak" % name)
            continue
        if not arms["join"]["items"]:
            problems.append("%s: the join arm consumed zero items" % name)
        if arms["join"]["objects"] != arms["join"]["items"]:
            problems.append("%s: the join emitted %s objects for %s items" % (
                name, arms["join"]["objects"], arms["join"]["items"]))
        per_rung.append({
            "tier": name, "lines": tier["lines"], "files": tier["files"],
            "host": tier["host"], "llvm": arms["join"]["llvm"],
            "items": arms["join"]["items"], "arms": arms,
        })

    def slope_pts(pts):
        if len(pts) < 2:
            return None
        n = len(pts)
        mx = sum(p[0] for p in pts) / n
        my = sum(p[1] for p in pts) / n
        den = sum((p[0] - mx) ** 2 for p in pts)
        if not den:
            return None
        b = sum((p[0] - mx) * (p[1] - my) for p in pts) / den
        resid = [abs(y - (my + b * (x - mx))) for x, y in pts]
        return {"mib_per_kitem": round(b * 1000.0, 4),
                "model": "least squares over (items, composed MiB at VmHWM)",
                "max_abs_residual_mib": round(max(resid), 3)}

    def same(r, host, llvm):
        return r["host"] == host and r["llvm"] == llvm

    def slope(arm, host, llvm):
        pts = [(r["items"], r["arms"][arm]["composed_mib"]) for r in per_rung
               if same(r, host, llvm) and arm in r["arms"] and r["items"]]
        got = slope_pts(pts)
        if got is None:
            return None
        got["rungs"] = [r["tier"] for r in per_rung
                        if same(r, host, llvm) and arm in r["arms"]]
        return got

    def store_slope(host, llvm):
        pts = [(r["items"], r["arms"]["join"]["store_reserved_mib"]) for r in per_rung
               if same(r, host, llvm)
               and r["arms"].get("join", {}).get("store_reserved_mib")]
        got = slope_pts(pts)
        if got is None:
            return None
        got["model"] = "least squares over (items, store reserved MiB)"
        got["rungs"] = [r["tier"] for r in per_rung if same(r, host, llvm) and r["items"]]
        return got
        n = len(pts)
        mx = sum(p[0] for p in pts) / n
        my = sum(p[1] for p in pts) / n
        den = sum((p[0] - mx) ** 2 for p in pts)
        if not den:
            return None
        b = sum((p[0] - mx) * (p[1] - my) for p in pts) / den
        resid = [abs(y - (my + b * (x - mx))) for x, y in pts]
        return {"mib_per_kitem": round(b * 1000.0, 4),
                "rungs": [r["tier"] for r in per_rung
                          if r["host"] == host and arm in r["arms"]],
                "model": "least squares over (items, composed MiB at VmHWM)",
                "max_abs_residual_mib": round(max(resid), 3)}

    # A slope is computed inside one host *and* one LLVM major: the runtime's
    # LLVM is not the device's, and a line across two of them is not a series.
    slopes = {}
    for host, llvm in [(r["host"], r["llvm"]) for r in per_rung]:
        key = "%s · LLVM %s" % (host, llvm)
        if key in slopes:
            continue
        slopes[key] = {arm: slope(arm, host, llvm) for arm in ARMS}
        slopes[key]["store"] = store_slope(host, llvm)
    # A slope is only computed inside one LLVM major and one host: the 1M rung's
    # LLVM is the runtime's, not the device's.
    by_llvm = []
    for r in per_rung:
        entry = next((e for e in by_llvm
                      if e["host"] == r["host"] and e["llvm"] == r["llvm"]), None)
        if entry is None:
            by_llvm.append({"host": r["host"], "llvm": r["llvm"], "tiers": [r["tier"]]})
        else:
            entry["tiers"].append(r["tier"])
    summary = {
        "per_rung": per_rung,
        "slopes": slopes,
        "series": by_llvm,
        "claim": "the composed peak is the resident store plus a bounded per-item "
                 "constant; the only growing term is the store, unless the reused "
                 "LLVMContext retains a table per module",
    }
    check_problems = []
    for row in checks:
        for field in ("store_digest_equal", "store_audited_equal", "bundle_digest_equal",
                      "verify_ok", "same_functions", "same_rows", "same_objects"):
            if row.get(field) is not True:
                check_problems.append("%s: %s is not true" % (row.get("tier"), field))
        if not row.get("items"):
            check_problems.append("%s: the equivalence bundle carries no items" % row.get("tier"))
    if not checks:
        check_problems.append("no equivalence rows: the gates did not run")
    problems.extend(check_problems)
    verdict = {"ok": not problems, "fail_on_empty": True, "problems": problems,
               "reads": "composed_mib is the binary's VmHWM at exit; ingest/feed are "
                        "VmHWM at the stage boundaries; tree PSS is the 10 ms sampler"}
    return summary, verdict, problems


# --------------------------------------------------------------------- render

def carried_rows():
    """The two committed rows the composed peak is read against, from their own
    artifacts, so a carried figure cannot drift from its source."""
    shape = read_json(SHAPE_ARTIFACT)
    feed = read_json(FEED_ARTIFACT)
    front = next(r for r in shape["summary"]["per_rung"] if r["tier"] == "1m")
    rung = next(r for r in feed["summary"]["per_rung"] if r["tier"] == "250k")
    slopes = feed["summary"].get("slopes") or {}
    return {
        "target-shape": {"tier": "1m", "front_stream_mib": front["stages_mib"]["front-stream"],
                         "host": front["host"]},
        "codegen-feed": {"tier": "250k", "feed_mib": rung["feed_peak_mib"],
                         "batch_mib": rung["batch_peak_mib"], "llvm": rung["llvm"],
                         "feed_slope": (slopes.get("feed") or {}).get("mib_per_kitem"),
                         "fresh_slope": (slopes.get("feedfresh") or {}).get("mib_per_kitem"),
                         "batch_slope": (slopes.get("batch") or {}).get("mib_per_kitem"),
                         "slope_rungs": (slopes.get("feed") or {}).get("rungs")},
    }


def fmt(value, digits=3):
    return "—" if value is None else ("%.*f" % (digits, value))



# The HIR row's node before the pack: `kind: u8` + three bytes of alignment
# padding + `span` (8) + `def` (4). The artifact carries the row's size today and
# the node count; this constant is what the row would cost at the old layout, and
# it is the only figure on the page that is not a field of the artifact.
HIR_NODE_BEFORE_PACK = 16


def render_store(big):
    """The store's rows at the 1m rung, from the join row's own counters.

    The seven rows partition `store_reserved_bytes` and the fourteen arenas
    partition the rows, so every cell here is a field the binary printed at the
    ingest boundary of the composed run. `MB` is 10^6 B, the basis the store's
    budget rows are published in; a MiB figure is 1.048576 x that.
    """
    lines = []
    own = ((big or {}).get("arms") or {}).get("join") or {}
    rows = own.get("store_rows") or {}
    arenas = own.get("store_arenas") or {}
    node_b = own.get("hir_node_b")
    if not rows or not arenas or node_b is None:
        return lines
    total_res = sum(r["reserved"] for r in rows.values())
    total_len = sum(r["len"] for r in rows.values())
    lines.append("The store row by row, at the 1m rung of the composed run "
                 "(`reserved` / `len` from `Store::bytes()` at the ingest boundary; "
                 "MB is 10^6 B, the basis the budget rows are published in):")
    lines.append("")
    lines.append("| row | arenas | reserved (MB) | held (MB) | slack (MB) | "
                 "share of reserved |")
    lines.append("|---|---|---:|---:|---:|---:|")
    parts = {
        "files": ["files"],
        "body": ["bodies", "stmts", "locals", "scopes"],
        "hir": ["hir"],
        "types": ["types", "arg_slices", "arg_elems"],
        "preds": ["preds"],
        "def_index": ["defs", "sigs", "impls"],
        "strings": ["strings"],
    }
    for name in ("files", "body", "hir", "types", "preds", "def_index", "strings"):
        got = rows.get(name)
        if not got:
            continue
        lines.append("| %s | %s | %s | %s | %s | %.1f%% |" % (
            name, ", ".join(parts[name]), fmt(got["reserved"] / 1e6, 2),
            fmt(got["len"] / 1e6, 2), fmt((got["reserved"] - got["len"]) / 1e6, 2),
            100.0 * got["reserved"] / total_res if total_res else 0.0))
    lines.append("| **total** | 14 arenas | **%s** | **%s** | **%s** | 100.0%% |" % (
        fmt(total_res / 1e6, 2), fmt(total_len / 1e6, 2),
        fmt((total_res - total_len) / 1e6, 2)))
    lines.append("")
    hir = rows.get("hir") or {}
    nodes = (arenas.get("hir") or {}).get("entries") or 0
    if hir and nodes:
        span_b = 8
        packed_b = node_b - span_b
        lines.append("The HIR row is the largest and is one fixed-size node, "
                     "%d B of it span and %d B a kind/definition word packed "
                     "together:" % (span_b, packed_b))
        lines.append("")
        lines.append("| field | B per node | nodes | MB | share of the store's reserved |")
        lines.append("|---|---:|---:|---:|---:|")
        for label, per_b in (("span: `lo: u32`, `file: u16`, `width: u16`", span_b),
                             ("kind (3 bits) + definition (29 bits)", packed_b)):
            mb = nodes * per_b / 1e6
            lines.append("| %s | %d | %s | %s | %.1f%% |" % (
                label, per_b, "{:,}".format(nodes), fmt(mb, 2),
                100.0 * nodes * per_b / total_res if total_res else 0.0))
        lines.append("| **node** | **%d** | %s | **%s** | **%.1f%%** |" % (
            node_b, "{:,}".format(nodes), fmt(hir["reserved"] / 1e6, 2),
            100.0 * hir["reserved"] / total_res if total_res else 0.0))
        old_mb = nodes * HIR_NODE_BEFORE_PACK / 1e6
        lines.append("| the same node at %d B (the layout before the pack) | %d | %s | %s | %.1f%% |" % (
            HIR_NODE_BEFORE_PACK, HIR_NODE_BEFORE_PACK, "{:,}".format(nodes), fmt(old_mb, 2),
            100.0 * nodes * HIR_NODE_BEFORE_PACK / total_res if total_res else 0.0))
        lines.append("")
        lines.append("The pack is the difference between those two rows: **%s MB** "
                     "of the store, in three bytes of alignment padding and the kind "
                     "byte the word absorbs, with no row dropped -- the store digest "
                     "is unchanged at every rung." % fmt(old_mb - hir["reserved"] / 1e6, 2))
    return lines


def render_block(data, carried=None):
    """The published table, character for character, from the artifact."""
    carried = carried or carried_rows()
    summary = data["summary"]
    lines = []
    lines.append("| rung | host | LLVM | lines | items | ingest+lower | read+feed | composed | PSS 10 ms | batch front | fresh ctx | module batch |")
    lines.append("|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for rung in summary["per_rung"]:
        arms = rung["arms"]
        def cell(arm, key):
            return fmt((arms.get(arm) or {}).get(key))
        lines.append("| %s | %s | %s | %d | %s | %s | %s | %s | %s | %s | %s | %s |" % (
            rung["tier"], rung["host"], rung["llvm"], rung["lines"],
            "{:,}".format(rung["items"]) if rung["items"] else "—",
            cell("join", "ingest_mib"), cell("join", "feed_mib"),
            cell("join", "composed_mib"), cell("join", "tree_pss_peak_mib"),
            cell("join-batch", "composed_mib"),
            cell("join-fresh", "composed_mib"), cell("join-module-batch", "composed_mib")))
    lines.append("")
    lines.append("Slopes, MiB per 1,000 items on each host's own LLVM (composed peak at VmHWM):")
    lines.append("")
    # The composition test, printed rather than asserted: an arm's composed slope
    # against the store's slope plus that arm's feed-alone slope from the other
    # experiment's artifact. A join that adds a term of its own lands above zero.
    # Only the two arms whose feed-alone slope the other experiment measured: the
    # batch controls hold a crate, and their analogue is not a per-item feed.
    alone = {"join": carried["codegen-feed"].get("feed_slope"),
             "join-fresh": carried["codegen-feed"].get("fresh_slope")}
    lines.append("| arm | host · LLVM | rungs | MiB / 1,000 items | over the store | "
                 "vs store + feed alone | max residual |")
    lines.append("|---|---|---|---:|---:|---:|---:|")
    for host, arms in summary["slopes"].items():
        store = (arms.get("store") or {}).get("mib_per_kitem")
        for arm in list(ARMS) + ["store"]:
            got = arms.get(arm)
            if not got:
                continue
            over = "—" if arm == "store" or store is None else fmt(
                got["mib_per_kitem"] - store, 4)
            expected = None
            if arm in alone and alone[arm] is not None and store is not None:
                expected = fmt(got["mib_per_kitem"] - (store + alone[arm]), 4)
            lines.append("| %s | %s | %s | %s | %s | %s | %s |" % (
                arm, host, ", ".join(got["rungs"]), fmt(got["mib_per_kitem"], 4),
                over, expected or "—", fmt(got["max_abs_residual_mib"])))
    lines.append("")
    lines.append("Against the 150 MB internal target, at the 1m rung (decimal MB, MiB x 1.048576):")
    lines.append("")
    lines.append("| reading | MiB | MB | 150 - MB |")
    lines.append("|---|---:|---:|---:|")
    big = next((r for r in summary["per_rung"] if r["lines"] == 1000000), None)
    if big:
        rows = []
        join = (big["arms"].get("join") or {})
        fresh = (big["arms"].get("join-fresh") or {})
        if join.get("composed_mib") is not None:
            rows.append(("join, one reused context", join["composed_mib"]))
        if fresh.get("composed_mib") is not None:
            rows.append(("join, a fresh context per item", fresh["composed_mib"]))
        if join.get("ingest_mib") is not None:
            rows.append(("ingest+lower alone", join["ingest_mib"]))
        store = join.get("store_reserved_mib")
        if store is not None:
            rows.append(("the store's reserved arenas", store))
        for label, mib in rows:
            mb = mib * MB_PER_MIB
            lines.append("| %s | %s | %s | %s |" % (
                label, fmt(mib), fmt(mb, 2), fmt(TARGET_MB - mb, 2)))
    lines.append("")
    lines.extend(render_store(big))
    lines.append("")
    lines.append("Equivalence, in the same session as the rows above:")
    lines.append("")
    lines.append("| rung | store digest = target-shape | bundle digest = target-shape | verify rows | objects = codegen-feed | functions | row fold |")
    lines.append("|---|---|---|---|---|---|---|")
    for row in data.get("checks") or []:
        lines.append("| %s | %s | %s | %s | %s | %s | %s |" % (
            row["tier"],
            "identical" if row.get("store_digest_equal") else "DIFFERS",
            "identical" if row.get("bundle_digest_equal") else "DIFFERS",
            ("%d mismatches" % row["verify"]["mismatches"]) if row.get("verify")
            else "not run",
            "identical" if row.get("same_objects") else "DIFFERS",
            "identical" if row.get("same_functions") else "DIFFERS",
            "identical" if row.get("same_rows") else "DIFFERS"))
    lines.append("")
    lines.append("Carried rows, read from the two experiments' committed artifacts in this run:")
    lines.append("")
    lines.append("| source | rung | row | value |")
    lines.append("|---|---|---|---:|")
    shape = carried["target-shape"]
    feed = carried["codegen-feed"]
    lines.append("| target-shape (%s) | %s | front half, read pass a stand-in, MiB | %s |"
                 % (shape["host"], shape["tier"], fmt(shape["front_stream_mib"])))
    lines.append("| codegen-feed | %s | feed, one reused context, MiB | %s |"
                 % (feed["tier"], fmt(feed["feed_mib"])))
    lines.append("| codegen-feed | %s | batch, one module, MiB | %s |"
                 % (feed["tier"], fmt(feed["batch_mib"])))
    lines.append("| codegen-feed | %s | feed slope, one reused context, MiB per 1,000 items | %s |"
                 % ("–".join(feed.get("slope_rungs") or []), fmt(feed.get("feed_slope"), 4)))
    lines.append("| codegen-feed | %s | feed slope, fresh context, MiB per 1,000 items | %s |"
                 % ("–".join(feed.get("slope_rungs") or []), fmt(feed.get("fresh_slope"), 4)))
    lines.append("| codegen-feed | %s | batch slope, MiB per 1,000 items | %s |"
                 % ("–".join(feed.get("slope_rungs") or []), fmt(feed.get("batch_slope"), 4)))
    return "\n".join(lines) + "\n"


def block_body(text):
    start = text.find(BLOCK_BEGIN)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(BLOCK_END, start)
    if end < 0:
        return None
    return text[start:end]


def _save_state(path, fixtures, rows, checks):
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        json.dump({"fixtures": fixtures, "rows": rows, "checks": checks}, f, indent=1)
        f.write("\n")
    os.replace(tmp, path)


def run(tiers, reps, out_dir, budget_s, host, arms, resume=False):
    """Measure every rung, arm and rep, checkpointing after each row.

    A row that lands is written to `<out>/pipeline.partial.json` at once: a
    session that dies mid-rung keeps the rows it finished, and `--resume` picks
    up where it stopped rather than re-running a 250k arm.
    """
    os.makedirs(out_dir, exist_ok=True)
    work_root = os.path.join(out_dir, "work")
    os.makedirs(work_root, exist_ok=True)
    state_path = os.path.join(out_dir, "pipeline.partial.json")
    fixtures, rows, checks = {}, [], []
    if resume and os.path.exists(state_path):
        try:
            state = read_json(state_path)
        except ValueError:
            state = {}
        fixtures = state.get("fixtures") or {}
        rows = state.get("rows") or []
        checks = state.get("checks") or []
        print("resumed: %d rows, %d checks" % (len(rows), len(checks)),
              file=sys.stderr, flush=True)
    build()
    deadline = time.time() + budget_s if budget_s else None
    budget_hit = False
    for name in tiers:
        if deadline and time.time() > deadline:
            budget_hit = True
            break
        tick = time.time()
        try:
            tier = prepare(name, os.path.join(work_root, name))
        except ValueError as exc:
            raise SystemExit(str(exc))
        tier["host"] = host
        fixtures[name] = {k: v for k, v in tier.items() if k != "dir"}
        print("prepared %s: %d lines, %d files, %d B in %.1fs" % (
            name, tier["lines"], tier["files"], tier["source_bytes"],
            time.time() - tick), file=sys.stderr, flush=True)
        work = os.path.join(work_root, name)
        os.makedirs(work, exist_ok=True)
        if any(c.get("tier") == name and c.get("host") == host and c.get("gates_ok")
               for c in checks):
            print("equivalence %s: already in the state file" % name,
                  file=sys.stderr, flush=True)
        else:
            # A re-run replaces its rung's check row: two rows for one rung is how
            # a stale failure outlives the fix that cleared it.
            checks[:] = [c for c in checks
                         if not (c.get("tier") == name and c.get("host") == host)]
            checks.append(equivalence(tier, work, host))
            _save_state(state_path, fixtures, rows, checks)
            print("equivalence %s: %s" % (name, json.dumps({
                k: checks[-1][k] for k in ("store_digest_equal", "bundle_digest_equal",
                                           "verify_ok", "same_functions", "same_rows",
                                           "same_objects")})), file=sys.stderr, flush=True)
        for rep in range(1, reps + 1):
            for arm in arms:
                if deadline and time.time() > deadline:
                    budget_hit = True
                    break
                done = any(r.get("tier") == name and r.get("arm") == arm
                           and r.get("rep") == rep and r.get("host") == host
                           and not r.get("error") for r in rows)
                if done:
                    print("%s %s rep%d: already in the state file" % (name, arm, rep),
                          file=sys.stderr, flush=True)
                    continue
                tick = time.time()
                row = run_arm(arm, tier, work, rep, host)
                row["run_at"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
                rows.append(row)
                _save_state(state_path, fixtures, rows, checks)
                print("%s %s rep%d: %s MiB in %.0fs%s" % (
                    name, arm, rep, row.get("peak_mib"), time.time() - tick,
                    ("  ERROR " + str(row.get("error"))) if row.get("error") else ""),
                    file=sys.stderr, flush=True)
            if budget_hit:
                break
    artifact = {
        "experiment": "pipeline",
        "instrument": {
            "peak": "VmHWM from /proc/self/status at process exit: the composed "
                    "process's own high-water, resets at exec",
            "per_stage": "VmHWM at each stage boundary, plus a 1 ms in-process "
                         "VmRSS sampler per micro-stage",
            "tree": "whole-tree Pss at 10 ms beside VmHWM, window peaks read off "
                    "the binary's own stage stamps",
            "ru_maxrss": "wait4 ru_maxrss, recorded, never the basis",
            "basis": "MiB = KiB / 1024, one basis per row",
        },
        "noise": noise_block(),
        "host": {"name": host, "nproc": os.cpu_count(),
                 "measured_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())},
        "fixtures": fixtures,
        "rows": rows,
        "checks": checks,
    }
    if budget_hit:
        artifact["budget_exhausted"] = True
    summary, verdict, problems = analyze(artifact)
    artifact["summary"] = summary
    artifact["verdict"] = verdict
    path = os.path.join(out_dir, "pipeline.json")
    with open(path, "w") as f:
        json.dump(artifact, f, indent=1)
        f.write("\n")
    print(json.dumps({"artifact": path, "ok": verdict["ok"], "problems": problems,
                      "rungs": len(summary["per_rung"]), "rows": len(rows),
                      "budget_exhausted": budget_hit}))
    if budget_hit:
        return artifact, 3
    return artifact, 0 if verdict["ok"] else 2


def merge(paths, out_dir):
    """Combine one host's artifact with another's into the committed one."""
    merged = {"experiment": "pipeline", "instrument": {}, "noise": {},
              "host": {"name": "multiple"}, "fixtures": {}, "rows": [], "checks": []}
    for path in paths:
        data = read_json(path)
        merged["fixtures"].update(data.get("fixtures") or {})
        merged["rows"].extend(data.get("rows") or [])
        merged["checks"].extend(data.get("checks") or [])
        if not merged["instrument"]:
            merged["instrument"] = data.get("instrument") or {}
        if not merged["noise"]:
            merged["noise"] = data.get("noise") or {}
    for row in merged["checks"]:
        row["gates_ok"] = all(row.get(k) is True for k in (
            "store_digest_equal", "store_audited_equal", "bundle_digest_equal",
            "verify_ok", "same_functions", "same_rows", "same_objects"))
    summary, verdict, problems = analyze(merged)
    merged["summary"] = summary
    merged["verdict"] = verdict
    path = os.path.join(out_dir, "pipeline.json")
    os.makedirs(out_dir, exist_ok=True)
    with open(path, "w") as f:
        json.dump(merged, f, indent=1)
        f.write("\n")
    print(json.dumps({"artifact": path, "ok": verdict["ok"], "problems": problems,
                      "rungs": len(summary["per_rung"])}))
    return 0 if verdict["ok"] else 2


def verify(artifact_path, tiers, out_root):
    """Re-derive the committed fingerprints: tree, store, bundle, rows, objects.

    Peaks move with the host and are printed beside the committed ones, never
    compared. A digest that moves means the committed rows no longer describe
    this tree, and the drift names the field.
    """
    artifact = json.load(open(artifact_path))
    build()
    drift, fatal, shown = [], [], []
    for name in tiers:
        recorded = (artifact.get("fixtures") or {}).get(name)
        if not recorded:
            drift.append("tier %s: in the artifact, not regenerated by this run" % name)
            continue
        work = os.path.join(out_root, "verify", name)
        os.makedirs(work, exist_ok=True)
        tier = prepare(name, work)
        if tier["source_sha256"] != recorded.get("source_sha256"):
            drift.append("tier %s source_sha256: measured %s, artifact recorded %s"
                         % (name, tier["source_sha256"], recorded.get("source_sha256")))
            continue
        row = equivalence(tier, work, "verify")
        recorded_check = next((c for c in artifact.get("checks") or []
                               if c.get("tier") == name), None)
        for field in ("store_sha256", "bundle_sha256", "objects_sha256",
                      "feed_objects_sha256"):
            if recorded_check and recorded_check.get(field) and row.get(field) != recorded_check[field]:
                drift.append("%s/%s: measured %s, artifact recorded %s"
                             % (name, field, row.get(field), recorded_check.get(field)))
        for field in ("store_digest_equal", "store_audited_equal", "bundle_digest_equal",
                      "verify_ok", "same_functions", "same_rows", "same_objects"):
            if row.get(field) is not True:
                fatal.append("%s: %s is not true" % (name, field))
        shown.append({"tier": name, "objects": row["join"].get("objects_emitted"),
                      "items": row.get("items")})
    body = render_block(artifact)
    text = open(os.path.join(PIPE_CRATE, "README.md")).read()
    published = block_body(text)
    if published is None:
        drift.append("the README carries no pipeline:claims block")
    elif published.strip("\n") != body.strip("\n"):
        drift.append("the README block does not match what the artifact renders")
    out = {"ok": not drift and not fatal, "drift": drift, "fatal": fatal,
           "shown": shown, "artifact": artifact_path, "tiers": tiers}
    print(json.dumps(out, indent=1))
    return 0 if out["ok"] else 2


def main():
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="command", required=True)
    p_run = sub.add_parser("run")
    p_run.add_argument("--tiers", default="100k,250k")
    p_run.add_argument("--reps", type=int, default=2)
    p_run.add_argument("--arms", default=",".join(ARMS))
    p_run.add_argument("--out", default=os.path.join(PIPE_CRATE, "results"))
    p_run.add_argument("--budget-s", type=float, default=0)
    p_run.add_argument("--host", default="device")
    p_run.add_argument("--resume", action="store_true")
    p_run.add_argument("--text", action="store_true")
    p_verify = sub.add_parser("verify")
    p_verify.add_argument("--artifact", default=os.path.join(PIPE_CRATE, "results", "pipeline.json"))
    p_verify.add_argument("--tiers", default="100k,250k")
    p_verify.add_argument("--out", default=os.path.join(os.path.expanduser("~"), "busty-pipeline"))
    p_verify.add_argument("--text", action="store_true")
    p_merge = sub.add_parser("merge")
    p_merge.add_argument("--artifacts", required=True)
    p_merge.add_argument("--out", default=os.path.join(PIPE_CRATE, "results"))
    p_render = sub.add_parser("render")
    p_render.add_argument("--artifact", default=os.path.join(PIPE_CRATE, "results", "pipeline.json"))
    p_render.add_argument("--text", action="store_true")
    args = parser.parse_args()

    if args.command == "run":
        tiers = [t.strip() for t in args.tiers.split(",") if t.strip()]
        if not tiers:
            raise SystemExit("--tiers resolved to nothing: an empty plan must not pass")
        arms = [a for a in args.arms.split(",") if a.strip()]
        unknown = [a for a in arms if a not in ARMS]
        if unknown:
            raise SystemExit("unknown arms: %s" % unknown)
        artifact, code = run(tiers, args.reps, args.out, args.budget_s, args.host,
                             arms, resume=args.resume)
        raise SystemExit(code)
    if args.command == "merge":
        raise SystemExit(merge([p for p in args.artifacts.split(",") if p.strip()], args.out))
    if args.command == "verify":
        tiers = [t.strip() for t in args.tiers.split(",") if t.strip()]
        if not tiers:
            raise SystemExit("--tiers resolved to nothing: an empty plan must not pass")
        raise SystemExit(verify(args.artifact, tiers, args.out))
    if args.command == "render":
        data = read_json(args.artifact)
        print(render_block(data), end="")
        return 0
    return 2


if __name__ == "__main__":
    sys.exit(main())
