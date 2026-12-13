#!/usr/bin/env python3
"""Measure the memory tiers in CI, gate the peaks, and stop at the runner's ceiling.

For each tier, ascending by line count: generate the crate from
`fixtures/tiers.json`, run the `costs-10x` plan against that one tier, then gate
every case -- both peaks present, every sizes glob matched, no failure that is
not a declined metric. Wall time is never read here.

The only declined metric is a case the kernel killed for memory: its reason is
recorded and nothing else is excused, so a missing PSS or a compile error still
fails the job. A larger tier is only attempted while the measured slope says its
peak RSS stays under the ceiling -- the last measured point plus the last
measured rss_kb-per-line, never the line count alone. The first tier that uses
the runner's memory becomes the recorded ceiling and every larger tier is
declined with that measured reason.

One JSON object on stdout, also written to `<out>/gate.json`. Exit 0 every gated
tier passed, 2 a case failed for a reason that is not a declined metric, 3 a
budget ran out.
"""

import argparse
import json
import os
import statistics
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import fixture, gate, pool, util  # noqa: E402

PLAN = "costs-10x"
FLOOR_CASE = "floor/rustc_version"
POOL_GROUP = "100k"
POOL_VARIANTS = (("pool-w1", 1), ("pool-w2", 2), ("pool-w4", 4))
SERIES_GROUP = "500k"


def _variant_median(summary, group, variant, key="rss_mb"):
    entry = (summary.get(group) or {}).get(variant) or {}
    return _median(entry, key)


def _variant_range_kb(summary, group, variant):
    desc = ((summary.get(group) or {}).get(variant) or {}).get("rss_mb") or {}
    lo, hi = desc.get("min"), desc.get("max")
    if lo is None or hi is None:
        return None
    return (round(lo * 1024), round(hi * 1024))


def _frontend_kb(numbers, group):
    """`X`: the process RSS when `codegen_crate` starts, as the median over reps.

    Each rep's table is its own, so the reading comes from `by_rep` and names the
    reps it was taken over rather than whichever table was parsed last.
    """
    table = ((numbers.get("probes") or {}).get("time_passes_by_case")
             or {}).get(f"{group}/time_passes") or {}
    reps = {}
    for rep, own in sorted((table.get("by_rep") or {}).items()):
        starts = [r.get("rss_start_kb") for r in (own.get("codegen_crate_rows") or [])
                  if r.get("rss_start_kb")]
        if starts:
            reps[int(rep)] = int(starts[0])
    if not reps:
        return None, {}
    return int(statistics.median(list(reps.values()))), reps


def _pool_report(summary, floor_kb, numbers):
    """Both per-worker readings and both K, from the 100k pool's three peaks."""
    peaks = {}
    for variant, workers in POOL_VARIANTS:
        mb = _variant_median(summary, POOL_GROUP, variant)
        if mb is not None:
            peaks[workers] = round(mb * 1024)
    instrument = _variant_median(summary, POOL_GROUP, "pool-floor")
    instrument_kb = None if instrument is None else round(instrument * 1024)
    spreads = {}
    for variant, workers in POOL_VARIANTS:
        spread = _variant_range_kb(summary, POOL_GROUP, variant)
        if spread is not None:
            spreads[workers] = spread
    frontend_kb, frontend_reps = _frontend_kb(numbers, POOL_GROUP)
    report = pool.report(peaks, floor_kb, frontend_kb,
                         instrument_floor_kb=instrument_kb, spreads_kb=spreads)
    # `X` is a median over the reps that measured it, and the reps are named: a
    # share of a frontend nobody can point at is a share of no particular build.
    report["frontend_reps_kb"] = {str(k): v for k, v in frontend_reps.items()}
    report["frontend_reps"] = sorted(frontend_reps)
    return report


def _series(rows, numbers, group, run_path):
    """The kept RSS series, and the pass it places the peak in -- from one rep.

    A pass row names the peak only when its own `[rss_start, rss_end]` brackets
    it. Both halves must come from the same rep: the series is per rep
    (`rss/<case>_rep<N>.csv`) and so is the pass table
    (`artifacts/<case>/stderr_full_rep<N>.txt`). Pairing the widest rep's series
    with the last rep's table subtracts one rep's boundary from another rep's
    peak, and a band whose ends come from different reps is not a band.
    """
    kept = [r for r in rows if r.get("rss_series_path")]
    if not kept:
        return None
    heaviest = max(kept, key=lambda r: r.get("tree_rss_kb") or 0)
    # The samples file numbers reps from 0, `by_rep` from 1: the same rep, two
    # conventions, and this is the one place they meet.
    rep = None if heaviest.get("rep") is None else heaviest["rep"] + 1
    probes = numbers.get("probes") or {}
    table = (probes.get("time_passes_by_case") or {}).get(f"{group}/time_passes") or {}
    own = (table.get("by_rep") or {}).get(str(rep)) or {}
    boundary = own.get("highest")
    # A run from before the per-rep tables kept one table for the whole case. Its
    # gap pairs one rep's peak with another rep's boundary, and it is labelled as
    # one instead of being read as a same-rep measurement.
    pairing = "same_rep" if boundary else "merged_last_rep"
    if not boundary:
        row = max((p for p in table.get("passes") or [] if p.get("rss_end_kb")),
                  key=lambda p: p["rss_end_kb"], default=None)
        boundary = None if not row else {"pass": row.get("pass"),
                                         "rss_end_kb": row.get("rss_end_kb")}
    peak = heaviest.get("tree_rss_kb") or 0
    path = heaviest["rss_series_path"]
    window = {"first_s": None, "last_s": None, "samples": 0}
    if boundary:
        try:
            with open(os.path.join(run_path, path)) as f:
                rows_in = (line.split(",") for line in f.read().splitlines()[1:])
                above = [(float(t), int(rss)) for t, rss, pss in rows_in
                         if rss and int(rss) > boundary["rss_end_kb"]]
        except (OSError, ValueError):
            above = []
        if above:
            window = {"first_s": above[0][0], "last_s": above[-1][0],
                      "samples": len(above)}
    gap_kb = None if not boundary else max(0, peak - boundary["rss_end_kb"])
    # Every rep's pair, so the spread is in the artifact and not only in the one
    # rep the widest peak happened to pick.
    by_rep = table.get("by_rep") or {}
    pairs = []
    for row in kept:
        rep_n = (row.get("rep") or 0) + 1
        own_rep = by_rep.get(str(rep_n)) or {}
        highest = own_rep.get("highest") or {}
        if not row.get("tree_rss_kb") or not highest.get("rss_end_kb"):
            continue
        pair_gap = max(0, row["tree_rss_kb"] - highest["rss_end_kb"])
        pairs.append({"rep": rep_n, "tree_peak_kb": row["tree_rss_kb"],
                      "boundary_kb": highest["rss_end_kb"],
                      "boundary_pass": highest.get("pass"), "gap_kb": pair_gap,
                      "gap_pct": round(100.0 * pair_gap / row["tree_rss_kb"], 2)})
    pairs.sort(key=lambda pair: pair["gap_kb"])
    return {
        "case": f"{group}/time_passes",
        "path": path,
        "rep": rep,
        "pairing": pairing,
        "table_path": own.get("stderr_full"),
        # The row already carries the highest boundary of that same rep's own
        # table. When the two disagree, the pairing is not one rep and the gap
        # above must not be quoted as a same-rep reading.
        "boundary_matches_row": (None if not boundary or not heaviest.get("rss_accounted_kb")
                                 else heaviest["rss_accounted_kb"] == boundary["rss_end_kb"]),
        "table_rows": own.get("count"),
        "tree_peak_kb": peak,
        "tree_peak_mb": None if not peak else round(peak / 1024, 1),
        "peak_at_s": heaviest.get("rss_peak_at_s"),
        "highest_boundary": boundary,
        "peak_above_all_rows": bool(boundary and peak > boundary["rss_end_kb"]),
        "above_boundary": window,
        # The memory probe records one pass name, so this is the single-row count, not
        # the map's five-name `codegen_rows_in_table` (D-17).
        "codegen_crate_rows_in_table": len(own.get("codegen_crate_rows") or []),
        "inside": None if not boundary or peak > boundary["rss_end_kb"] else {
            "pass": boundary.get("pass"), "rss_end_kb": boundary["rss_end_kb"]},
        "reps": pairs,
        "gap_kb": gap_kb,
        "gap_mb": None if gap_kb is None else round(gap_kb / 1024, 1),
        "gap_pct": None if not gap_kb or not peak else round(100.0 * gap_kb / peak, 2),
    }


def _busty(*argv, timeout=None):
    cmd = [os.path.join(ROOT, "busty")] + list(argv)
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=timeout)


def _json(stdout):
    try:
        return json.loads(stdout)
    except json.JSONDecodeError:
        return None


def plan_cases():
    """The expanded plan: case ids and the exact argv each one runs."""
    done = _busty("plan", PLAN, "--json")
    data = _json(done.stdout)
    if data is None:
        raise SystemExit(f"busty plan {PLAN} printed no JSON: {done.stderr.strip()[:400]}")
    return data


def _rows(path):
    return util.read_jsonl(os.path.join(path, "samples.jsonl"))


def _summary_json(path):
    return util.read_json(os.path.join(path, "summary.json"), {}) or {}


def _median(entry, key):
    value = (entry.get(key) or {}).get("median")
    return None if value is None else value


def _case_peaks(summary, group):
    out = {}
    for variant, entry in (summary.get(group) or {}).items():
        sizes = {pattern: {"bytes": _median(size, "bytes"), "files": _median(size, "files")}
                 for pattern, size in (entry.get("sizes") or {}).items()}
        rss_mb, pss_mb = _median(entry, "rss_mb"), _median(entry, "tree_pss_mb")
        out[variant] = {
            "case": f"{group}/{variant}",
            "n": entry.get("n"), "n_ok": entry.get("n_ok"),
            "maxrss_kb": None if rss_mb is None else round(rss_mb * 1024),
            "tree_pss_kb": None if pss_mb is None else round(pss_mb * 1024),
            "sizes": sizes,
        }
        if entry.get("rss_gap"):
            gap = entry["rss_gap"]
            peak = gap.get("tree_peak_kb")
            out[variant]["gap_mb"] = gap.get("gap_mb")
            out[variant]["gap_rows_kb"] = gap.get("accounted_kb")
            out[variant]["gap_tree_peak_kb"] = peak
            # The denominator is the tree peak the gap was measured on, so a
            # percentage here and a percentage in a report mean the same thing.
            out[variant]["gap_pct"] = (round(100.0 * (gap.get("gap_kb") or 0) / peak, 2)
                                       if peak else None)
        incr = entry.get("incremental")
        if incr:
            out[variant]["incremental"] = {
                "cache_bytes": _median(incr, "cache_bytes"),
                "dep_graph_bytes": _median(incr, "dep_graph_bytes"),
            }
    return out


def _gap_by_rep(rows, group):
    """Each rep's own GAP: its tree peak minus the highest boundary it recorded.

    `time-passes` prints a pass's RSS when the pass *ends*, so the boundary is a
    point sample of the process, not the peak inside the pass. On one run the
    three reps' boundaries can differ by more than 100 MB while their tree peaks
    agree within 4 MB, so a gap quoted from one rep is one sample of that spread.
    Every rep's pair is reported and the tier quotes the range.
    """
    out = []
    for row in rows:
        if row.get("group") != group or row.get("variant") != "time_passes":
            continue
        peak, accounted = row.get("tree_rss_kb"), row.get("rss_accounted_kb")
        if not peak or not accounted:
            continue
        gap = max(0, peak - accounted)
        out.append({"rep": (row.get("rep") or 0) + 1, "tree_peak_kb": peak,
                    "accounted_kb": accounted, "gap_kb": gap,
                    "gap_pct": round(100.0 * gap / peak, 2)})
    out.sort(key=lambda r: r["gap_kb"])
    return out


def _project(points, lines):
    """The next tier's peak RSS from the last two measured points, or None."""
    points = sorted((p for p in points if p.get("lines")), key=lambda p: p["lines"])
    if len(points) < 2:
        return None
    a, b = points[-2], points[-1]
    delta = b["lines"] - a["lines"]
    if not delta or not b.get("rss_kb"):
        return None
    slope = (b["rss_kb"] - a["rss_kb"]) / delta
    return b["rss_kb"] + slope * (lines - b["lines"])


def _mb(kb):
    return "-" if not kb else f"{kb / 1024:.1f} MB"


def _bytes(n):
    if not n:
        return "-"
    for unit in ("B", "KB", "MB", "GB"):
        if n < 1024 or unit == "GB":
            return f"{int(n)} B" if unit == "B" else f"{n:.1f} {unit}"
        n /= 1024


def _ladder(wanted, all_names):
    """Which rungs a run was asked for, and whether that is the whole ladder.

    `wanted` is what the caller typed or None for "every tier"; `requested` is
    that set in the fixture's order, because the ladder is climbed in that order
    and a caller's order is not a measurement. A duplicate or a reordering of the
    full set is the full ladder, and naming no tier at all is bad input rather
    than a run that measured nothing: a gate that passes on an empty plan is the
    one failure this record exists to prevent.
    """
    whole = list(all_names)
    if wanted is None:
        return {"requested": whole, "of": whole, "partial": False}
    taken = set(wanted)
    requested = [n for n in whole if n in taken]
    if not requested:
        raise ValueError("--tiers named no rung of %s: %r" % (", ".join(whole), wanted))
    return {"requested": requested, "of": whole, "partial": taken != set(whole)}


def _summary(payload) -> str:
    """Markdown for the workflow's job summary: peaks, bytes, and the slope."""
    lines = ["### memory tiers", ""]
    if payload.get("floor_kb"):
        lines += [f"floor {_mb(payload['floor_kb'])} (`rustc --version`, exact `ru_maxrss`)"
                  f" · ceiling {payload.get('ceiling_mb')} MB", ""]
    ladder = payload.get("ladder") or {}
    if ladder.get("partial"):
        # A fraction prints its denominator: two rows below are not the ladder.
        lines += [f"**a sample of the ladder: {len(ladder['requested'])} of "
                  f"{len(ladder['of'])} rungs ({', '.join(ladder['requested'])})** — the "
                  f"rows below are those rungs only; the rest of the ladder was not "
                  f"measured here. The published numbers come from a full ladder on "
                  f"master.", ""]
    lines.append("| Tier | Lines | rlib peak RSS | rlib peak PSS | GAP | rlib bytes | rmeta bytes |")
    lines.append("|---|---:|---:|---:|---:|---:|---:|")
    for tier in payload.get("tiers") or []:
        rlib = (tier.get("cases") or {}).get("rlib") or {}
        meta = (tier.get("cases") or {}).get("metadata") or {}

        def size(case, glob):
            return _bytes(((case.get("sizes") or {}).get(glob) or {}).get("bytes"))

        tp = (tier.get("cases") or {}).get("time_passes") or {}
        gap, pct = tp.get("gap_mb"), tp.get("gap_pct")
        shown = ("-" if gap is None else
                 f"{gap:.1f} MB" + ("" if pct is None else f" ({pct:.1f}%)"))
        # A GAP is a range over same-rep pairs, never one rep's sample: the pass
        # boundary is read when the pass ends, and that reading moves more
        # between reps than the gap does.
        reps = tier.get("gap_reps") or []
        if len(reps) > 1:
            lo, hi = round(reps[0]["gap_kb"] / 1024, 1), round(reps[-1]["gap_kb"] / 1024, 1)
            shown += (f"<br>{len(reps)} same-rep pairs: {lo}-{hi} MB "
                      f"({reps[0]['gap_pct']:.1f}-{reps[-1]['gap_pct']:.1f}%)")
        lines.append(f"| {tier['tier']} | {tier['lines']:,} | {_mb(rlib.get('maxrss_kb'))} | "
                     f"{_mb(rlib.get('tree_pss_kb'))} | {shown} | "
                     f"{size(rlib, '*.rlib')} | {size(meta, '*.rmeta')} |")
    pool_rep = next((t.get("pool") for t in payload.get("tiers") or [] if t.get("pool")), None)
    if pool_rep:
        pw, share = pool_rep.get("per_worker") or {}, pool_rep.get("share_mb")
        lines += ["", "### the pool (100k, 16 codegen units, 1/2/4 workers)", "",
                  "| Workers | peak RSS | per worker |", "|---:|---:|---:|"]
        for w in (1, 2, 4):
            per = (f"marginal {_mb(pw.get('marginal_kb'))} · "
                   f"standalone {_mb(pw.get('standalone_kb'))}" if w == 4 else "")
            lines.append(f"| {w} | {_mb(pw['peaks_kb'].get(str(w)))} | {per} |")
        band = pw.get("floor_band_mb") or [None, None]
        lines.append(f"| `/bin/true` (instrument floor; band {band[0]}–{band[1]} MB) | "
                     f"{_mb(pw.get('instrument_floor_kb'))} | |")
        lines.append(f"| `rustc --version` (empty pool) | {_mb(pw.get('pool_floor_kb'))} | |")
        lines += ["", f"one codegen unit's MIR share `(X − floor)/16` = **{share} MB** "
                      f"(`X` = {pool_rep.get('frontend_mb')} MB at `codegen_crate` start)"]
        for name, reading in (pool_rep.get("readings") or {}).items():
            per = pw.get("marginal_mb" if name == "marginal" else "standalone_mb")
            lines += ["", f"- **{name}** {per} MB per worker → K {reading.get('K')} "
                          f"(spread {_mb(reading.get('spread_kb'))} MB), "
                          f"n* = W(1+K) = {reading.get('n_star')}: {reading.get('verdict')}"]
        decided = pool_rep.get("decided") or {}
        lines += ["", f"**decided:** {decided.get('verdict')}"
                  + (f" — {decided.get('caveat')}" if decided.get("caveat") else "")]
        lines += ["", f"the plan uses **{pool_rep.get('recommend')}** — {pool_rep.get('why')}"]
    series = next((t.get("series") for t in payload.get("tiers") or [] if t.get("series")), None)
    if series:
        boundary = series.get("highest_boundary") or {}
        inside = series.get("inside") or {}
        window = series.get("above_boundary") or {}
        if series.get("peak_above_all_rows"):
            has = series.get("codegen_crate_rows_in_table") or 0
            where = (f"the peak is above every pass row, held from t={window.get('first_s')} s "
                     f"to t={window.get('last_s')} s "
                     f"({window.get('samples')} samples), in the codegen phase "
                     f"(`codegen_crate`: {has} row(s) in the table"
                     + (", so the capture cut the row" if not has else "") + ")")
        else:
            where = f"the peak is inside `{inside.get('pass')}`"
        share = ("" if series.get("gap_pct") is None
                 else f" ({series['gap_pct']:.1f}%)")
        lines += ["", "### the 500k RSS series", "",
                  f"tree peak **{_mb(series.get('tree_peak_kb'))}** at "
                  f"{series.get('peak_at_s')} s, highest boundary "
                  f"{_mb(boundary.get('rss_end_kb'))} (`{boundary.get('pass')}`); "
                  f"{where}; GAP **{_mb(series.get('gap_kb'))}{share}**. "
                  f"Both halves are rep {series.get('rep')}'s "
                  f"(`{series.get('pairing')}`, table "
                  f"{series.get('table_rows')} rows at `{series.get('table_path')}`). "
                  f"The series is at `{series.get('path')}`."]
        reps = series.get("reps") or []
        if len(reps) > 1:
            lines += ["", "every same-rep pair in this run, so the spread is visible "
                          "and no one pair is mistaken for the gap:", "",
                      "| rep | tree peak | highest boundary | boundary pass | GAP |",
                      "|---:|---:|---:|---|---:|"]
            for pair in reps:
                lines.append(f"| {pair['rep']} | {_mb(pair['tree_peak_kb'])} | "
                             f"{_mb(pair['boundary_kb'])} | `{pair['boundary_pass']}` | "
                             f"{round(pair['gap_kb'] / 1024, 1)} MB "
                             f"({pair['gap_pct']:.2f}%) |")
    for name, declined in (payload.get("declined") or {}).items():
        lines += ["", f"- **{name} declined** — {declined}"]
    for variant, table in (payload.get("slope") or {}).items():
        overall = table.get("overall")
        if not overall:
            continue
        lines += ["", f"{variant}: {overall['bytes_per_line']} bytes/line, "
                      f"{overall['rss_kb_per_line']} kB/line between {overall['from']} and "
                      f"{overall['to']}" +
                      (f"; the fixed floor stops dominating at {table['floor_cross_lines']:,} "
                       f"lines" if table.get("floor_cross_lines") else "")]
    for tier in payload.get("tiers") or []:
        for key, why in ((tier.get("gate") or {}).get("declined_rows") or {}).items():
            lines += ["", f"- {key} {why}"]
    for failure in payload.get("failed") or []:
        lines += ["", f"**failed** {failure}"]
    if payload.get("error"):
        lines += ["", f"**error** {payload['error']}"]
    lines.append("")
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="memory_tiers", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tiers", help="comma-separated tier names; default: every tier in "
                                    "fixtures/tiers.json, ascending")
    ap.add_argument("--budget-s", type=float, default=900, help="wall budget per tier run")
    ap.add_argument("--out", default="memory")
    ap.add_argument("--ceiling-mb", type=float)
    ap.add_argument("--progress", action="store_true")
    args = ap.parse_args(argv)

    def log(message):
        if args.progress:
            print(message, file=sys.stderr, flush=True)

    out = os.path.join(ROOT, args.out)
    os.makedirs(out, exist_ok=True)
    ceiling_mb = args.ceiling_mb or 5500.0

    def finish(payload, code):
        payload["ceiling_mb"] = ceiling_mb
        util.write_json(os.path.join(out, "gate.json"), payload)
        with open(os.path.join(out, "summary.md"), "w") as f:
            f.write(_summary(payload))
        json.dump(payload, sys.stdout, indent=2)
        sys.stdout.write("\n")
        sys.exit(code)

    def bad(message, **extra):
        # Bad input is one JSON object and exit 2, never a bare stderr line.
        finish({"ok": False, "error": message, **extra}, 2)

    try:
        defs = fixture.definitions(ROOT)
        ceiling_mb = args.ceiling_mb or float(defs.get("ceiling_mb") or 5500)
        all_names = [t["name"] for t in defs["tiers"]]
        wanted = None
        if args.tiers is not None:
            wanted = [t.strip() for t in args.tiers.split(",") if t.strip()]
            missing = [n for n in wanted if n not in all_names]
            if missing:
                raise SystemExit(f"busty: no such tier: {', '.join(missing)}")
        try:
            ladder = _ladder(wanted, all_names)
        except ValueError as exc:
            raise SystemExit(str(exc))
        names = ladder["requested"]
        by_tier = {t["name"]: int(t["lines"]) for t in defs["tiers"]}
        cases = plan_cases()
    except SystemExit as exc:
        if isinstance(exc.code, str):
            bad(exc.code)
        raise

    expected, commands = {}, {}
    for case in cases.get("cases") or []:
        group = case.get("group")
        if group in by_tier:
            expected.setdefault(group, []).append(case["id"])
            commands.setdefault(group, {})[case.get("variant")] = case.get("run")

    util.write_json(os.path.join(out, "plan.json"), cases)

    # The floor first: `rustc --version` alone. Its exact per-process peak is what
    # every tier's slope has to outweigh, so it is gated like any other case.
    log("floor")
    done = _busty("run", "--plan", PLAN, "--only", "floor", "--budget-s", "120", "--json")
    floor_run = _json(done.stdout)
    if done.returncode == 3:
        finish({"ok": False, "error": "the floor run ran out of its 120 s budget"}, 3)
    if not (floor_run or {}).get("path"):
        bad("the floor run produced no run directory",
            detail=(floor_run or {}).get("error") or (done.stderr or "").strip()[-800:])
    floor_rows = _rows(floor_run["path"])
    # The floor cannot decline: `rustc --version` never needs the runner's memory,
    # so a killed floor sample is a broken measurement, not a ceiling. Every rep the
    # plan scheduled has to be present as well, or the floor is averaged over
    # whatever survived.
    floor_reps = next((int(c.get("reps") or 0) for c in cases.get("cases") or []
                       if c.get("id") == FLOOR_CASE), 0)
    floor_gate = gate.check(floor_rows, expected=[FLOOR_CASE], declinable=False)
    if not floor_gate["ok"] or floor_gate["declined_rows"] or             (floor_reps and floor_gate["counts"]["ok"] < floor_reps):
        failed = list(floor_gate["failed"])
        for key, why in floor_gate["declined_rows"].items():
            failed.append(f"{key}: {why} (the floor cannot be declined)")
        if floor_reps and floor_gate["counts"]["ok"] < floor_reps:
            failed.append(f"{FLOOR_CASE}: {floor_gate['counts']['ok']} of {floor_reps} "
                          f"floor reps recorded")
        finish({"ok": False, "error": "the floor case failed the gate",
                "failed": failed, "floor": floor_gate}, 2)
    floor_kb = round(sum(r["maxrss_kb"] for r in floor_rows if r.get("maxrss_kb"))
                     / len([r for r in floor_rows if r.get("maxrss_kb")]))

    tiers, declined, points, failures, budget = [], {}, {}, [], []
    ceiling, budget_out = None, False
    attempted_names = set()
    for name in names:
        if ceiling is not None:
            declined[name] = ceiling["reason"]
            continue
        attempted_names.add(name)
        lines = by_tier[name]
        if not expected.get(name):
            failures.append(f"{name}: the plan scheduled no cases for this tier")
            break
        log(f"generate {name}")
        try:
            generated = fixture.generate(ROOT, name)
        except SystemExit as exc:
            # A tier that cannot be generated is bad input: one JSON object and
            # exit 2, not a bare stderr line with plan.json written and no gate.json.
            if isinstance(exc.code, str):
                failures.append(f"{name}: {exc.code}")
                break
            raise
        log(f"run {name}")
        done = _busty("run", "--plan", PLAN, "--only", name, "--budget-s",
                      str(args.budget_s), "--json")
        run = _json(done.stdout)
        if not (run or {}).get("path"):
            failures.append(f"{name}: busty run produced no run directory: "
                            f"{(run or {}).get('error') or (done.stderr or '').strip()[:300]}")
            break
        if done.returncode == 3:
            # A wall this runner could not afford is not a verdict on the compiler.
            # It is a note -- the ladder stopped short of the tiers below, and the
            # row for each measured tier stands -- so it annotates and passes while a
            # ceiling breach or a lost measured tier still fails. Every tier this
            # runner did measure cleared its floor; that is the finding, and hiding it
            # behind a red step on a timeout teaches everyone to ignore the step.
            budget.append(f"{name}: the {args.budget_s:g} s budget ran out "
                          f"({run.get('counts')})")
            budget_out = True
            break
        util.write_json(os.path.join(out, f"run-{name}.json"), run)
        rows, summary = _rows(run["path"]), _summary_json(run["path"])
        # The gate decides per row: a sample the kernel killed for memory is a
        # declined metric, every other failure this tier recorded is real and must
        # not be excused by a ceiling.
        spent = gate.exhausted_cases(rows)
        gated = gate.check(rows, expected=expected.get(name, []))
        peaks = _case_peaks(summary, name)
        peak_kb = max((p.get("maxrss_kb") or 0) for p in peaks.values()) if peaks else 0
        record = {"tier": name, "lines": lines, "generated": generated,
                  "run": run.get("run"), "path": run["path"], "commands": commands.get(name),
                  "cases": peaks, "peak_mb": round(peak_kb / 1024, 1) if peak_kb else None,
                  "gap_reps": _gap_by_rep(rows, name), "gate": gated}
        numbers = util.read_json(os.path.join(run["path"], "numbers.json"), {}) or {}
        if name == POOL_GROUP:
            # K is the 100k tier's whole point here: a pool that measured no peak,
            # or an X the pass table did not carry, is a red result and not a
            # missing row.
            pool_report = _pool_report(summary, floor_kb, numbers)
            record["pool"] = pool_report
            if (pool_report.get("decided") or {}).get("K") is None:
                failures.append(
                    f"{name}: K is unavailable: per-worker "
                    f"{pool_report['per_worker'].get('marginal_mb')} MB marginal / "
                    f"{pool_report['per_worker'].get('standalone_mb')} MB standalone "
                    f"against a {pool_report.get('share_mb')} MB MIR share")
                tiers.append(record)
                break
        if name == SERIES_GROUP:
            series = _series(rows, numbers, name, run["path"])
            record["series"] = series
            if not series:
                failures.append(f"{name}: the time_passes case kept no RSS series, so "
                                f"the pass the GAP sits in is unnamed")
                tiers.append(record)
                break
            if series.get("pairing") != "same_rep":
                # The peak and the boundary it is subtracted from have to be the
                # same build's. A band whose ends are two reps is not a band, so
                # a run without a per-rep table fails here instead of quoting it.
                failures.append(
                    f"{name}: the series and the pass table are not from one rep "
                    f"({series.get('pairing')}, rep {series.get('rep')}), so the GAP "
                    f"would subtract another rep's boundary")
            if not series.get("codegen_crate_rows_in_table"):
                # The row that names the peak is the one a capture cuts first.
                failures.append(
                    f"{name}: rep {series.get('rep')}'s whole table has no "
                    f"`codegen_crate` row, so the pass the peak sits in is unnamed")
            if series.get("boundary_matches_row") is False:
                failures.append(
                    f"{name}: the paired rep's highest boundary disagrees with the "
                    f"one its own row recorded, so the GAP crosses reps")
        tiers.append(record)
        if not gated["ok"]:
            failures.extend(gated["failed"])
            break
        if not gated["counts"]["ok"]:
            failures.append(f"{name}: every case was declined, so the tier measured "
                            f"nothing to success ({gated['counts']})")
            break
        if not peak_kb:
            # A tier that measured nothing must not be recorded as measured: the
            # empty table row is the same silent no-op this plan exists to expose.
            failures.append(f"{name}: no case recorded a peak RSS, so the tier measured "
                            f"nothing ({gated['counts']})")
            break
        for variant, case in peaks.items():
            if variant.startswith("pool-"):
                # The pool and its floor are one tier's K, not a rung on the ladder.
                continue
            if case.get("case") in spent or not case.get("maxrss_kb"):
                continue
            size = next(iter((case.get("sizes") or {}).values()), {})
            points.setdefault(variant, []).append({
                "tier": name, "lines": lines,
                "bytes": size.get("bytes") or 0,
                "rss_kb": case["maxrss_kb"],
                # Null stays null: an unmeasured PSS endpoint must not enter the
                # slope as a zero and invent a pss_kb_per_line.
                "pss_kb": case.get("tree_pss_kb"),
            })

        # Only now, with this tier gated, decide whether anything larger is
        # runnable: either this tier already used the runner's memory, or the
        # measured slope says the next one would.
        bigger = [n for n in names if by_tier[n] > lines and n not in declined]
        reason = None
        if spent:
            reason = f"died allocating ({next(iter(spent.values()))}); larger tiers declined"
        elif peak_kb and peak_kb / 1024 >= ceiling_mb:
            reason = (f"peaked at {record['peak_mb']} MB, at or above the {ceiling_mb:g} MB "
                      f"the runner can hold; larger tiers declined")
        elif bigger:
            projected = _project(points.get("rlib", []), by_tier[bigger[0]])
            if projected and projected / 1024 >= ceiling_mb:
                reason = (f"{bigger[0]} declined: projected {round(projected / 1024, 1)} MB "
                          f"from the measured {record['peak_mb']} MB at {lines} lines, above "
                          f"the {ceiling_mb:g} MB ceiling")
        if reason:
            ceiling = {"tier": name, "lines": lines, "peak_mb": record["peak_mb"],
                       "ceiling_mb": ceiling_mb, "reason": reason}
            if record["peak_mb"] and record["peak_mb"] >= ceiling_mb:
                record["at_ceiling"] = True
            for larger in bigger:
                declined[larger] = reason

    # The loop stops at the first tier that fails, so the tiers below it were never
    # run: naming them keeps "not measured" from reading as a measured tier, and
    # keeps the ceiling decision honest when it never got made.
    attempted = {tier["tier"] for tier in tiers} | attempted_names
    not_attempted = [n for n in names if n not in attempted and n not in declined]
    if (failures or budget) and not_attempted:
        stopped = tiers[-1]["tier"] if tiers else "the first tier"
        note = f"{', '.join(not_attempted)}: not attempted, the run stopped at {stopped}"
        (failures if failures else budget).append(note)

    # A measured tier at or above the ceiling is a property of the runner, not a row
    # about the compiler: it passes only if it is said out loud and makes the run red,
    # which is the difference between "this machine cannot hold the tier" and "the tier
    # measured fine". The budget case above is the opposite -- nothing was measured and
    # nothing claimed -- and that one annotates.
    for record in tiers:
        if record.get("at_ceiling"):
            failures.append("%s: peaked at %s MB, at or above the %g MB ceiling the runner "
                            "can hold, so this tier's row is a property of the machine"
                            % (record["tier"], record["peak_mb"], ceiling_mb))

    slopes = {variant: gate.slope(pts, floor_kb=floor_kb)
              for variant, pts in sorted(points.items())}
    # Which ladder this is, not only what it found: a run asked for two rungs
    # measured a sample of the ladder, and every reader of `tiers` needs the
    # denominator to say so.
    payload = {"ok": not failures, "floor_kb": floor_kb, "declined": declined,
               "not_attempted": not_attempted, "tiers": tiers, "slope": slopes,
               "failed": failures, "budget": budget, "ladder": ladder,
               "budget_s": args.budget_s}
    finish(payload, 0 if payload["ok"] else 2)


if __name__ == "__main__":
    main()
