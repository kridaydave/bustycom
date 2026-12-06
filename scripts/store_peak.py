#!/usr/bin/env python3
"""Measure the flat store as a process: ru_maxrss and a 10 ms tree-PSS curve.

Every store number the repository published before this instrument was an
**arena byte counter** read inside the store's own process — `bytes()` times the
capacity each arena reserved. Dividing that by rustc's whole-process peak is not
a ratio between two peaks, and a reader who notices discounts it. This script
measures the other side: the store's own process, ingest and query, at the
fixture tiers, for both HIR shapes the store publishes.

Per (tier, shape, rep) it records three numbers and nothing else:

  process peak   ru_maxrss from wait4, kB / 1024, exact per-process high-water
  arena bytes    the store's own counters, decimal MB as they have always been
  overhead       peak minus arenas, in MiB: the harness and runtime cost a
                 rewrite either pays or avoids

beside a sampled tree PSS curve at >= 10 ms (the same sampler the rustc captures
use), and the ratios that matter: store process peak against rustc's measured
8,318.6 / 8,509.6 MiB at the same line count, on a MiB basis both sides, with
the arena-basis ratio printed next to it so the difference is visible.

One JSON object on stdout, also written to `<out>/peak.json`. Exit 0 all rows
measured, 2 a row is missing, failed, or a fingerprint did not reproduce, 3 the
wall budget ran out.

  ./scripts/store_peak.py run --out store-peak
  ./scripts/store_peak.py run --tiers 250k,500k,1m --text
  ./scripts/store_peak.py verify --artifact experiments/store-peak/peak.json
"""

import argparse
import json
import os
import re
import statistics
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import exec as ex  # noqa: E402
from harness.core import fixture  # noqa: E402

CRATE = os.path.join(ROOT, "experiments", "flat-store")
BIN = os.path.join(CRATE, "target", "release", "flat_ingest")
SHAPES = ("path-row", "folded")
# The measured rustc 1M rlib peak, two reps, both exit 0: experiments/1m-baseline
# (PR #19). MiB on this side too, so a ratio is never mixed-basis.
RUSTC_PEAK_MIB = (8318.6, 8509.6)
# A tenth of rustc's 1M peak, in MiB: the bar a 10x goal sets (claim-ledger PG-2).
BAR_MIB = (831.9, 851.0)
MIB = float(2 ** 20)
# M2 asked for 10 ms and this is the sampler the rustc captures already use.
SAMPLE_INTERVAL_S = 0.010
DEFAULT_TIERS = "250k,500k,1m"
# A store below this is a fixture that failed to generate, not a measurement.
MIN_SOURCE_BYTES = 1000
# The published 1M rows (plan MiB table, claim-ledger PG-6) are the store's arena
# counters plus a metadata index term of 2.52 MB: 113.98 - 111.46 and
# 86.61 - 84.09 both come out at 2.52, and the store has no metadata arena, so
# that term is a model and is not resident in the process this script measures.
# Carrying it here lets the arena-basis ratio in this table reproduce PG-6 exactly
# instead of quietly disagreeing with it by 2.3%.
PUBLISHED_METADATA_BYTES = 2_520_000
# PG-6 has no row below 1M, so the term is not applied to a smaller rung: a
# 250k row is 250k arena bytes and the published row does not exist for it.
PUBLISHED_METADATA_LINES = 1_000_000
# The two numbers the flat-store page grades itself against, from the artifact that
# carries them: the target is that artifact's ceiling, and the worst measured row is
# its `points/3.total_mb`. The block below prints both with their operands.
PUBLISHED_TARGET_MB = 150.0
PUBLISHED_WORST_FIT_MB = 94.93
# rustc's process peak is measured at 1M lines and nowhere else, so every
# peak-basis cell divides its rung's peak by that one denominator. The row says so
# on every line: a 250k cell is "how many times rustc's 1M peak fits in this
# rung", not a comparison rustc took at 250k.
PEAK_BASIS_DENOMINATOR = ("rustc's 1M process peak, 8,318.6-8,509.6 MiB: rustc was "
                          "measured at 1,000,000 lines only")


def mib_of_kb(kb):
    """The one conversion the repository uses for a peak: ru_maxrss is kB."""
    return kb / 1024.0


def mib_of_decimal_mb(mb):
    """A store row is decimal MB; a peak is MiB. Convert before subtracting."""
    return mb * 1e6 / MIB


def overhead_mib(peak_mib, reserved_bytes):
    return peak_mib - reserved_bytes / MIB


def metadata_bytes_at(lines):
    """The metadata term the published row carries, or None where there is none."""
    return PUBLISHED_METADATA_BYTES if int(lines) == PUBLISHED_METADATA_LINES else None


def overhead_vs_published_mib(peak_mib, reserved_bytes, metadata_bytes):
    return peak_mib - (reserved_bytes + metadata_bytes) / MIB


def peak_basis_ratio(peak_mib):
    lo, hi = RUSTC_PEAK_MIB
    if not peak_mib:
        return None
    return (lo / peak_mib, hi / peak_mib)


def arena_basis_ratio(reserved_bytes):
    lo, hi = RUSTC_PEAK_MIB
    arena = reserved_bytes / MIB
    if not arena:
        return None
    return (lo / arena, hi / arena)


def least_squares(points):
    """Fit peak_mib = a + b * lines, and say how far the fit is worth trusting.

    `held_out` refits on every rung but the largest and prints that rung's
    residual: a fit that cannot reproduce a rung it did not see is a fit, and the
    row that carries it must say so.
    """
    pts = [(float(lines), float(peak)) for lines, peak in points if peak is not None]
    if len(pts) < 2:
        return None
    n = len(pts)
    xs = [p[0] / 1e6 for p in pts]
    ys = [p[1] for p in pts]
    mx, my = sum(xs) / n, sum(ys) / n
    denom = sum((x - mx) ** 2 for x in xs)
    if denom == 0:
        return None
    slope = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / denom
    intercept = my - slope * mx
    out = {
        "model": "peak_mib = intercept_mib + slope_mib_per_mloc * lines_mloc",
        "slope_mib_per_mloc": round(slope, 3),
        "intercept_mib": round(intercept, 3),
        "rungs": [int(p[0]) for p in pts],
    }
    if n >= 3:
        train = pts[:-1]
        held = pts[-1]
        sub = least_squares(train)
        if sub and sub["slope_mib_per_mloc"] is not None:
            predicted = sub["intercept_mib"] + sub["slope_mib_per_mloc"] * (held[0] / 1e6)
            out["held_out"] = {
                "lines": int(held[0]),
                "measured_mib": round(held[1], 3),
                "predicted_mib": round(predicted, 3),
                "residual_pct": round((predicted - held[1]) / held[1] * 100.0, 2),
                "trained_on": [int(p[0]) for p in train],
            }
    return out


def _build():
    """Build the ingest binary the measurement runs. Offline: no network, ever."""
    done = subprocess.run(
        ["cargo", "build", "--release", "--offline", "--bin", "flat_ingest"],
        cwd=CRATE, capture_output=True, text=True)
    if done.returncode != 0:
        raise SystemExit("busty: cargo build failed:\n" + (done.stderr or "")[-3000:])
    if not os.path.exists(BIN):
        raise SystemExit("busty: cargo build left no binary at %s" % BIN)


def _run_once(root, shape, series_path):
    rec = ex.run([BIN, root, "--shape", shape, "--query"], cwd=ROOT, timeout=1800,
                 monitor_tree=True, rss_interval_s=SAMPLE_INTERVAL_S,
                 rss_keep=4_000_000, series_path=series_path, capture_head=1 << 20)
    report = None
    text = (rec.get("stdout_head") or "").strip()
    if text:
        try:
            report = json.loads(text)
        except json.JSONDecodeError:
            report = None
    return rec, report


def _floor(reps=3):
    """The floor every row carries: `exec.run` forks, so maxrss starts at the
    driver's own resident set. `/bin/true` down the same path is that floor, and
    it is reported rather than subtracted."""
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


def measure(tiers, reps, out_dir, budget_s, deadline, min_bytes=MIN_SOURCE_BYTES):
    """Measure every (tier, shape, rep); returns rows, fixtures and refusals."""
    os.makedirs(out_dir, exist_ok=True)
    series_dir = os.path.join(out_dir, "rss")
    os.makedirs(series_dir, exist_ok=True)
    _build()
    rows, fixtures, refused = [], {}, []

    for name in tiers:
        known = {t["name"]: int(t["lines"]) for t in fixture.definitions(ROOT)["tiers"]}
        if name in known:
            gen = fixture.generate(ROOT, name)
        else:
            want = lines_for(name)
            if not want:
                refused.append(f"{name}: not a tier and not a line count")
                continue
            gen = fixture.generate(ROOT, None, lines=want)
        sha = gen["sha256"]
        size = sum(os.path.getsize(os.path.join(dp, fn))
                   for dp, _, fns in os.walk(gen["dir"]) for fn in fns)
        fixtures[name] = {"lines": gen["lines"], "files": gen["files"],
                          "bytes": size, "sha256": sha, "dir": gen["dir"]}
        if size < min_bytes:
            refused.append(f"{name}: the fixture wrote {size} B of source, under the "
                           f"{min_bytes} B an ingest needs to be a measurement")
            continue
        for shape in SHAPES:
            for rep in range(reps):
                if budget_s and time.time() > deadline:
                    return rows, fixtures, refused, "budget"
                series = os.path.join(series_dir, f"{name}-{shape}-rep{rep + 1}.csv")
                rec, report = _run_once(gen["dir"], shape, series)
                row = _row(name, gen["lines"], shape, rep + 1, rec, report, sha)
                rows.append(row)
    return rows, fixtures, refused, None


def _row(name, lines, shape, rep, rec, report, sha):
    maxrss = rec.get("maxrss_kb")
    peak = mib_of_kb(maxrss) if maxrss else None
    report = report or {}
    reserved = report.get("reserved_bytes")
    payload = report.get("payload_bytes")
    query = report.get("query") or {}
    meta = metadata_bytes_at(lines)
    row = {
        "tier": name,
        "lines": lines,
        "shape": shape,
        "rep": rep,
        "fixture_sha256": sha,
        # The instrument, per number, so a row never needs one guessed.
        "process_peak": {"mib": round(peak, 3) if peak else None,
                         "maxrss_kb": maxrss, "instrument": "wait4 ru_maxrss, kB/1024"},
        "tree_pss": {"peak_mib": round(mib_of_kb(rec["tree_pss_kb"]), 3)
                     if rec.get("tree_pss_kb") else None,
                     "peak_kb": rec.get("tree_pss_kb"),
                     "samples": rec.get("pss_samples"),
                     "interval_s": rec.get("rss_interval_s"),
                     "peak_at_s": rec.get("rss_peak_at_s"),
                     "series": rec.get("rss_series_path"),
                     "instrument": "tree Pss, %g ms sampler" % SAMPLE_INTERVAL_S},
        "arenas": {"reserved_mb": round(reserved / 1e6, 3) if reserved is not None else None,
                   "payload_mb": round(payload / 1e6, 3) if payload is not None else None,
                   "reserved_bytes": reserved,
                   "payload_bytes": payload,
                   "hir_bytes": report.get("hir_bytes"),
                   "hir_bytes_scaled": report.get("hir_bytes_scaled"),
                   "published_row_mb": (round((reserved + meta) / 1e6, 3)
                                        if reserved is not None and meta is not None else None),
                   "published_row_bytes": (reserved + meta
                                           if reserved is not None and meta is not None else None),
                   "metadata_bytes": meta,
                   "instrument": "store counters, decimal MB"},
        "query": {"defs": query.get("defs"), "def_hits": query.get("def_hits"),
                  "spans_in_file": query.get("spans_in_file"),
                  "spans_out_of_file": query.get("spans_out_of_file"),
                  "strings": query.get("strings")},
        # What the store says it holds, so the query and the arena rows can be
        # reconciled against it instead of taken on their own word.
        "store_rows": {"defs": (report.get("store") or {}).get("defs"),
                       "hir": (report.get("store") or {}).get("hir")},
        "wall_ms": rec.get("wall_ms"),
        "exit": rec.get("exit"),
        "shape_reported": report.get("shape"),
        "error": report.get("error"),
    }
    if peak is not None and reserved:
        row["overhead_mib"] = round(overhead_mib(peak, reserved), 3)
        row["peak_basis_ratio"] = [round(x, 1) for x in peak_basis_ratio(peak)]
        row["peak_basis_denominator"] = PEAK_BASIS_DENOMINATOR
        row["arena_basis_ratio"] = [round(x, 1) for x in arena_basis_ratio(reserved)]
        if meta is not None:
            row["overhead_vs_published_mib"] = round(
                overhead_vs_published_mib(peak, reserved, meta), 3)
            row["arena_basis_ratio_published_row"] = [
                round(x, 1) for x in arena_basis_ratio(reserved + meta)]
        else:
            row["overhead_vs_published_mib"] = None
            row["arena_basis_ratio_published_row"] = None
    else:
        row["overhead_mib"] = None
        row["overhead_vs_published_mib"] = None
        row["peak_basis_ratio"] = None
        row["peak_basis_denominator"] = PEAK_BASIS_DENOMINATOR
        row["arena_basis_ratio"] = None
        row["arena_basis_ratio_published_row"] = None
    return row


def gate(rows, tiers, reps):
    """Every rung, every shape, every rep measured — or a named refusal."""
    problems = []
    if not rows:
        return ["the plan resolved to zero cases: nothing was measured"]
    for name in tiers:
        for shape in SHAPES:
            got = [r for r in rows if r["tier"] == name and r["shape"] == shape]
            if len(got) < reps:
                problems.append(f"{name}/{shape}: {len(got)} of {reps} reps measured")
            for row in got:
                tag = f"{name}/{shape}/rep{row['rep']}"
                if row["exit"] != 0:
                    problems.append(f"{tag}: exit {row['exit']} {row.get('error') or ''}".strip())
                elif row["process_peak"]["mib"] is None:
                    problems.append(f"{tag}: no ru_maxrss")
                elif row["shape_reported"] != shape:
                    problems.append(f"{tag}: asked for {shape}, store says {row['shape_reported']}")
                if row["tree_pss"]["peak_mib"] is None:
                    problems.append(f"{tag}: no tree PSS sample")
                problems += _query_problems(tag, row)
    return problems


def _query_problems(tag, row):
    """The query and arena rows, checked for their value.

    A count that can be zero is compared against zero, and against what the store
    says it holds: `defs` is how many lookups were attempted, so it reads the same
    on a store whose index resolves nothing, and a gate on it is a gate on trying.
    """
    problems = []
    query = row["query"]
    store_rows = row.get("store_rows") or {}
    if query.get("defs") in (None, 0):
        problems.append(f"{tag}: the query pass resolved no definition")
        return problems
    if query.get("def_hits") != query.get("defs"):
        problems.append(f"{tag}: {query.get('def_hits')} of {query.get('defs')} definitions "
                        "resolved")
    if store_rows.get("defs") is None:
        problems.append(f"{tag}: no store definition count to reconcile the query against")
    elif query.get("defs") != store_rows["defs"]:
        problems.append(f"{tag}: the query pass saw {query.get('defs')} definitions, the store "
                        f"holds {store_rows['defs']}")
    if store_rows.get("hir") is None:
        problems.append(f"{tag}: no store HIR count to reconcile the span walk against")
    elif query.get("spans_in_file") != store_rows["hir"]:
        problems.append(f"{tag}: {query.get('spans_in_file')} of {store_rows['hir']} HIR rows "
                        "bounded inside their file")
    if not row["arenas"].get("hir_bytes"):
        problems.append(f"{tag}: the store reports {row['arenas'].get('hir_bytes')} HIR arena "
                        "bytes, so the arenas row is not a measurement")
    if query.get("spans_out_of_file"):
        problems.append(f"{tag}: {query['spans_out_of_file']} spans fall outside their file")
    return problems


def summarize(rows, tiers, fixtures):
    """Medians per (tier, shape), the slope, and the two ratios side by side."""
    out = {"per_rung": [], "slope": {}, "ratios": {}}
    for name in tiers:
        for shape in SHAPES:
            got = [r for r in rows if r["tier"] == name and r["shape"] == shape
                   and r["process_peak"]["mib"] is not None]
            if not got:
                continue
            peaks = [r["process_peak"]["mib"] for r in got]
            pss = [r["tree_pss"]["peak_mib"] for r in got if r["tree_pss"]["peak_mib"]]
            reserved = [r["arenas"]["reserved_bytes"] for r in got]
            meta = metadata_bytes_at(got[0]["lines"])
            entry = {
                "tier": name,
                "lines": got[0]["lines"],
                "shape": shape,
                "reps": len(got),
                "process_peak_mib": round(statistics.median(peaks), 3),
                "process_peak_mib_range": [round(min(peaks), 3), round(max(peaks), 3)],
                "tree_pss_mib": round(statistics.median(pss), 3) if pss else None,
                "arena_mb": round(statistics.median(reserved) / 1e6, 3),
                "arena_mib": round(statistics.median(reserved) / MIB, 3),
                "published_row_mb": (round((statistics.median(reserved) + meta) / 1e6, 3)
                                     if meta is not None else None),
                "overhead_mib": round(statistics.median(
                    [overhead_mib(r["process_peak"]["mib"], r["arenas"]["reserved_bytes"])
                     for r in got]), 3),
                "overhead_vs_published_mib": (round(statistics.median(
                    [overhead_vs_published_mib(r["process_peak"]["mib"],
                                               r["arenas"]["reserved_bytes"], meta)
                     for r in got]), 3) if meta is not None else None),
                "peak_basis_ratio": [round(x, 1) for x in
                                     peak_basis_ratio(statistics.median(peaks))],
                "peak_basis_denominator": PEAK_BASIS_DENOMINATOR,
                "arena_basis_ratio": [round(x, 1) for x in
                                      arena_basis_ratio(statistics.median(reserved))],
                "arena_basis_ratio_published_row": ([
                    round(x, 1) for x in arena_basis_ratio(
                        statistics.median(reserved) + meta)] if meta is not None else None),
                "metadata_bytes": meta,
                "fixture_sha256": got[0]["fixture_sha256"],
            }
            out["per_rung"].append(entry)
    for shape in SHAPES:
        pts = [(e["lines"], e["process_peak_mib"]) for e in out["per_rung"]
               if e["shape"] == shape]
        out["slope"][shape] = least_squares(pts)
    biggest = [e for e in out["per_rung"] if e["tier"] == tiers[-1]]
    out["ratios"] = {
        "rustc_peak_mib": list(RUSTC_PEAK_MIB),
        "peak_basis_denominator": PEAK_BASIS_DENOMINATOR,
        "arena_basis_denominator": ("rustc's 1M process peak as well: the arena column in "
                                    "summary.per_rung is arena bytes over that same 1M peak, at "
                                    "every rung"),
        "at_tier": tiers[-1],
        "rows": [{"shape": e["shape"], "store_process_peak_mib": e["process_peak_mib"],
                  "peak_basis_ratio": e["peak_basis_ratio"],
                  "store_arena_mib": e["arena_mib"],
                  "store_arena_plus_metadata_mib": (round(e["published_row_mb"] * 1e6 / MIB, 3)
                                                    if e["published_row_mb"] else None),
                  "arena_basis_ratio": e["arena_basis_ratio"],
                  "arena_basis_ratio_published_row": e["arena_basis_ratio_published_row"]}
                 for e in biggest],
        "note": ("Every earlier ratio was arena bytes over rustc's whole-process peak. "
                 "The peak-basis ratio replaces it with a process peak over a process peak, "
                 "on MiB both sides."),
    }
    return out


def fingerprint(rows, fixtures):
    """What must reproduce: the fixture, and every byte counter the store reads.

    Process peaks are inside the fingerprint's *report* but not its comparison:
    ru_maxrss moves with the host. Arena bytes do not move with the host, so a
    mismatch there means the fixture or the ingest changed and the committed
    peaks no longer belong to it.
    """
    fp = {"tiers": {}, "arenas": []}
    for name, info in sorted(fixtures.items()):
        fp["tiers"][name] = {k: info[k] for k in ("lines", "files", "bytes", "sha256")}
    seen = set()
    for row in rows:
        key = (row["tier"], row["shape"])
        if key in seen:
            continue
        seen.add(key)
        fp["arenas"].append({
            "tier": row["tier"], "shape": row["shape"],
            "reserved_bytes": row["arenas"]["reserved_bytes"],
            "payload_bytes": row["arenas"]["payload_bytes"],
            "hir_bytes": row["arenas"]["hir_bytes"],
        })
    fp["arenas"].sort(key=lambda r: (r["tier"], r["shape"]))
    return fp


def compare_fingerprints(committed, measured):
    """Every difference, named: a mismatch is a problem, never a warning.

    The two directions are not the same thing, and treating them alike is how a
    verify can compare nothing and pass:

    - a committed tier this run did **not** regenerate is **skipped and counted**,
      because `TIERS=1m reproduce.sh` is a legitimate subset and a check that
      fails on a deliberate subset can only pass when run in full;
    - a measured row the artifact does **not** carry is a **failure**. There is
      nothing to compare it against, so the run would otherwise report agreement
      with an artifact that never described it — which is an empty `peak.json`
      passing, or a deleted 1m block passing.

    The comparison also fails when it compared nothing at all: a check with no
    subject is not a check.
    """
    problems, skipped = [], []
    c, m = committed.get("tiers", {}), measured.get("tiers", {})
    for name in sorted(set(c) | set(m)):
        if name not in m:
            skipped.append(f"tier {name}: in the artifact, not regenerated by this run")
        elif name not in c:
            problems.append(f"tier {name}: regenerated but not in the artifact, so there is "
                            "nothing to compare it against")
        else:
            for field in ("lines", "files", "bytes", "sha256"):
                if c[name].get(field) != m[name].get(field):
                    problems.append(f"tier {name}.{field}: committed {c[name].get(field)} "
                                    f"!= measured {m[name].get(field)}")
    ca = {(r["tier"], r["shape"]): r for r in committed.get("arenas", [])}
    ma = {(r["tier"], r["shape"]): r for r in measured.get("arenas", [])}
    for key in sorted(set(ca) | set(ma)):
        if key not in ma:
            skipped.append(f"{key[0]}/{key[1]}: in the artifact, not regenerated by this run")
        elif key not in ca:
            problems.append(f"{key[0]}/{key[1]}: measured but not in the artifact, so there is "
                            "nothing to compare it against")
            continue
        else:
            for field in ("reserved_bytes", "payload_bytes", "hir_bytes"):
                if ca[key].get(field) != ma[key].get(field):
                    problems.append(f"{key[0]}/{key[1]}.{field}: committed "
                                    f"{ca[key].get(field)} != measured {ma[key].get(field)}")
    compared = {"tiers": sorted(set(c) & set(m)),
                "rows": sorted(set(ca) & set(ma)),
                "of_tiers": len(c), "of_rows": len(ca),
                "skipped": skipped}
    if not compared["tiers"] or not compared["rows"]:
        problems.append(
            "the comparison had no subject: %d committed tiers and %d committed rows matched "
            "this run's, so nothing was checked" % (len(compared["tiers"]),
                                                    len(compared["rows"])))
    # `drift` and `fatal` are separate because they are reported separately: a
    # fingerprint mismatch means the tree or the ingest moved, and everything else
    # (a row the artifact does not carry, a comparison with no subject) is a broken
    # check. `problems` is what fails the run; `drift` is what reproduce.sh names.
    drift = [p for p in problems if ".sha256" in p or ".files" in p or ".lines" in p
             or ".bytes:" in p or ".reserved_bytes" in p or ".payload_bytes" in p
             or ".hir_bytes" in p]
    fatal = [p for p in problems if p not in drift]
    return problems, drift, fatal, compared


def tier_names(text):
    return [t.strip() for t in text.split(",") if t.strip()]


def lines_for(name):
    """`250k` is 250,000 lines and `1m` is 1,000,000, so a rung not named in
    `fixtures/tiers.json` still has one reading of what it means."""
    import re
    match = re.fullmatch(r"(\d+)([kKmM]?)", str(name).strip())
    if not match:
        return None
    scale = {"": 1, "k": 1000, "m": 1000000}[match.group(2).lower()]
    return int(match.group(1)) * scale


def main(argv=None):
    ap = argparse.ArgumentParser(prog="store_peak", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("mode", choices=["run", "verify"])
    ap.add_argument("--tiers", default=DEFAULT_TIERS)
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--out", default=os.path.join(ROOT, "store-peak"))
    ap.add_argument("--budget-s", type=int, default=2400)
    ap.add_argument("--artifact", help="verify: the committed peak.json to compare against")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    tiers = tier_names(args.tiers)
    if not tiers:
        print(json.dumps({"error": "no tiers to measure"}))
        return 2
    if args.reps < 1:
        print(json.dumps({"error": "--reps must be at least 1"}))
        return 2
    if args.mode == "verify" and not args.artifact:
        print(json.dumps({"error": "verify needs --artifact"}))
        return 2

    started = time.time()
    rows, fixtures, refused, stopped = measure(
        tiers, args.reps, args.out, args.budget_s, started + args.budget_s)
    problems = refused + gate(rows, tiers, args.reps)
    fp = fingerprint(rows, fixtures)
    summary = summarize(rows, tiers, fixtures)

    payload = {
        "floor": _floor(),
        "instrument": {
            "process_peak": "wait4 ru_maxrss, kB/1024",
            "tree_pss": "harness/core/sampler TreeSampler, tree Pss, %.0f ms"
                        % (SAMPLE_INTERVAL_S * 1000),
            "arena_bytes": "flat_store byte counters, decimal MB",
            "overhead": "process peak (MiB) - reserved arena bytes (MiB)",
            "shapes": list(SHAPES),
            "tiers": tiers,
            "reps": args.reps,
            "binary": "experiments/flat-store --bin flat_ingest --release --offline",
            "query": "every definition resolved by path hash, every HIR span bounded",
            "crate": os.path.relpath(CRATE, ROOT),
        },
        "fixtures": {k: {f: v[f] for f in ("lines", "files", "bytes", "sha256")}
                     for k, v in fixtures.items()},
        "rows": rows,
        "summary": summary,
        "fingerprint": fp,
        "budget": {"s": args.budget_s, "stopped": stopped},
    }

    if args.mode == "verify":
        committed = json.load(open(args.artifact))
        broken, drift, fatal, compared = compare_fingerprints(
            committed.get("fingerprint", {}), fp)
        problems += broken
        payload["verify"] = {"artifact": args.artifact,
                             "compared": compared,
                             "drift": drift,
                             "fatal": fatal,
                             "committed_rungs": [
                                 {"tier": r["tier"], "shape": r["shape"],
                                  "process_peak_mib": r["process_peak_mib"]}
                                 for r in committed.get("summary", {}).get("per_rung", [])],
                             "mismatches": drift}
    # A budget stop is exit 3 even though it also leaves rows missing: 3 is the
    # documented "the plan did not finish", and the missing rows are named in
    # its problems. Before this, 2 always won and 3 was unreachable.
    if stopped == "budget":
        code = 3
    elif problems:
        code = 2
    else:
        code = 0
    payload["verdict"] = {"code": code, "problems": problems}
    os.makedirs(args.out, exist_ok=True)
    with open(os.path.join(args.out, "peak.json"), "w") as f:
        json.dump(payload, f, indent=2, sort_keys=False)
        f.write("\n")
    payload["out"] = os.path.join(args.out, "peak.json")

    if args.text:
        print(render(payload))
    else:
        print(json.dumps(payload, indent=2))
    return code


def render(payload):
    """The table a human reads: rung, shape, peak, arenas, overhead, both ratios."""
    out = []
    inst = payload["instrument"]
    out.append("store process peak — %s" % inst["process_peak"])
    out.append("tree PSS — %s, >= 10 ms, recorded as a curve in rss/" % inst["tree_pss"])
    rustc = payload["summary"]["ratios"]["rustc_peak_mib"]
    out.append("rustc 1M process peak %s MiB (two reps, experiments/1m-baseline)"
               % " / ".join("%.1f" % v for v in rustc))
    floor = payload.get("floor") or {}
    if floor.get("mib") is not None:
        out.append("fork floor, /bin/true down the same fork+wait4 path: %.1f MiB, carried by "
                   "every peak and not subtracted" % floor["mib"])
    out.append("x rustc@1M divides this rung's peak by rustc's 1M peak; rustc was measured "
               "at 1,000,000 lines only, so the 250k and 500k cells are a reference point and "
               "not a comparison rustc took at those rungs")
    out.append("arena MB is the store's own reserved counter; +meta adds the %.2f MB metadata "
               "index term the published 1M rows carry, which this process does not hold. That "
               "term is a 1M rung only: the published rows have no row below 1,000,000 lines, so "
               "the last column reads '-' there."
               % (PUBLISHED_METADATA_BYTES / 1e6))
    out.append("")
    header = ("%-8s %-9s %9s %9s %9s %6s %9s %13s %11s %11s"
              % ("lines", "shape", "peak MiB", "PSS MiB", "arena MB", "+meta",
                 "overhead", "x rustc@1M", "arena PG-6", "of rustc@1M"))
    out.append(header)
    out.append("-" * len(header))
    for e in payload["summary"]["per_rung"]:
        published = e.get("arena_basis_ratio_published_row")
        out.append("%-8d %-9s %9.1f %9s %9.2f %6s %9.1f %5.1f-%-7.1f %13s"
                   % (e["lines"], e["shape"], e["process_peak_mib"],
                      "%.1f" % e["tree_pss_mib"] if e["tree_pss_mib"] else "-",
                      e["arena_mb"],
                      ("%.2f" % (e["metadata_bytes"] / 1e6)) if e.get("metadata_bytes") else "-",
                      e["overhead_mib"],
                      e["peak_basis_ratio"][0], e["peak_basis_ratio"][1],
                      "%6.1f-%-8.1f" % tuple(published) if published else "- (no published row)"))
    out.append("")
    for shape, fit in payload["summary"]["slope"].items():
        if not fit:
            out.append("%s: fewer than two rungs, no slope" % shape)
            continue
        out.append("%s process peak %.1f MiB per MLOC over %s (intercept %.1f MiB)"
                   % (shape, fit["slope_mib_per_mloc"], fit["rungs"], fit["intercept_mib"]))
        held = fit.get("held_out")
        if held:
            out.append("  held out %d lines: measured %.1f MiB, fit %.1f MiB, residual %+.2f%%"
                       % (held["lines"], held["measured_mib"], held["predicted_mib"],
                          held["residual_pct"]))
    out.append("")
    out.append(payload["summary"]["ratios"]["note"])
    verify = payload.get("verify")
    if verify:
        compared = verify["compared"]
        # The denominators are the artifact's own counts. Adding the skipped lines
        # to the compared rows counted a tier-level skip as a row, so a 6-row
        # artifact printed "2 of 8 rows".
        out.append("fingerprint: %d of %d committed tiers compared (%s), %d of %d rows"
                   % (len(compared["tiers"]), compared["of_tiers"],
                      ", ".join(compared["tiers"]) or "none",
                      len(compared["rows"]), compared["of_rows"]))
        for line in compared["skipped"]:
            out.append("  skipped: %s" % line)
    problems = payload["verdict"]["problems"]
    out.append("verdict: %s" % ("ok" if not problems else "; ".join(problems[:5])))
    return "\n".join(out)


# ---------------------------------------------------------------------------
# Published ratios are rendered, never typed.
#
# Three rounds of review found the same defect class: a ratio in prose that
# divided one unit by another and looked like a measurement. The READMEs no longer
# carry hand-written ratios. They carry these blocks, rendered from the artifact,
# and every ratio line in a block spells out both operands and their units so a
# reader (and `scripts/check_ratios.py`) can see that the basis is one.

CLAIMS_BEGIN = ("<!-- store-peak:claims (rendered from experiments/store-peak/peak.json "
                "by scripts/store_peak.py; re-derived and compared by scripts/check_ratios.py) -->")
CLAIMS_END = "<!-- /store-peak:claims -->"
PROCESS_BEGIN = ("<!-- store-peak:process (rendered from experiments/store-peak/peak.json "
                 "by scripts/store_peak.py; re-derived and compared by scripts/check_ratios.py) -->")
PROCESS_END = "<!-- /store-peak:process -->"
BLOCKS = {"claims": (CLAIMS_BEGIN, CLAIMS_END), "process": (PROCESS_BEGIN, PROCESS_END)}

# Every notation a ratio gets written in: "37.7-38.5x", "12.9-13.2%", "7.4X",
# "3.8 times", and the slash form "220.8 / 8,318.6". A detector that knows only
# the notation one author happened to use is a check about that author.
_NUM = r"\d[\d,]*(?:\.\d+)?"
_RANGE = r"(?:%s(?:\s*[–-]\s*%s)?)" % (_NUM, _NUM)
RATIO_TOKEN = re.compile(
    r"%s\s*(?:×|x(?![a-z])|X(?![A-Za-z])|times\b|percent|%%)|%s\s*/\s*%s"
    % (_RANGE, _NUM, _NUM))
# A table column whose header names a ratio has to carry its operands in every
# cell, or the cells are bare numbers under a ratio header.
RATIO_HEADER = re.compile(r"×|÷|\bratio\b|\bshare\b|\btimes\b|\bx rustc|\bx bar", re.I)
# A ratio cell has to state both operands and their units, and the two units have
# to be the same: "8,318.6 MiB ÷ 220.8 MiB", "113.98 MB = 108.70 MiB" is a
# conversion and is allowed only where it says so.
OPERANDS = re.compile(r"(?P<a>[\d,.]+)\s*(?P<ua>MiB|MB|kB|GB)\s*(?P<op>÷|−|-)\s*"
                      r"(?P<b>[\d,.]+)\s*(?P<ub>MiB|MB|kB|GB)")


def _rung(payload, tier, shape):
    for entry in payload["summary"]["per_rung"]:
        if entry["tier"] == tier and entry["shape"] == shape:
            return entry
    raise KeyError(f"{tier}/{shape} is not in the artifact")


def _mib(decimal_mb):
    return decimal_mb * 1e6 / MIB


def render_claims(payload):
    """The 1M headline, the full rung table and the slope, from the artifact."""
    tiers = payload["instrument"]["tiers"]
    last = tiers[-1]
    row = _rung(payload, last, "path-row")
    fold = _rung(payload, last, "folded")
    lo, hi = RUSTC_PEAK_MIB
    bar_lo, bar_hi = BAR_MIB
    out = []
    out.append("Every figure below is a field of `experiments/store-peak/peak.json`; the "
               "ratio cells print both operands and their units, and each pair of operands "
               "is in one basis.")
    out.append("")
    out.append("| basis | %s, path row per node | %s, path folded |" % (last.upper(), last.upper()))
    out.append("|---|---:|---:|")
    out.append("| **store process peak** (`ru_maxrss` from wait4, kB ÷ 1024) | "
               "**%.1f MiB** | %.1f MiB |" % (row["process_peak_mib"], fold["process_peak_mib"]))
    out.append("| tree PSS peak (10 ms sampler) | %.1f MiB | %.1f MiB |"
               % (row["tree_pss_mib"], fold["tree_pss_mib"]))
    out.append("| **peak ÷ rustc's 1M peak** | **%.1f–%.1f×** (8,318.6 MiB ÷ %.1f MiB) | "
               "%.1f–%.1f× (8,318.6 MiB ÷ %.1f MiB) |"
               % (row["peak_basis_ratio"][0], row["peak_basis_ratio"][1],
                  row["process_peak_mib"], fold["peak_basis_ratio"][0],
                  fold["peak_basis_ratio"][1], fold["process_peak_mib"]))
    out.append("| store arenas, `reserved`, decimal MB | %.2f MB | %.2f MB |"
               % (row["arena_mb"], fold["arena_mb"]))
    if row.get("metadata_bytes"):
        out.append("| + the %.2f MB metadata index term the published rows add | %.2f MB | "
                   "%.2f MB |" % (row["metadata_bytes"] / 1e6,
                                  row["published_row_mb"], fold["published_row_mb"]))
        out.append("| **arena row ÷ rustc's 1M peak** (MiB both sides, after ÷ 1.048576) | "
                   "%.1f–%.1f× (%.2f MB = %.2f MiB ÷ 8,318.6 MiB) | %.1f–%.1f× (%.2f MB = "
                   "%.2f MiB ÷ 8,318.6 MiB) |"
                   % (row["arena_basis_ratio_published_row"][0],
                      row["arena_basis_ratio_published_row"][1],
                      row["published_row_mb"], _mib(row["published_row_mb"]),
                      fold["arena_basis_ratio_published_row"][0],
                      fold["arena_basis_ratio_published_row"][1],
                      fold["published_row_mb"], _mib(fold["published_row_mb"])))
    out.append("| **overhead** = peak − arenas (MiB − MiB) | **%.1f MiB** (%.1f MiB − %.2f MiB) | "
               "%.1f MiB (%.1f MiB − %.2f MiB) |"
               % (row["overhead_mib"], row["process_peak_mib"], _mib(row["arena_mb"]),
                  fold["overhead_mib"], fold["process_peak_mib"], _mib(fold["arena_mb"])))
    out.append("| peak ÷ the %.1f–%.1f MiB bar (MiB ÷ MiB) | %.2f–%.2f× under (%.1f MiB ÷ "
               "%.1f MiB) | %.2f–%.2f× under (%.1f MiB ÷ %.1f MiB) |"
               % (bar_lo, bar_hi, bar_lo / row["process_peak_mib"],
                  bar_hi / row["process_peak_mib"], bar_lo, row["process_peak_mib"],
                  bar_lo / fold["process_peak_mib"], bar_hi / fold["process_peak_mib"],
                  bar_lo, fold["process_peak_mib"]))
    out.append("")
    out.append("| lines | shape | process peak (MiB) | tree PSS (MiB) | arenas (MB) | "
               "overhead (MiB, peak − arenas) | peak ÷ rustc's 1M peak | arena row ÷ rustc's "
               "1M peak |")
    out.append("|---|---:|---:|---:|---:|---:|---:|---:|")
    for entry in payload["summary"]["per_rung"]:
        published = entry.get("arena_basis_ratio_published_row")
        out.append("| %s | %s | %.1f | %.1f | %.2f | %.1f (%.1f MiB − %.2f MiB) | %.1f–%.1f× "
                   "(8,318.6 MiB ÷ %.1f MiB) | %s |"
                   % (format(entry["lines"], ","), entry["shape"], entry["process_peak_mib"],
                      entry["tree_pss_mib"], entry["arena_mb"], entry["overhead_mib"],
                      entry["process_peak_mib"], _mib(entry["arena_mb"]),
                      entry["peak_basis_ratio"][0], entry["peak_basis_ratio"][1],
                      entry["process_peak_mib"],
                      ("%.1f–%.1f× (%.2f MB = %.2f MiB ÷ 8,318.6 MiB)"
                       % (published[0], published[1], entry["published_row_mb"],
                          _mib(entry["published_row_mb"]))) if published else "— (no published row)"))
    out.append("")
    out.append("| shape | peak per MLOC | intercept | held out 1M: measured / fit | residual |")
    out.append("|---|---:|---:|---:|---:|")
    for shape, fit in payload["summary"]["slope"].items():
        if not fit:
            continue
        held = fit.get("held_out") or {}
        # Operands at two decimals so the residual recomputes from them: at one
        # decimal, 221.1 / 220.8 - 1 reads 0.14% beside a printed 0.16%.
        out.append("| %s | %.1f MiB | %.1f MiB | %.2f MiB / %.2f MiB | %+.2f%% (%.2f MiB ÷ %.2f MiB "
                   "− 1) |"
                   % (shape, fit["slope_mib_per_mloc"], fit["intercept_mib"],
                      held.get("measured_mib", 0), held.get("predicted_mib", 0),
                      held.get("residual_pct", 0), held.get("predicted_mib", 0),
                      held.get("measured_mib", 0)))
    out.append("")
    out.append("A ratio is MiB over MiB or MB over MB and never one over the other; the arena row "
               "is decimal MB converted by 1.048576 to MiB before it is divided, and the converted "
               "operand is printed in the cell.")
    return "\n".join(out)


def published_worst_fit_mb():
    """The worst measured tier fit at 1M, from the artifact that publishes it.

    `PUBLISHED_WORST_FIT_MB` is the same figure when the fixture cannot be read; a
    constant that only ever agrees with a file is a number typed twice, and this
    one moved once already (111.46 -> 91.58 path-row when the HIR node was packed).
    """
    path = os.path.join(ROOT, "harness", "tests", "fixtures", "claims", "real-source.json")
    try:
        with open(path) as f:
            fits = ((json.load(f).get("verdict") or {}).get("fits") or {}).get("tier") or {}
        totals = [entry["total_mb"] for shape in fits.values() for entry in shape or []]
    except (OSError, ValueError, KeyError, TypeError):
        return PUBLISHED_WORST_FIT_MB
    return max(totals) if totals else PUBLISHED_WORST_FIT_MB


def render_process(payload):
    """What the flat-store README says about the store's process and the bar.

    Both ratio tables print their operands and the artifact each operand comes
    from, so the page cannot be read without seeing the basis.
    """
    last = payload["instrument"]["tiers"][-1]
    row = _rung(payload, last, "path-row")
    fold = _rung(payload, last, "folded")
    lo, hi = BAR_MIB
    mb_lo, mb_hi = lo * 1.048576, hi * 1.048576
    target_mb = PUBLISHED_TARGET_MB
    worst_mb = published_worst_fit_mb()
    share_lo, share_hi = worst_mb / mb_hi * 100.0, worst_mb / mb_lo * 100.0
    clear_lo, clear_hi = mb_lo / worst_mb, mb_hi / worst_mb
    strict_lo, strict_hi = mb_lo / target_mb, mb_hi / target_mb
    return (
        "The store's process is measured in `experiments/store-peak/`. At 1,000,000 lines, "
        "ingest plus query, `ru_maxrss` reads **%.1f MiB** with a path row per node and "
        "%.1f MiB folded; divided by rustc's measured 1M peak that is **%.1f–%.1f×** "
        "(8,318.6 MiB ÷ %.1f MiB) and %.1f–%.1f× (8,318.6 MiB ÷ %.1f MiB), beside the "
        "%.1f–%.1f× and %.1f–%.1f× the arena rows give. Quote the peak-basis pair for a "
        "memory claim and the arena row for a store-shape claim: the difference is %.1f MiB and "
        "%.1f MiB of process overhead (peak − arenas, MiB − MiB) the arenas do not count.\n\n"
        "| basis against the bar a ten-times goal needs | value | operands | source |\n"
        "|---|---|---|---|\n"
        "| the bar itself | %.1f–%.1f MiB = %.1f–%.1f MB | a tenth of 8,318.6–8,509.6 MiB, "
        "then the MiB figure times 1.048576 | claim-ledger PG-2; `experiments/1m-baseline` |\n"
        "| the worst measured store row against the %.1f MB target | %.2f MB, %.2f MB of "
        "headroom | %.1f MB − %.2f MB = %.2f MB, and %.2f MB ÷ %.1f MB = %.1f%% (MB both sides) "
        "| `harness/tests/fixtures/claims/real-source.json` `verdict.fits.tier` |\n"
        "| that row against the bar | share %.1f–%.1f%%, clearance %.2f–%.2f× | %.2f MB ÷ "
        "%.1f MB and %.2f MB ÷ %.1f MB, then both reciprocals (MB both sides) | this row |\n"
        "| the target against the bar | %.2f–%.2f× stricter | %.1f–%.1f MB ÷ %.1f MB (MB both "
        "sides) | this row |\n"
        % (row["process_peak_mib"], fold["process_peak_mib"],
           row["peak_basis_ratio"][0], row["peak_basis_ratio"][1], row["process_peak_mib"],
           fold["peak_basis_ratio"][0], fold["peak_basis_ratio"][1], fold["process_peak_mib"],
           row["arena_basis_ratio_published_row"][0], row["arena_basis_ratio_published_row"][1],
           fold["arena_basis_ratio_published_row"][0], fold["arena_basis_ratio_published_row"][1],
           row["overhead_mib"], fold["overhead_mib"],
           lo, hi, mb_lo, mb_hi,
           target_mb, worst_mb, target_mb - worst_mb, target_mb, worst_mb,
           target_mb - worst_mb, worst_mb, target_mb, 100.0 * worst_mb / target_mb,
           share_lo, share_hi, clear_lo, clear_hi, worst_mb, mb_lo, worst_mb, mb_hi,
           strict_lo, strict_hi, mb_lo, mb_hi, target_mb))


def render_blocks(payload):
    return {"claims": render_claims(payload), "process": render_process(payload)}


def replace_block(text, name, body):
    begin, end = BLOCKS[name]
    start = text.index(begin) + len(begin)
    stop = text.index(end)
    return text[:start] + "\n" + body.strip("\n") + "\n" + text[stop:]


def block_body(text, name):
    """The rendered content between a block's markers, or None when it is absent."""
    begin, end = BLOCKS[name]
    if begin not in text or end not in text:
        return None
    start = text.index(begin) + len(begin)
    return text[start:text.index(end)].strip("\n")


def basis_problems(name, body):
    """Every ratio in a block must print both operands in one unit.

    A line that carries a ratio token and no `A MiB ÷ B MiB` (or MB ÷ MB, MiB −
    MiB) expression beside it is exactly the defect three reviews found, so it is
    a failure rather than a style note.
    """
    problems = []
    for number, line in enumerate(body.splitlines(), 1):
        if not RATIO_TOKEN.search(line):
            continue
        operands = OPERANDS.search(line)
        if not operands:
            problems.append("%s block line %d carries a ratio with no operands: %s"
                            % (name, number, line.strip()[:120]))
        elif operands.group("ua") != operands.group("ub"):
            problems.append("%s block line %d divides %s by %s: %s"
                            % (name, number, operands.group("ua"), operands.group("ub"),
                               line.strip()[:120]))
    return problems


def table_column_problems(name, body):
    """A column under a ratio header must print its operands, cell by cell."""
    problems = []
    lines = [line for line in body.splitlines() if line.strip().startswith("|")]
    if not lines:
        return problems
    index = None
    for line in lines:
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if index is None:
            hot = [i for i, cell in enumerate(cells) if RATIO_HEADER.search(cell)]
            if hot:
                index = hot
            continue
        if all(set(cell) <= set("-: ") for cell in cells):
            continue
        for i in (index or []):
            if i >= len(cells) or not cells[i]:
                continue
            cell = cells[i]
            if not (RATIO_TOKEN.search(cell) or re.fullmatch(r"[\d,.–-]+", cell)):
                continue
            operands = OPERANDS.search(cell)
            if not operands:
                problems.append("%s block: a bare number under a ratio header: %s"
                                % (name, cell[:100]))
            elif operands.group("ua") != operands.group("ub"):
                problems.append("%s block: a ratio header column divides %s by %s: %s"
                                % (name, operands.group("ua"), operands.group("ub"),
                                   cell[:100]))
    return problems


# A block rendered and compared by another checker is not an exemption: its own
# checker fails when a number in it moves, and `harness/tests/test_store_peak.py`
# proves that with a mutation before this list is trusted. `check_claims.py`
# renders and compares this one against the real-source artifact.
FOREIGN_BLOCKS = [("<!-- real-source:claims", "<!-- /real-source:claims -->")]


def outside_ratios(text):
    """Ratio tokens outside every rendered block, which are numbers nobody derives."""
    stripped = text
    for begin, end in list(BLOCKS.values()) + FOREIGN_BLOCKS:
        while begin in stripped and end in stripped:
            start = stripped.index(begin)
            stop = stripped.index(end, start) + len(end)
            stripped = stripped[:start] + stripped[stop:]
    found = []
    for number, line in enumerate(stripped.splitlines(), 1):
        if RATIO_TOKEN.search(line):
            found.append("line %d of the page outside any rendered block: %s"
                         % (number, line.strip()[:120]))
    return found


if __name__ == "__main__":
    sys.exit(main())
