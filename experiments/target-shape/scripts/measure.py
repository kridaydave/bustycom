#!/usr/bin/env python3
"""Measure the streaming front half stage by stage, as a process.

Every number this repository published for the store is one process's peak for
one shape (``experiments/store-peak``). A composed pipeline is not one process:
the front half parses, lowers and writes, and then a separate pass feeds the
bundle to a backend stand-in. So this driver measures **each stage as its own
process**, records ``ru_maxrss`` from ``wait4`` beside the 10 ms whole-tree
``Pss`` curve, and reports the peak of each stage and the max over stages —
because the max, not the sum, is what a budget spends.

Stages, per tier, per rep:

  front-stream   parse + lower + store + bundle, dropping each file before the next
  front-batch    the same bytes, holding every item's block until the crate is done
  read-pread     walk the bundle with one index entry read at a time
  read-hold      walk it holding the whole index, the shape ``worker::read`` uses

Equivalence is checked in the same run and recorded in the artifact: the two
front arms must write byte-identical bundles, the two ingest paths must produce
one store digest, and ``target-shape verify`` must match every row of the bundle
against the store it came from.

One JSON object on stdout, also written to ``<out>/peak.json``. Exit 0 when every
row was measured and every check passed, 2 when a row is missing or a check
failed, 3 when the wall budget ran out.

  ./scripts/measure.py run --tiers 250k --out experiments/target-shape/results
  ./scripts/measure.py run --tiers 1m --reps 1 --out /root/out
  ./scripts/measure.py render --artifact experiments/target-shape/results/peak.json --text
"""

import argparse
import ctypes
import gc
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

CRATE = os.path.join(ROOT, "experiments", "target-shape")
FLAT_CRATE = os.path.join(ROOT, "experiments", "flat-store")
BIN = os.path.join(CRATE, "target", "release", "target-shape")
FLAT_BIN = os.path.join(FLAT_CRATE, "target", "release", "flat_ingest")
SAMPLE_INTERVAL_S = 0.010
MIB = float(2 ** 20)
# A rung that generated fewer bytes than this is a failed fixture, not a crate.
MIN_SOURCE_BYTES = 1000
# The published rows this artifact is read against, and where each came from.
STORE_PEAK_FOLDED_MIB = 168.6      # experiments/store-peak/peak.json, 1M folded
STORE_PEAK_PATH_ROW_MIB = 220.8    # the same run, path row per node
# The map's field is named `pre_codegen_peak_mb` but it is kB / 1024, so the
# basis is MiB: a ratio against this prototype's MiB peak divides MiB by MiB.
RUSTC_PRECODEGEN_MIB = 6093.5      # experiments/frontend-1m/map.json `pre_codegen_peak_mb`
RUSTC_PEAK_MIB = (8318.6, 8509.6)  # experiments/1m-baseline
BAR_MIB = (831.9, 851.0)           # a tenth of the rustc 1M peak (claim-ledger PG-2)
TARGET_MB = 150.0                  # the internal target, not the bar
STAGES = (("front-stream", "front"), ("front-batch", "front"),
          ("read-pread", "read"), ("read-hold", "read"))
# Not part of the design's peak: the published ingest's own process, run through
# the same instrument, because it keeps an audit this front half drops and the
# difference is large enough that a reader comparing against `store-peak`'s
# 168.6 MiB would otherwise read it as this prototype beating the store.
COMPARISON_STAGES = (("store-audited", "ingest"),)


def trim():
    """Give the fixture's text back to the OS before the next fork.

    `exec.run` forks from this driver, and `ru_maxrss` keeps the pre-exec image's
    high-water mark, so a driver still holding one tier's source text (25 MB at
    1M in the largest strings) sets a floor above a short stage's own peak. The
    read pass is such a stage: its maxrss read the driver until this existed.
    """
    gc.collect()
    try:
        ctypes.CDLL("libc.so.6").malloc_trim(0)
    except (OSError, AttributeError):
        pass


def driver_rss_mib():
    try:
        with open("/proc/self/status") as handle:
            for line in handle:
                if line.startswith("VmRSS:"):
                    return round(mib_of_kb(int(line.split()[1])), 3)
    except OSError:
        pass
    return None


def mib_of_kb(kb):
    return kb / 1024.0


def lines_for(name):
    """`250k` is 250,000 lines and `1m` is 1,000,000, as `scripts/store_peak.py`
    reads them, so a rung outside `fixtures/tiers.json` still has one meaning."""
    name = name.strip()
    if not name:
        return None
    if name.endswith("k") and name[:-1].isdigit():
        return int(name[:-1]) * 1000
    if name.endswith("m") and name[:-1].isdigit():
        return int(name[:-1]) * 1000000
    if name.isdigit():
        return int(name)
    return None


def build():
    for crate, package in ((FLAT_CRATE, None), (CRATE, None)):
        done = subprocess.run(
            ["cargo", "build", "--release", "--offline"],
            cwd=crate, capture_output=True, text=True)
        if done.returncode != 0:
            raise SystemExit("cargo build failed in %s:\n%s" % (crate, (done.stderr or "")[-3000:]))
    if not os.path.exists(BIN):
        raise SystemExit("no binary at %s" % BIN)


def tree_digest(directory):
    """The fixture digest the rest of the repository uses: every `.rs` file, in
    path order, through two `sha256sum`s."""
    listing = subprocess.run(
        ["bash", "-c", "find . -name '*.rs' | LC_ALL=C sort | xargs sha256sum | sha256sum"],
        cwd=directory, capture_output=True, text=True)
    return listing.stdout.split()[0] if listing.stdout else ""


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def fork_floor_now(reps=2):
    """The floor of the *next* fork: `/bin/true` down the same path, right now."""
    seen = []
    for _ in range(reps):
        rec = ex.run(["/bin/true"], cwd=ROOT, timeout=60, monitor_tree=True,
                     rss_interval_s=SAMPLE_INTERVAL_S, series_path=None)
        if rec.get("maxrss_kb"):
            seen.append(rec["maxrss_kb"])
    return min(seen) if seen else None


def run_stage(stage, cmd, series_path):
    trim()
    floor_kb = fork_floor_now()
    rec = ex.run(cmd, cwd=ROOT, timeout=3600, monitor_tree=True,
                 rss_interval_s=SAMPLE_INTERVAL_S, rss_keep=4_000_000,
                 series_path=series_path, capture_head=1 << 20)
    payload = None
    text = (rec.get("stdout_head") or "").strip()
    if text:
        try:
            payload = json.loads(text)
        except json.JSONDecodeError:
            payload = None
    rec["floor_kb"] = floor_kb
    return rec, payload


def store_digests_agree(stream, audited):
    """Two digests, both present, equal. A missing one is a failed check: the
    gate used to read `stream != audited`, which is false when both are `None`."""
    return bool(stream) and bool(audited) and stream == audited


def bundle_digests_agree(a, b):
    return bool(a) and bool(b) and a == b


def committed_bundle_sha(artifact, tier):
    for row in artifact.get("rows") or []:
        if row.get("tier") == tier and row.get("stage") == "check-bundles-identical":
            return row.get("bundle_sha256")
    return None


def committed_store_sha(artifact, tier):
    for row in artifact.get("rows") or []:
        if row.get("tier") == tier and row.get("stage") == "check-store-digest":
            return row.get("stream")
    return None


def verify(artifact_path, tiers, out_dir, budget_s=None):
    """Re-derive the committed fingerprints: the tree, the store and the bundle.

    Process peaks move with the host, so they are shown beside the committed ones
    and never compared. A digest that moves means the committed rows no longer
    describe this tree, and the drift names the field.
    """
    artifact = json.load(open(artifact_path))
    build()
    os.makedirs(out_dir, exist_ok=True)
    drift, fatal, shown = [], [], []
    known = {t["name"]: int(t["lines"]) for t in fixture.definitions(ROOT)["tiers"]}
    for name in tiers:
        recorded = (artifact.get("fixtures") or {}).get(name)
        if not recorded:
            drift.append("tier %s: in the artifact, not regenerated by this run" % name)
            continue
        if name in known:
            gen = fixture.generate(ROOT, name)
        else:
            want = lines_for(name)
            if not want:
                fatal.append("%s: not a tier and not a line count" % name)
                continue
            gen = fixture.generate(ROOT, None, lines=want)
        digest = tree_digest(gen["dir"])
        if digest != recorded.get("sha256"):
            drift.append("tier %s.sha256: measured %s, artifact recorded %s"
                         % (name, digest, recorded.get("sha256")))
            continue
        work = os.path.join(out_dir, "verify", name)
        os.makedirs(work, exist_ok=True)
        bundle = os.path.join(work, "stream.bundle")
        rec, payload = run_stage("verify-front", [
            BIN, "front", "--root", gen["dir"], "--bundle-out", bundle,
            "--mode", "stream", "--shape", "folded", "--compact"], None)
        if not payload:
            fatal.append("%s: the front half wrote no JSON" % name)
            continue
        vmhwm = (payload or {}).get("vmhwm_kb")
        peak = mib_of_kb(vmhwm) if vmhwm else None
        shown.append({"tier": name, "process_peak_mib": round(peak, 3) if peak else None,
                      "instrument": "VmHWM, not compared: process peaks move with the host"})
        expected = [r for r in artifact["rows"]
                    if r.get("tier") == name and r.get("stage") == "front-stream"]
        if expected:
            want = expected[0]["payload"]
            for field in ("items", "bundle_bytes", "index_bytes", "block_bytes",
                          "max_block_bytes", "store_reserved_bytes", "store_payload_bytes",
                          "store_defs", "store_hir", "store_bodies", "store_stmts",
                          "store_locals", "store_scopes"):
                if want.get(field) != payload.get(field):
                    drift.append("%s/%s: measured %s, artifact recorded %s"
                                 % (name, field, payload.get(field), want.get(field)))
        bundle_sha = sha256_file(bundle)
        recorded_bundle = committed_bundle_sha(artifact, name)
        if recorded_bundle and bundle_sha != recorded_bundle:
            drift.append("%s/bundle_sha256: measured %s, artifact recorded %s"
                         % (name, bundle_sha, recorded_bundle))
        rec, payload = run_stage("verify-audited", [
            BIN, "digest", "--root", gen["dir"], "--shape", "folded", "--audited",
            "--compact"], None)
        audited = (payload or {}).get("store_sha256")
        recorded_store = committed_store_sha(artifact, name)
        if recorded_store and audited != recorded_store:
            drift.append("%s/store_sha256: measured %s, artifact recorded %s"
                         % (name, audited, recorded_store))
        rec, payload = run_stage("verify-rows", [
            BIN, "verify", "--root", gen["dir"], "--bundle", bundle,
            "--shape", "folded", "--compact"], None)
        if not payload or payload.get("ok") is not True:
            drift.append("%s: the bundle does not match the store row for row" % name)
    ok = not drift and not fatal
    return {"ok": ok, "drift": drift, "fatal": fatal, "peaks_shown_not_compared": shown}


def self_check():
    """The three equivalence gates, each asked to fail on an empty subject.

    A gate reads a subject that can be missing — two digests that were never
    computed, a bundle that was never written, a verify pass over zero items —
    and a comparison of two `None`s is false, which is a pass. This exercises
    each predicate with a missing subject and requires a failure. It runs on
    every `run` and its result goes in the verdict.
    """
    worse = []
    if store_digests_agree(None, None):
        worse.append("the store-digest gate passes when neither digest was computed")
    if store_digests_agree("abc", None):
        worse.append("the store-digest gate passes with one digest missing")
    if store_digests_agree("abc", "abd"):
        worse.append("the store-digest gate passes on two different digests")
    if bundle_digests_agree(None, None):
        worse.append("the bundle gate passes when neither arm wrote a bundle")
    if bundle_digests_agree("", ""):
        worse.append("the bundle gate passes on two empty digests")
    if not store_digests_agree("abc", "abc"):
        worse.append("the store-digest gate fails on two equal digests")
    return {"ok": not worse, "problems": worse}


def floor(reps=3):
    """`exec.run` forks, so `ru_maxrss` starts at this driver's own resident set.
    `/bin/true` down the same path in the same session is that floor: reported
    beside every peak, never subtracted from it."""
    seen = []
    for _ in range(reps):
        rec = ex.run(["/bin/true"], cwd=ROOT, timeout=60, monitor_tree=True,
                     rss_interval_s=SAMPLE_INTERVAL_S, series_path=None)
        if rec.get("maxrss_kb"):
            seen.append(rec["maxrss_kb"])
    if not seen:
        return {"mib": None, "maxrss_kb_range": None, "reps": 0,
                "instrument": "/bin/true through the same fork+wait4 path"}
    return {"mib": round(mib_of_kb(statistics.median(seen)), 3),
            "maxrss_kb_range": [min(seen), max(seen)],
            "reps": len(seen),
            "instrument": "/bin/true through the same fork+wait4 path"}


def measure(tiers, reps, out_dir, budget_s, host_label):
    os.makedirs(out_dir, exist_ok=True)
    series_dir = os.path.join(out_dir, "rss")
    os.makedirs(series_dir, exist_ok=True)
    build()
    fork_floor = floor()
    rows, fixtures, problems = [], {}, []
    deadline = time.time() + budget_s if budget_s else None
    floor_kb = (fork_floor.get("maxrss_kb_range") or [None])[0]
    known = {t["name"]: int(t["lines"]) for t in fixture.definitions(ROOT)["tiers"]}

    for name in tiers:
        if name in known:
            gen = fixture.generate(ROOT, name)
        else:
            want = lines_for(name)
            if not want:
                problems.append("%s: not a tier and not a line count" % name)
                continue
            gen = fixture.generate(ROOT, None, lines=want)
        size = sum(os.path.getsize(os.path.join(dp, fn))
                   for dp, _, fns in os.walk(gen["dir"]) for fn in fns)
        digest = tree_digest(gen["dir"])
        fixtures[name] = {"lines": gen["lines"], "files": gen["files"], "bytes": size,
                          "sha256": digest, "generator_sha256": gen["sha256"],
                          "dir": gen["dir"], "host": host_label}
        if size < MIN_SOURCE_BYTES:
            problems.append("%s: the fixture wrote %d B of source, under the %d B a "
                            "measurement needs" % (name, size, MIN_SOURCE_BYTES))
            continue
        if gen["files"] <= 0:
            problems.append("%s: the fixture wrote no files" % name)
            continue
        if gen["lines"] <= 0:
            problems.append("%s: the fixture resolved to zero lines" % name)
            continue

        trim()
        for rep in range(1, reps + 1):
            if deadline and time.time() > deadline:
                return rows, fixtures, problems, "budget", fork_floor
            work = os.path.join(out_dir, "work", name, "rep%d" % rep)
            os.makedirs(work, exist_ok=True)
            built = {}
            for stage, kind in STAGES + COMPARISON_STAGES:
                if deadline and time.time() > deadline:
                    return rows, fixtures, problems, "budget", fork_floor
                series = os.path.join(series_dir, "%s-%s-rep%d.csv" % (name, stage, rep))
                if kind == "ingest":
                    cmd = [FLAT_BIN, gen["dir"], "--shape", "folded"]
                elif kind == "front":
                    mode = "stream" if stage == "front-stream" else "batch"
                    bundle = os.path.join(work, mode + ".bundle")
                    cmd = [BIN, "front", "--root", gen["dir"], "--bundle-out", bundle,
                           "--mode", mode, "--shape", "folded", "--compact"]
                else:
                    index = "pread" if stage == "read-pread" else "hold"
                    cmd = [BIN, "read", "--bundle", built.get("front-stream"),
                           "--index", index, "--compact"]
                rec, payload = run_stage(stage, cmd, series)
                maxrss = rec.get("maxrss_kb")
                vmhwm = (payload or {}).get("vmhwm_kb")
                row = {
                    "tier": name,
                    "lines": gen["lines"],
                    "stage": stage,
                    "rep": rep,
                    "host": host_label,
                    # The stage's own high-water: VmHWM resets at exec, so no
                    # driver image rides on it. ru_maxrss is exact for the
                    # process but keeps the pre-exec image's mark, which is why
                    # it can only be read beside a floor.
                    "process_peak": {"mib": round(mib_of_kb(vmhwm), 3) if vmhwm else None,
                                     "vmhwm_kb": vmhwm,
                                     "instrument": "VmHWM from /proc/self/status at exit, "
                                                   "kB/1024: this process's own high-water"},
                    "maxrss": {"mib": round(mib_of_kb(maxrss), 3) if maxrss else None,
                               "maxrss_kb": maxrss,
                               "fork_floor_mib": round(mib_of_kb(rec["floor_kb"]), 3)
                               if rec.get("floor_kb") else None,
                               "instrument": "wait4 ru_maxrss, kB/1024: exact for the process, "
                                             "and floors at the driver's resident set at fork"},
                    "tree_pss": {"peak_mib": round(mib_of_kb(rec["tree_pss_kb"]), 3)
                                 if rec.get("tree_pss_kb") else None,
                                 "peak_kb": rec.get("tree_pss_kb"),
                                 "samples": rec.get("pss_samples"),
                                 "interval_s": rec.get("rss_interval_s"),
                                 "series": rec.get("rss_series_path")},
                    "wall_ms": rec.get("wall_ms"),
                    "exit": rec.get("exit"),
                    "payload": payload,
                    "fixture_sha256": digest,
                }
                if kind == "ingest" and payload:
                    # flat_ingest reports its own VmHWM as `peak_rss_kb`.
                    row["process_peak"] = {"mib": round(mib_of_kb(payload["peak_rss_kb"]), 3),
                                           "vmhwm_kb": payload["peak_rss_kb"],
                                           "instrument": "the store's own VmHWM, printed by "
                                                         "flat_ingest as peak_rss_kb"}
                rows.append(row)
                if stage == "front-stream":
                    built["front-stream"] = os.path.join(work, "stream.bundle")
                if stage == "front-batch":
                    built["front-batch"] = os.path.join(work, "batch.bundle")
                if rec.get("exit") != 0 or not payload:
                    problems.append("%s/%s rep%d exited %s" % (
                        name, stage, rep, rec.get("exit")))

            # Equivalence, in the same run: the two arms' bundles, and the two
            # ingest paths' store images.
            a, b = built.get("front-stream"), built.get("front-batch")
            if a and b:
                same = bundle_digests_agree(sha256_file(a), sha256_file(b))
                rows.append({"tier": name, "stage": "check-bundles-identical", "rep": rep,
                             "host": host_label, "lines": gen["lines"],
                             "equal": same, "bundle_sha256": sha256_file(a)})
                if not same:
                    problems.append("%s: the stream and batch arms wrote different bundles" % name)
            store_image = os.path.join(work, "stream.store")
            rec, payload = run_stage("store-image", [
                BIN, "digest", "--root", gen["dir"], "--shape", "folded", "--compact"], None)
            stream_digest = (payload or {}).get("store_sha256")
            rec, payload = run_stage("store-image-audited", [
                BIN, "digest", "--root", gen["dir"], "--shape", "folded", "--audited",
                "--compact"], None)
            audited_digest = (payload or {}).get("store_sha256")
            rows.append({"tier": name, "stage": "check-store-digest", "rep": rep,
                         "host": host_label, "lines": gen["lines"],
                         "stream": stream_digest, "audited": audited_digest,
                         "equal": store_digests_agree(stream_digest, audited_digest)})
            if not store_digests_agree(stream_digest, audited_digest):
                problems.append("%s: the store digest check failed (%s against %s)"
                                % (name, stream_digest, audited_digest))
            rec, payload = run_stage("verify", [
                BIN, "verify", "--root", gen["dir"], "--bundle", a,
                "--shape", "folded", "--compact"], None)
            rows.append({"tier": name, "stage": "check-rows", "rep": rep,
                         "host": host_label, "lines": gen["lines"], "report": payload,
                         "ok": (payload or {}).get("ok") is True})
            if (payload or {}).get("ok") is not True:
                problems.append("%s: the bundle does not match the store row for row" % name)

    return rows, fixtures, problems, None, fork_floor


def summarize(rows, fixtures, metadata, problems):
    """Medians per (tier, stage), the composed and batch peaks, and the slope.

    A row's peak is the stage's own `VmHWM`, which resets at `exec`; `ru_maxrss`
    is carried beside it with the fork floor it ran on, so a reader can see both
    bases and the one case where they disagree (a stage smaller than the driver).
    """

    def peaks(tier, stage, basis="process"):
        out = []
        for r in rows:
            if r.get("tier") != tier or r.get("stage") != stage:
                continue
            key = "process_peak" if basis == "process" else "maxrss"
            value = (r.get(key) or {}).get("mib")
            if value is not None:
                out.append(value)
        return out

    per_rung = []
    for tier in fixtures:
        stages, maxrss, floors = {}, {}, []
        for stage, _ in STAGES + COMPARISON_STAGES:
            got = peaks(tier, stage)
            if got:
                stages[stage] = round(statistics.median(got), 3)
            raw = peaks(tier, stage, "maxrss")
            if raw:
                maxrss[stage] = round(statistics.median(raw), 3)
            for r in rows:
                if r.get("tier") == tier and r.get("stage") == stage:
                    floor = (r.get("maxrss") or {}).get("fork_floor_mib")
                    if floor:
                        floors.append(floor)
        store = None
        for r in rows:
            payload = r.get("payload") or {}
            if r.get("tier") == tier and r.get("stage") == "front-stream" and payload:
                store = payload.get("store_reserved_bytes")
        overhead = None
        if stages.get("front-stream") and store:
            overhead = round(stages["front-stream"] - store / MIB, 3)
        # The streaming design's peak is the max over its own stages; the batch
        # arm is not one of them, it is the whole-crate shape the removal
        # replaces, measured in the same session so the difference is one run's
        # two processes rather than two sessions' numbers.
        composed = [stages[stage] for stage in ("front-stream", "read-pread")
                    if stage in stages]
        batch = [stages[stage] for stage in ("front-batch", "read-pread")
                 if stage in stages]
        batch_peak = max(batch) if batch else None
        composed_peak = max(composed) if composed else None
        per_rung.append({
            "tier": tier,
            "lines": fixtures[tier]["lines"],
            "files": fixtures[tier]["files"],
            "source_bytes": fixtures[tier]["bytes"],
            "host": fixtures[tier]["host"],
            "stages_mib": stages,
            "stages_maxrss_mib": maxrss,
            "fork_floor_mib": round(max(floors), 3) if floors else None,
            "max_over_stages_mib": composed_peak,
            "batch_peak_mib": round(batch_peak, 3) if batch_peak else None,
            "holding_cost_mib": round(batch_peak - composed_peak, 3)
            if batch_peak and composed_peak else None,
            "store_reserved_mb": round(store / 1e6, 3) if store else None,
            "store_audited_mib": stages.get("store-audited"),
            "audit_cost_mib": round(stages["store-audited"] - stages["front-stream"], 3)
            if stages.get("store-audited") and stages.get("front-stream") else None,
            "front_minus_store_mib": overhead,
            # The non-store term as a share of the composed peak: the term the
            # prose is about, rendered rather than typed.
            "front_minus_store_share_pct": round(100.0 * overhead / composed_peak, 2)
            if overhead is not None and composed_peak else None,
            "bundle_bytes": _payload(rows, tier, "front-stream", "bundle_bytes"),
            "index_bytes": _payload(rows, tier, "front-stream", "index_bytes"),
            "items": _payload(rows, tier, "front-stream", "items"),
            "bodies": _payload(rows, tier, "front-stream", "bundle_bodies"),
            "hir_rows": _payload(rows, tier, "front-stream", "store_hir"),
            "max_block_bytes": _payload(rows, tier, "front-stream", "max_block_bytes"),
            "held_block_bytes": _payload(rows, tier, "front-batch", "held_block_bytes"),
            "index_held_bytes": _payload(rows, tier, "read-hold", "index_held_bytes"),
            "rows_agree": _payload(rows, tier, "front-stream", "rows_agree_with_store"),
            "store_misgrouped_nodes": _rows_checked(rows, tier, "store_misgrouped_nodes"),
        })

    # The slope of the composed-peak curve, and the residual of the same
    # least-squares model refitted on every rung below the last and asked to
    # predict it: a fit is printed beside the row it is used with, never alone.
    points = [(r["lines"] / 1e6, r["max_over_stages_mib"]) for r in per_rung
              if r["max_over_stages_mib"]]
    slope = intercept = residual = None
    if len(points) >= 2:
        slope, intercept = least_squares(points)
        if len(points) >= 3:
            fit_slope, fit_intercept = least_squares(points[:-1])
            predicted = fit_slope * points[-1][0] + fit_intercept
            residual = round((predicted / points[-1][1] - 1) * 100, 3)
    return {
        "per_rung": per_rung,
        "peak_per_mloc_mib": round(slope, 3) if slope is not None else None,
        "intercept_mib": round(intercept, 3) if intercept is not None else None,
        "held_out_residual_pct": residual,
        "comparison": comparison(per_rung),
        "problems": problems,
    }


def _payload(rows, tier, stage, key):
    for r in rows:
        if r.get("tier") == tier and r.get("stage") == stage:
            payload = r.get("payload") or {}
            if key in payload:
                return payload[key]
    return None


def _rows_checked(rows, tier, key):
    for r in rows:
        if r.get("tier") == tier and r.get("stage") == "check-rows":
            report = r.get("report") or {}
            if key in report:
                return report[key]
    return None


def least_squares(points):
    n = len(points)
    sx = sum(x for x, _ in points)
    sy = sum(y for _, y in points)
    sxx = sum(x * x for x, _ in points)
    sxy = sum(x * y for x, y in points)
    denominator = n * sxx - sx * sx
    if denominator == 0:
        return 0.0, sy / n
    slope = (n * sxy - sx * sy) / denominator
    return slope, (sy - slope * sx) / n


def comparison(per_rung):
    """The table a reader acts on, every cell an operand with its basis."""
    biggest = None
    for rung in per_rung:
        if rung.get("max_over_stages_mib") is not None:
            if biggest is None or rung["lines"] > biggest["lines"]:
                biggest = rung
    if biggest is None:
        return None
    peak = biggest["max_over_stages_mib"]
    stages = biggest["stages_mib"]
    store_mib = STORE_PEAK_FOLDED_MIB
    return {
        "tier": biggest["tier"],
        "lines": biggest["lines"],
        "max_over_stages_mib": peak,
        "front_stage_mib": stages.get("front-stream"),
        "read_stage_mib": stages.get("read-pread"),
        "read_stage_index_held_mib": stages.get("read-hold"),
        "index_held_bytes": biggest.get("index_held_bytes") or 0,
        "batch_stage_mib": stages.get("front-batch"),
        "store_alone_mib": store_mib,
        "peak_minus_store_mib": round(peak - store_mib, 3),
        "rustc_pre_codegen_mib": RUSTC_PRECODEGEN_MIB,
        "rustc_peak_mib": list(RUSTC_PEAK_MIB),
        "bar_mib": list(BAR_MIB),
        "target_mb": TARGET_MB,
        "under_the_bar_x": [round(BAR_MIB[0] / peak, 2), round(BAR_MIB[1] / peak, 2)],
        # MiB over MiB: the map's reference set is kB / 1024, the same basis as
        # this prototype's peak, so nothing is converted here. The 1.048576
        # conversion belongs to the 150 MB target, which is stated in decimal MB.
        "under_rustc_pre_codegen_x": round(RUSTC_PRECODEGEN_MIB / peak, 2),
        "of_the_target_pct": round(peak * MIB / 1e6 / TARGET_MB * 100, 2),
        "store_share_of_peak_pct": round(store_mib / peak * 100, 2),
    }


ONE_RUNG_BASIS = ("rustc was measured at 1,000,000 lines and nowhere else, so every "
                  "cell that divides by it is a reference point for that rung")


def render(artifact, text=False):
    """The README block, rendered from the artifact and only from it."""
    summary = artifact["summary"]
    cmp = summary["comparison"]
    rung = [r for r in summary["per_rung"] if r["tier"] == cmp["tier"]][0]
    stages = rung["stages_mib"]
    raw = rung.get("stages_maxrss_mib") or {}
    lines = []
    lines.append("Every figure below is a field of `results/peak.json`, rendered by "
                 "`scripts/measure.py render` and re-derived by `scripts/check_render.py`.")
    lines.append("")
    lines.append("| rung | host | lines | store arenas (MB) | front half (MiB) | "
                 "read pass (MiB) | composed peak (MiB) | batch peak (MiB) | "
                 "holding the crate costs (MiB) |")
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|---:|")
    for entry in summary["per_rung"]:
        own = entry["stages_mib"]
        lines.append("| %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
            tier_label(entry["tier"]), entry["host"], thousands(entry["lines"]),
            fmt(entry["store_reserved_mb"]), fmt(own.get("front-stream")),
            fmt(own.get("read-pread")), fmt(entry["max_over_stages_mib"]),
            fmt(entry.get("batch_peak_mib")), fmt(entry.get("holding_cost_mib"))))
    lines.append("")
    lines.append("`composed peak` is the max over the streaming design's own stages — the "
                 "front half, then the read pass — because that is what a budget spends. "
                 "`batch peak` is the same pipeline holding every item's block until the "
                 "crate is lowered, which is the whole-crate shape the removal replaces; "
                 "`holding the crate costs` is that peak minus the composed one.")
    lines.append("")
    lines.append("| rung | files | items | HIR rows | bodies | bundle (MB) | index (MB) | "
                 "largest block (B) | store HIR rows grouped under the previous item |")
    lines.append("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    for entry in summary["per_rung"]:
        lines.append("| %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
            tier_label(entry["tier"]), thousands(entry.get("files")),
            thousands(entry.get("items")),
            thousands(entry.get("hir_rows")),
            thousands(entry.get("bodies")),
            fmt(round((entry.get("bundle_bytes") or 0) / 1e6, 2), 2),
            fmt(round((entry.get("index_bytes") or 0) / 1e6, 2), 2),
            thousands(entry.get("max_block_bytes")),
            thousands(entry.get("store_misgrouped_nodes"))))
    lines.append("")
    lines.append("| stage at %s | process peak (MiB) | `ru_maxrss` (MiB) | what it holds |"
                 % tier_label(cmp["tier"]))
    lines.append("|---|---:|---:|---|")
    lines.append("| front half, stream (`front --mode stream`) | %s | %s | the store, one file's "
                 "rows, one block |" % (fmt(stages.get("front-stream")),
                                         fmt(raw.get("front-stream"))))
    lines.append("| front half, batch (`front --mode batch`) | %s | %s | the same rows and "
                 "every block held to the end |" % (fmt(stages.get("front-batch")),
                                                     fmt(raw.get("front-batch"))))
    lines.append("| read pass, one entry a time (`read --index pread`) | %s | %s | header, one "
                 "entry, one block, one backend |" % (fmt(stages.get("read-pread")),
                                                       fmt(raw.get("read-pread"))))
    lines.append("| read pass, whole index (`read --index hold`) | %s | %s | the same plus %s B "
                 "of index |" % (fmt(stages.get("read-hold")), fmt(raw.get("read-hold")),
                                 thousands(cmp.get("index_held_bytes") or 0)))
    lines.append("")
    lines.append("`process peak` is this process's own `VmHWM`, which resets at `exec`; "
                 "`ru_maxrss` is printed beside it because it is the basis every rustc peak in "
                 "this repository uses, and it retains the driver's resident set at fork — the "
                 "floor measured on these forks was %s MiB. Every row whose two bases agree is a "
                 "row where the stage's own peak is above the floor." % fmt(rung.get("fork_floor_mib")))
    lines.append("")
    if cmp["lines"] < 1000000:
        lines.append("The rungs above are the curve, not the bar: every denominator in the "
                     "comparison table (the store alone, rustc's pre-codegen set, the 150 MB "
                     "target, the 832–851 MiB bar) is a 1,000,000-line reading, so that table "
                     "is rendered only from the 1M rung.")
        return "\n".join(lines)
    lines.append("| against | value | operands |")
    lines.append("|---|---:|---|")
    lines.append("| this prototype's composed peak at %s | %s MiB | peak of %s MiB front "
                 "and %s MiB read |" % (tier_label(cmp["tier"]),
                                         fmt(cmp["max_over_stages_mib"]),
                                         fmt(stages.get("front-stream")),
                                         fmt(stages.get("read-pread"))))
    lines.append("| the whole-crate arm, same run | %s MiB | peak of `front --mode batch` and "
                 "the read pass |" % fmt(cmp["batch_stage_mib"]))
    lines.append("| the store's own process, published path, same run | %s MiB | `flat_ingest`, "
                 "which keeps the ingest's row-for-row audit |" % fmt(rung.get("store_audited_mib")))
    lines.append("| the audit this front half drops | %s MiB | %s − %s (MiB both sides) |" % (
        fmt(rung.get("audit_cost_mib")), fmt(rung.get("store_audited_mib")),
        fmt(stages.get("front-stream"))))
    lines.append("| the store's published process peak, another session | %s MiB | "
                 "`experiments/store-peak/peak.json`, 1M folded, on a loaded device: most of "
                 "its gap to the arenas is the same audit |" % fmt(cmp["store_alone_mib"]))
    lines.append("| rustc's pre-codegen resident set | %s MiB | `experiments/frontend-1m/map.json` "
                 "`pre_codegen_peak_mb`, which is kB ÷ 1024 |" % fmt(cmp["rustc_pre_codegen_mib"]))
    lines.append("| under rustc's pre-codegen set | %s× | %s MiB ÷ %s MiB (MiB both sides: the "
                 "same kB ÷ 1024 basis as this prototype's peak) |"
                 % (fmt_x(cmp["under_rustc_pre_codegen_x"]),
                    fmt(cmp["rustc_pre_codegen_mib"]),
                    fmt(cmp["max_over_stages_mib"], places=3)))
    lines.append("| the 150 MB internal target | %s%% of it | %s MB ÷ 150.0 MB (decimal MB both "
                 "sides: the peak converted) |" % (
                     fmt(cmp["of_the_target_pct"]),
                     fmt(round(cmp["max_over_stages_mib"] * MIB / 1e6, 2))))
    lines.append("| the 832–851 MiB bar (a tenth of rustc's 1M peak) | %s× under | %s MiB ÷ %s MiB "
                 "and %s MiB ÷ %s MiB |" % (
                     fmt_x(cmp["under_the_bar_x"]), fmt(BAR_MIB[0]),
                     fmt(cmp["max_over_stages_mib"], places=3), fmt(BAR_MIB[1]),
                     fmt(cmp["max_over_stages_mib"], places=3)))
    lines.append("")
    lines.append(ONE_RUNG_BASIS + ".")
    lines.append("")
    if summary.get("peak_per_mloc_mib") is not None:
        sentence = ("The composed-peak curve is %s MiB per MLOC with a %s MiB intercept"
                    % (fmt(summary["peak_per_mloc_mib"]), fmt(summary["intercept_mib"])))
        residual = summary.get("held_out_residual_pct")
        if residual is not None:
            hosts = {r["host"] for r in summary["per_rung"]}
            sentence += (", and the same fit taken on every rung below the top predicts the "
                         "top one to %s%%" % fmt(residual, places=2))
            if len(hosts) > 1:
                sentence += (" — a fit on the %s rungs asked to predict a %s one, which is "
                             "printed as the cross-host extrapolation it is"
                             % (", ".join(sorted(hosts - {summary["per_rung"][-1]["host"]})),
                                summary["per_rung"][-1]["host"]))
        lines.append(sentence + ".")
        lines.append("")
    non_store = [r for r in summary["per_rung"]
                 if r.get("front_minus_store_mib") is not None
                 and r.get("front_minus_store_share_pct") is not None]
    if non_store:
        lines.append("The non-store term — the composed peak minus the store's reserved arenas, "
                     "`front_minus_store_mib` — is %s at %s, which is %s of that rung's "
                     "composed peak (`front_minus_store_share_pct`)." % (
                         _and([fmt(r["front_minus_store_mib"]) + " MiB" for r in non_store]),
                         _and([tier_label(r["tier"]) for r in non_store]),
                         _and([fmt(r["front_minus_store_share_pct"]) + "%" for r in non_store])))
        lines.append("")
    return "\n".join(lines)


def _unique(items):
    seen, out = set(), []
    for item in items:
        if item not in seen:
            seen.add(item)
            out.append(item)
    return out


def _and(items):
    if len(items) < 2:
        return "".join(items)
    return ", ".join(items[:-1]) + " and " + items[-1]


def tier_label(tier):
    return {"1m": "1M", "500k": "500k", "250k": "250k", "100k": "100k", "10k": "10k"}.get(tier, tier)


def _bundle_bodies(rung):
    return rung.get("bodies")


def cmp_index(cmp):
    return cmp.get("index_held_bytes") or 0


def fmt(value, places=1):
    if value is None:
        return "—"
    return "{:,.{p}f}".format(value, p=places)


def fmt_x(value):
    if isinstance(value, (list, tuple)):
        return "–".join("{:,.2f}".format(v) for v in value)
    return "{:,.2f}".format(value)


def thousands(value):
    if value is None:
        return "—"
    return "{:,}".format(int(value))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command")
    run = sub.add_parser("run")
    run.add_argument("--tiers", default="250k")
    run.add_argument("--reps", type=int, default=2)
    run.add_argument("--out", default=os.path.join(CRATE, "results"))
    run.add_argument("--budget-s", type=int, default=5400)
    run.add_argument("--host", default="device")
    run.add_argument("--text", action="store_true")
    verify_cmd = sub.add_parser("verify")
    verify_cmd.add_argument("--artifact", default=os.path.join(CRATE, "results", "peak.json"))
    verify_cmd.add_argument("--tiers", default="250k")
    verify_cmd.add_argument("--out", default=os.path.join(CRATE, "results", "verify"))
    verify_cmd.add_argument("--text", action="store_true")
    merge_cmd = sub.add_parser("merge")
    merge_cmd.add_argument("--artifacts", required=True)
    merge_cmd.add_argument("--out", default=os.path.join(CRATE, "results", "peak.json"))
    render_cmd = sub.add_parser("render")
    render_cmd.add_argument("--artifact", default=os.path.join(CRATE, "results", "peak.json"))
    render_cmd.add_argument("--text", action="store_true")
    args = parser.parse_args(argv)
    if args.command == "verify":
        tiers = [t.strip() for t in args.tiers.split(",") if t.strip()]
        if not tiers:
            print(json.dumps({"error": "no tiers to verify"}))
            return 2
        result = verify(args.artifact, tiers, args.out)
        result["artifact"] = args.artifact
        print(json.dumps(result, indent=1 if args.text else None))
        return 0 if result["ok"] else 2
    if args.command == "merge":
        rows, fixtures, problems, origins = [], {}, [], []
        for path in [p.strip() for p in args.artifacts.split(",") if p.strip()]:
            part = json.load(open(path))
            rows += part.get("rows") or []
            fixtures.update(part.get("fixtures") or {})
            # A merge of an artifact into itself re-derives its summary; it does
            # not erase where the rows came from, so the origins accumulate and
            # re-deriving twice lists the same sources once.
            origins += (part.get("instrument") or {}).get("merged_from") or []
            origins.append(path)
        for rung in summarize(rows, fixtures, None, problems)["per_rung"]:
            if not rung.get("max_over_stages_mib"):
                problems.append("%s: no stage was measured" % rung["tier"])
        gates = self_check()
        if not gates["ok"]:
            problems = problems + ["self-check: " + line for line in gates["problems"]]
        summary = summarize(rows, fixtures, None, problems)
        ok = not summary["problems"] and gates["ok"]
        artifact = {
            "experiment": "target-shape",
            "instrument": {
                "process_peak": "VmHWM from /proc/self/status at exit, kB/1024: the "
                                "stage's own high-water, which resets at exec",
                "secondary_peak": "ru_maxrss from wait4, kB/1024, with the floor of the fork "
                                  "it ran on: exact for the process but it retains the "
                                  "driver's image across exec",
                "tree_pss": "whole-tree Pss, %.3g ms sampler" % SAMPLE_INTERVAL_S,
                "stages": [s for s, _ in STAGES + COMPARISON_STAGES],
                "measured_stages_as_processes": True,
                "rustc_reference": {"pre_codegen_mib": RUSTC_PRECODEGEN_MIB,
                                    "peak_mib": list(RUSTC_PEAK_MIB),
                                    "bar_mib": list(BAR_MIB), "target_mb": TARGET_MB,
                                    "basis": ONE_RUNG_BASIS},
                "merged_from": _unique(origins),
                "reps": sorted({(r.get("rep") or 0) for r in rows if r.get("rep")}),
            },
            "fixtures": fixtures,
            "rows": rows,
            "summary": summary,
            "verdict": {"ok": bool(ok), "stopped": None, "problems": summary["problems"],
                        "gates_self_check": gates},
        }
        with open(args.out, "w") as handle:
            json.dump(artifact, handle, indent=1)
            handle.write("\n")
        print(json.dumps({"ok": bool(ok), "artifact": args.out,
                          "tiers": list(fixtures), "problems": summary["problems"]}))
        return 0 if ok else 2
    if args.command == "render":
        artifact = json.load(open(args.artifact))
        print(render(artifact, text=args.text))
        return 0
    if args.command != "run":
        print(json.dumps({"error": "run or render"}))
        return 2

    tiers = [t.strip() for t in args.tiers.split(",") if t.strip()]
    if not tiers:
        print(json.dumps({"error": "no tiers to measure"}))
        return 2
    started = time.time()
    rows, fixtures, problems, stopped, fork_floor = measure(tiers, args.reps, args.out,
                                                          args.budget_s, args.host)
    # A run that measured nothing is a failure, never a green with an empty table.
    measured = [r for r in rows if r.get("process_peak", {}).get("mib") is not None]
    if not measured:
        problems = problems + ["no row carries a process peak: nothing was measured"]

    artifact_path = os.path.join(args.out, "peak.json")
    previous = {}
    if os.path.exists(artifact_path):
        try:
            previous = json.load(open(artifact_path))
        except ValueError:
            previous = {}
    merged_rows = [r for r in (previous.get("rows") or [])
                   if r.get("tier") not in fixtures]
    merged_fixtures = {k: v for k, v in (previous.get("fixtures") or {}).items()
                       if k not in fixtures}
    merged_rows += rows
    merged_fixtures.update(fixtures)
    # Only the rungs present keep their checks; a merged artifact says which rung
    # each check belongs to.
    gates = self_check()
    if not gates["ok"]:
        problems = problems + ["self-check: " + line for line in gates["problems"]]
    summary = summarize(merged_rows, merged_fixtures, None,
                        [p for p in problems if not any(
                            p.startswith(r) for r in merged_fixtures
                            if r not in fixtures)])
    ok = (not summary["problems"]) and gates["ok"] and not stopped and all(
        rung.get("max_over_stages_mib") for rung in summary["per_rung"])
    artifact = {
        "experiment": "target-shape",
        "instrument": {
            "process_peak": "VmHWM from /proc/self/status at exit, kB/1024: the stage's "
                            "own high-water, which resets at exec",
            "secondary_peak": "ru_maxrss from wait4, kB/1024, with the floor of the fork "
                              "it ran on: exact for the process but it retains the "
                              "driver's image across exec",
            "tree_pss": "whole-tree Pss, %.3g ms sampler" % SAMPLE_INTERVAL_S,
            "stages": [s for s, _ in STAGES + COMPARISON_STAGES],
            "reps": args.reps,
            "measured_stages_as_processes": True,
            "fork_floor": fork_floor,
            "rustc_reference": {"pre_codegen_mib": RUSTC_PRECODEGEN_MIB,
                                "peak_mib": list(RUSTC_PEAK_MIB),
                                "bar_mib": list(BAR_MIB), "target_mb": TARGET_MB,
                                "basis": ONE_RUNG_BASIS},
        },
        "fixtures": merged_fixtures,
        "rows": merged_rows,
        "summary": summary,
        "verdict": {"ok": bool(ok), "stopped": stopped, "problems": summary["problems"],
                    "gates_self_check": gates, "reps": args.reps,
                    "seconds": round(time.time() - started, 1)},
    }
    with open(artifact_path, "w") as handle:
        json.dump(artifact, handle, indent=1, sort_keys=False)
        handle.write("\n")
    payload = {"ok": bool(ok), "tiers": list(fixtures), "artifact": artifact_path,
               "verdict": artifact["verdict"]}
    print(json.dumps(payload, indent=None if not args.text else 1))
    if stopped == "budget":
        return 3
    return 0 if ok else 2


if __name__ == "__main__":
    sys.exit(main())
