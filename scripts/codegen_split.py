#!/usr/bin/env python3
"""Decompose the codegen phase's peak at one tier rung, and price the levers.

Generates the tier crates the `codegen-split` plan compiles, runs the plan, and
assembles **one JSON artifact** per invocation under `<out>/codegen-split.json`.
The artifact answers three questions from measured rows, never from a fit:

- `split` -- how the phase's increment divides between what LLVM holds (module IR,
  optimizer state) and what rustc holds (frontend, mono collector, CGU
  partitioning). Every figure names the pass row and window it was read from, and
  the bitcode the same build wrote is the measured payload floor under the IR.
- `shape` -- one codegen unit's build or N concurrent ones: the peak against
  `-Zthreads=1,4` and against `-Ccodegen-units=1,16,64,256`, and the per-worker
  cost `(P4 - P1) / 3` at that rung.
- `scaling` -- the same two numbers at every rung measured in this invocation,
  with the per-line slope and a labelled `measured` / `extrapolated` row.

A run whose artifact does not carry `codegen_row_present: true` for every arm is a
failed measurement, not a zero: the case that failed is named and the exit is 2.
A tier that was asked for but produced no arm is a failure too, so an empty plan
can never read as green. Exit 0 every rung measured and gated, 2 a failed case or
gate, 3 the wall budget ran out.

    ./scripts/codegen_split.py --tiers 100k --out /tmp/cg-dev --progress
    ./scripts/codegen_split.py --tiers 500k,1m --out /tmp/cg-colab
"""

import argparse
import json
import os
import statistics
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import fixture, plan as plan_mod, util  # noqa: E402

PLAN = "codegen-split"
DEFAULT_ARM = "cgu16-t4"
SINGLE_THREAD_ARM = "cgu16-t1"
BITCODE_ARM = "cgu16-t4-bc"
OPT3_ARM = "cgu16-t4-opt3"


def _busty(*argv, timeout=None, env=None, progress=False):
    """Run the CLI. With `progress`, its stderr is inherited so a detached run's
    log shows each case as it finishes: a driver whose only output is the final
    artifact is unreadable from another machine for an hour."""
    cmd = [os.path.join(ROOT, "busty")] + list(argv)
    return subprocess.run(cmd, cwd=ROOT, capture_output=not progress, text=True,
                          timeout=timeout, env=env,
                          stdout=subprocess.PIPE, stderr=None if progress else subprocess.PIPE)


def _json(text):
    try:
        return json.loads(text)
    except (json.JSONDecodeError, TypeError):
        return None


def _mb(kb):
    return None if kb is None else round(kb / 1024, 1)


def _tier_name(token: str) -> tuple:
    """("500k", 500000) for a tier name or a bare line count."""
    token = str(token).strip().lower()
    if token.isdigit():
        lines = int(token)
        return (f"{lines // 1000}k" if lines % 1000 == 0 else str(lines)), lines
    if token.endswith("k") and token[:-1].isdigit():
        # `250k` is a rung between the named tiers: the ladder is generated, so a
        # rung the fixture does not name is a line count like any other.
        return token, int(token[:-1]) * 1000
    return token, None


def _fingerprint(root: str, name: str) -> dict:
    """The tree digest, file count and line count reproduce.sh checks.

    `find ... | sort | xargs sha256sum | sha256sum` is the same recipe
    `experiments/1m-baseline/reproduce.sh` uses, so one digest means one tree.
    """
    directory = fixture.dest(root, name)
    files, total = [], 0
    for base, _, names in os.walk(directory):
        for leaf in names:
            if leaf.endswith(".rs"):
                files.append(os.path.join(base, leaf))
    files.sort()
    digest = subprocess.run(["bash", "-c",
                             "find . -name '*.rs' | LC_ALL=C sort | xargs sha256sum | sha256sum"],
                            cwd=directory, capture_output=True, text=True).stdout.split()[0]
    if not digest:
        return {"dir": os.path.relpath(directory, root), "files": 0, "lines": 0,
                "sha256": None, "error": "the tree is not on this machine"}
    lines, total = 0, 0
    for path in files:
        with open(path, "rb") as f:
            data = f.read()
        lines += data.count(b"\n")
        total += len(data)
    # `bytes` only when the tree was read here: a byte count carried over from
    # another machine is a claim, and a 0 for a tree that was never opened is worse.
    return {"dir": os.path.relpath(directory, root), "files": len(files),
            "lines": lines, "sha256": digest, "bytes": total}


def _rows(run_path):
    return util.read_jsonl(os.path.join(run_path, "samples.jsonl"))


def _numbers(run_path):
    return util.read_json(os.path.join(run_path, "numbers.json"), {}) or {}


def _median(values):
    values = [v for v in values if v is not None]
    return statistics.median(values) if values else None


def _phase(slot, name):
    return ((slot.get("phases") or {}).get(name)) or {}


def _arms(numbers, samples):
    """{tier: {arm: {...}}} from the run's own numbers and sample rows."""
    split = ((numbers.get("probes") or {}).get("codegen_split_by_case") or {})
    peaks, sizes, exits, walls = {}, {}, {}, {}
    for row in samples:
        tier, _, arm = row["case"].partition("/")
        if row.get("maxrss_kb"):
            peaks.setdefault(tier, {}).setdefault(arm, []).append(row["maxrss_kb"])
        if row.get("tree_rss_kb"):
            peaks.setdefault(tier, {}).setdefault(f"{arm}#tree", []).append(row["tree_rss_kb"])
        if row.get("wall_ms"):
            walls.setdefault(tier, {}).setdefault(arm, []).append(row["wall_ms"])
        exits.setdefault(tier, {})[arm] = row.get("exit")
        for pattern, size in (row.get("sizes") or {}).items():
            sizes.setdefault(tier, {}).setdefault(arm, {}).setdefault(pattern, []).append(
                size.get("bytes"))
    out = {}
    for case_id, slot in split.items():
        tier, _, arm = case_id.partition("/")
        entry = out.setdefault(tier, {}).setdefault(arm, {})
        reps = [slot.get("by_rep", {})[k] for k in sorted(slot.get("by_rep", {}))]
        # A rep that could not see `codegen_crate` poisons the arm: the arm's
        # verdict is the AND over its reps, never the last one's.
        present = all(r.get("codegen_row_present") for r in reps) if reps else False
        entry.update({
            "maxrss_kb": _median(peaks.get(tier, {}).get(arm)),
            "tree_peak_kb": _median(peaks.get(tier, {}).get(f"{arm}#tree")),
            "wall_ms": _median(walls.get(tier, {}).get(arm)),
            "exit": exits.get(tier, {}).get(arm),
            "codegen_row_present": present,
            "pass_rows": _median([r.get("pass_rows") for r in reps]),
            "rows_missing_required": sorted({m for r in reps
                                             for m in (r.get("rows_missing_required") or [])}),
            "rows_expected": (reps[-1] if reps else {}).get("rows_expected"),
            "phases": (reps[-1] if reps else {}).get("phases"),
            "artifact": (reps[-1] if reps else {}).get("artifact"),
            "rss_samples": (reps[-1] if reps else {}).get("rss_samples"),
            "rss_interval_s": (reps[-1] if reps else {}).get("rss_interval_s"),
            "reps": len(reps),
            "per_rep_maxrss_kb": [r.get("maxrss_kb") for r in reps],
        })
        got = sizes.get(tier, {}).get(arm, {})
        if got:
            entry["sizes"] = {pattern: {"bytes": _median(vals), "files": None}
                              for pattern, vals in got.items()}
    for tier, by_arm in out.items():
        for arm, entry in by_arm.items():
            entry["maxrss_mb"] = _mb(entry.get("maxrss_kb"))
            entry["tree_peak_mb"] = _mb(entry.get("tree_peak_kb"))
            entry["wall_s"] = None if entry.get("wall_ms") is None else round(entry["wall_ms"] / 1000, 2)
    return out


def _host() -> dict:
    """The facts a peak needs to be read against, recorded by this process."""
    try:
        mem_kb = int(open("/proc/meminfo").read().split("MemTotal:")[1].split()[0])
    except (OSError, IndexError, ValueError):
        mem_kb = None
    nproc = subprocess.run(["nproc"], capture_output=True, text=True).stdout.strip()
    return {"nproc": int(nproc) if nproc.isdigit() else None, "mem_total_kb": mem_kb,
            "kernel": os.uname().release,
            "rustc": subprocess.run(["rustc", "-Vv"], capture_output=True, text=True).stdout
            .splitlines()[0] if subprocess.run(["bash", "-c", "command -v rustc"],
                                               capture_output=True).returncode == 0 else None}


def _bitcode_bytes(entry) -> int:
    total = 0
    for pattern, size in (entry.get("sizes") or {}).items():
        if pattern.endswith(".bc") and size.get("bytes"):
            total += int(size["bytes"])
    return total


def split_block(arms: dict) -> dict:
    """The phase increment, split by the rows that hold it.

    Units are kB throughout (the project's unit: kB/1024), so a row can be
    subtracted from a `ru_maxrss` or a tree peak without a unit change nobody sees.
    """
    default = arms.get(DEFAULT_ARM) or {}
    phases = default.get("phases") or {}
    crate = _phase(default, "codegen_crate")
    ir = _phase(default, "codegen_to_LLVM_IR")
    mono = _phase(default, "monomorphization_collector_graph_walk")
    part = _phase(default, "partition_and_assert_distinct_symbols")
    passes = _phase(default, "LLVM_passes")
    link = _phase(default, "link_binary")
    bc_arm = arms.get(BITCODE_ARM) or {}
    bc_bytes = _bitcode_bytes(bc_arm)
    bc_kb = int(bc_bytes / 1024) if bc_bytes else None
    if not crate or not ir:
        return {"error": "the default arm carries no codegen_crate/codegen_to_LLVM_IR row"}
    peak_kb = default.get("maxrss_kb")
    tree_kb = default.get("tree_peak_kb")
    increment = ir["rss_end_kb"] - crate["rss_start_kb"]
    opt_transient = None
    if passes.get("window_peak_kb") and ir.get("rss_end_kb"):
        # Signed on purpose: when it is negative the phase never rose above the
        # level the IR build left, which is a finding (the optimizer frees as much
        # as it adds), not a zero to clamp away.
        opt_transient = passes["window_peak_kb"] - ir["rss_end_kb"]
    return {
        "arm": DEFAULT_ARM,
        "opt_level": "0",
        "unit": "kB (1024 B), lower-case field names say so",
        "frontend_at_codegen_start_kb": crate.get("rss_start_kb"),
        "frontend_at_codegen_start_mb": _mb(crate.get("rss_start_kb")),
        "mono_collector_increment_kb": mono.get("increment_kb"),
        "mono_collector_window_peak_kb": mono.get("window_peak_kb"),
        "partition_increment_kb": part.get("increment_kb"),
        "ir_build_increment_kb": increment,
        "ir_build_increment_mb": _mb(increment),
        "ir_build_end_kb": ir.get("rss_end_kb"),
        "optimizer_window_peak_kb": passes.get("window_peak_kb"),
        "optimizer_transient_above_ir_kb": opt_transient,
        "optimizer_transient_above_ir_mb": _mb(opt_transient),
        "optimizer_window_s": passes.get("seconds"),
        "optimizer_window_samples": passes.get("samples"),
        "llvm_bitcode_bytes": bc_bytes or None,
        "llvm_bitcode_kb": bc_kb,
        # Measured floors and ceilings. The bitcode is what LLVM was asked to
        # serialize: its in-memory IR is at least that, so rustc's own share of
        # the IR-build increment is at most `increment - bitcode`.
        "rustc_share_upper_kb": (increment - bc_kb) if bc_kb is not None else None,
        "llvm_share_lower_kb": bc_kb,
        "process_peak_kb": peak_kb,
        "process_peak_mb": _mb(peak_kb),
        "tree_peak_kb": tree_kb,
        "link_window_peak_kb": link.get("window_peak_kb"),
        "arm_peaks_kb": {arm: entry.get("maxrss_kb") for arm, entry in sorted(arms.items())},
        "reps_basis": "peaks are medians over the arm's reps; phases are the last "
                      "rep's rows, and its peak is beside them in the artifact",
        "arms_measured": len(arms),
    }


def _arm_split(entry: dict) -> dict:
    """One arm's own rows: its frontend, its IR increment and its peak."""
    phases = entry.get("phases") or {}
    crate = phases.get("codegen_crate") or {}
    ir = phases.get("codegen_to_LLVM_IR") or {}
    if not crate or not ir:
        return {"declined": entry.get("declined") or "no codegen rows"}
    return {"frontend_kb": crate.get("rss_start_kb"),
            "ir_increment_kb": ir.get("rss_end_kb", 0) - crate.get("rss_start_kb", 0),
            "ir_end_kb": ir.get("rss_end_kb"),
            "peak_kb": entry.get("maxrss_kb"),
            "bitcode_bytes": _bitcode_bytes(entry) or None}


def _duplication(arms: dict) -> dict:
    """How much of the IR increment is the CGU split rather than the crate.

    `cgu1-t1` holds the whole crate in one module; `cgu16-t1` is the default
    split at the same worker count. The difference is what the split adds:
    per-module LLVM state plus each module's own copies of the shared generics.
    It is measured, it is addressable by policy (fewer units, or a feed that
    builds one item at a time), and it is not LLVM's irreducible payload.
    """
    one = (arms.get("cgu1-t1") or {}).get("phases") or {}
    sixteen = (arms.get("cgu16-t1") or {}).get("phases") or {}
    if not one or not sixteen:
        return {"error": "both cgu1-t1 and cgu16-t1 are needed to price the split"}
    def increment(phases):
        crate = phases.get("codegen_crate") or {}
        ir = phases.get("codegen_to_LLVM_IR") or {}
        if not crate or not ir:
            return None
        return ir.get("rss_end_kb", 0) - crate.get("rss_start_kb", 0)
    a, b = increment(one), increment(sixteen)
    if a is None or b is None:
        return {"error": "a split increment is missing"}
    return {"cgu1_ir_increment_kb": a, "cgu16_ir_increment_kb": b,
            "split_cost_kb": b - a, "split_cost_mb": _mb(b - a),
            "share_of_cgu16_increment_pct": round(100.0 * (b - a) / b, 1) if b else None,
            "basis": "same crate, same worker count (1), only -Ccodegen-units differs"}


def shape_block(arms: dict) -> dict:
    """One unit's build or N concurrent: threads, CGU count, per-worker cost."""
    peaks = {arm: entry.get("maxrss_kb") for arm, entry in arms.items()
             if entry.get("maxrss_kb")}
    single = peaks.get(SINGLE_THREAD_ARM)
    four = peaks.get(DEFAULT_ARM)
    # Only the pure four-worker CGU arms: the save-temps and opt3 arms are the
    # same split with one knob changed, and pricing them as part of the sweep is
    # how an 11% identical-build spread gets read as a codegen-units effect.
    cgu_arms = {arm: peaks.get(arm) for arm in
                ("cgu1-t1", "cgu16-t4", "cgu64-t4", "cgu256-t4") if peaks.get(arm)}
    # A spread needs at least two arms of the same worker count; max - min over one
    # arm is 0 and would read as "the cap does not move the peak".
    same_threads = {a: kb for a, kb in peaks.items()
                    if a in ("cgu16-t4", "cgu64-t4", "cgu256-t4")}
    per_worker = None if single is None or four is None else (four - single) / 3
    return {
        "peak_by_arm_kb": dict(sorted(peaks.items())),
        "per_worker_kb": round(per_worker, 1) if per_worker is not None else None,
        "per_worker_mb": _mb(per_worker),
        "per_worker_basis": "(median ru_maxrss[cgu16-t4] - median ru_maxrss[cgu16-t1]) / 3, "
                            "3 reps each, interleaved",
        # Claimable only when positive *and* wider than the identical-build spread.
        # A negative marginal is a real reading but not a per-worker cost: more
        # workers can only lower the peak by freeing a module earlier, and M6's
        # rule is that a derivative smaller than its own spread is not a number.
        # No spread (one rep) means no claim, never a claim against zero.
        "per_worker_above_noise": None if per_worker is None else
        (_spread((arms.get(DEFAULT_ARM) or {}).get("per_rep_maxrss_kb")) is not None
         and per_worker * 3 > _spread((arms.get(DEFAULT_ARM) or {}).get("per_rep_maxrss_kb"))),
        "per_worker_sign": None if per_worker is None else
        ("negative: extra workers did not add memory on this host" if per_worker < 0 else "positive"),
        "per_worker_noise_basis": "|3 x per_worker| against the spread of the default arm's own reps",
        "cgu_spread_kb": ((max(same_threads.values()) - min(same_threads.values()))
                          if len(same_threads) > 1 else None),
        "cgu_spread_mb": (_mb(max(same_threads.values()) - min(same_threads.values()))
                          if len(same_threads) > 1 else None),
        "cgu_spread_basis": "max - min over the opt-0, four-worker units arms; null "
                            "when fewer than two were measured",
        "cgu_arms": dict(sorted(cgu_arms.items())),
        "identical_build_spread_kb": _spread(
            (arms.get(DEFAULT_ARM) or {}).get("per_rep_maxrss_kb")),
        "identical_build_spread_mb": _mb(_spread(
            (arms.get(DEFAULT_ARM) or {}).get("per_rep_maxrss_kb"))),
        "opt3_peak_kb": peaks.get(OPT3_ARM),
        "opt3_over_opt0_kb": (peaks.get(OPT3_ARM) - four)
        if peaks.get(OPT3_ARM) is not None and four is not None else None,
    }


def _spread(values) -> float:
    """max - min over the reps of one arm: the spread between identical builds."""
    vals = [v for v in (values or []) if v is not None]
    return (max(vals) - min(vals)) if len(vals) > 1 else None


def _scaling(per_tier: dict) -> dict:
    """The IR increment and the per-worker cost against crate size.

    A slope is only printed between two measured rungs; the largest rung is the
    `extrapolated` row's model input, never a fit presented as a measurement.
    """
    rows = []
    for tier, parts in per_tier.items():
        split = parts.get("split") or {}
        shape = parts.get("shape") or {}
        if split.get("ir_build_increment_kb") is None:
            continue
        lines = parts.get("lines")
        rows.append({
            "tier": tier, "lines": lines,
            "ir_build_increment_kb": split["ir_build_increment_kb"],
            "per_worker_kb": shape.get("per_worker_kb"),
            "peak_kb": (parts.get("arms", {}).get(DEFAULT_ARM) or {}).get("maxrss_kb"),
            "basis": "measured",
        })
    rows.sort(key=lambda r: r["lines"] or 0)
    for i in range(1, len(rows)):
        a, b = rows[i - 1], rows[i]
        if not (a["lines"] and b["lines"]):
            continue
        # kB per line, the project's unit on the numerator; the decimal-bytes
        # column is labelled because 1 kB here is 1024 B, not 1000.
        b["ir_per_line_kb"] = round(b["ir_build_increment_kb"] / b["lines"], 4)
        b["ir_per_line_decimal_bytes"] = round(1e6 * b["ir_build_increment_kb"] * 1024
                                               / b["lines"] / 1e6, 2)
        b["ir_slope_vs_previous"] = round(
            (b["ir_build_increment_kb"] / a["ir_build_increment_kb"]), 3)
        b["line_slope_vs_previous"] = round((b["lines"] / a["lines"]), 3)
    return {"rows": rows,
            "note": "the IR increment is read at -Ccodegen-units=16 -Zthreads=4, opt 0; "
                    "a slope row is printed only between two measured rungs"}


CODEGEN_QUERIES = ("codegen_crate", "codegen_unit", "optimize_module", "codegen_module",
                   "codegen_to_LLVM_IR", "monomorphize", "collect_and_partition_mono_items",
                   "optimize", "LLVM")


def _query_table(numbers) -> dict:
    """The self-profile rows that name codegen, when the toolchain has summarize.

    The profile is a whole-crate table, so no capture can cut the row this exists
    to find - the defect M6 recorded is a `-Ztime-passes` capture problem, and this
    instrument does not share it. A profile that summarized nothing is recorded as
    an error, never as an empty table that reads like "no codegen query ran".
    """
    sp = ((numbers.get("probes") or {}).get("self_profile")) or {}
    if not sp:
        return {"present": False, "why": "no self-profile probe ran in this run"}
    if sp.get("error"):
        return {"present": False, "why": sp["error"]}
    rows = sp.get("queries") or []
    hits = [r for r in rows
            if any(word.lower() in str(r.get("query", "")).lower() for word in CODEGEN_QUERIES)]
    return {"present": bool(rows), "queries_total": len(rows),
            "codegen_query_hits": hits[:20],
            "codegen_row_present": any("codegen_crate" == str(r.get("query")) for r in rows),
            "artifact": sp.get("output"), "input": sp.get("input")}


CONTROL_BEGIN = ("<!-- codegen-split:control (rendered from evidence/plain-1m.json and "
                 "evidence/1m.json by scripts/codegen_split.py) -->")
CONTROL_END = "<!-- /codegen-split:control -->"


def render_control(plain: dict, instrumented: dict) -> str:
    """The instrument's own price, from the control run and the instrumented arms.

    `plain` is a plain_peak.py record; `instrumented` is the 1M artifact. A matched
    comparison is by thread count: the plain run's 4-worker median against the
    instrumented 4-worker arm. An unmatched subtraction is printed as its own row
    because it is not the same experiment.
    """
    by_threads = plain.get("median_by_threads_mb") or {}
    arms = ((instrumented.get("tiers") or {}).get("1m") or {}).get("arms") or {}
    lines = ["| thread count | no instrument (median of reps) | instrumented | difference |",
             "|---:|---:|---:|---:|"]
    for threads in sorted(by_threads):
        arm = f"cgu16-t{threads}"
        inst = (arms.get(arm) or {}).get("maxrss_mb")
        diff = None if inst is None else round(inst - by_threads[threads], 1)
        lines.append(f"| {threads} | {by_threads[threads]:.1f} MB | "
                     f"{'-' if inst is None else f'{inst:.1f} MB'} | "
                     f"{'-' if diff is None else f'+{diff:.1f} MB'} |")
    unmatched = {a: e.get("maxrss_mb") for a, e in arms.items()
                 if a.startswith("cgu16-t") and a.split("-t")[-1] not in by_threads}
    if unmatched:
        lines.append("")
        lines.append("Unmatched (no plain rep at that thread count, so not a difference of "
                     "one experiment): " + ", ".join(f"{a} {v:.1f} MB"
                                                     for a, v in sorted(unmatched.items())
                                                     if v is not None))
    return "\n".join(lines) + "\n"


def render_claims(payload: dict) -> str:
    """The published block, rendered only from the artifact's own rows.

    `scripts/check_codegen_claims.py` re-derives this from the same artifact and
    diffs it against the README character for character, so a number in the prose
    that the artifact does not carry fails the check instead of shipping.

    The CGU-split share prints its own denominator beside its numerator. It is
    `split_cost / cgu16_ir_increment`, both measured on the one-worker arms, and
    that denominator is **not** the `codegen increment` column, which is the
    four-worker default arm's. Pairing the share with that column read 1,955.8 MB
    beside 3,574.6 MB for a percentage of 3,685.5 MB (D-14).
    """
    lines = ["| rung | lines | frontend at codegen start | codegen increment | "
             "IR build | CGU-split share of the 1-worker increment | peak | per worker |",
             "|---|---:|---:|---:|---:|---:|---:|---:|"]
    ordered = sorted((payload.get("tiers") or {}).items(),
                     key=lambda kv: (kv[1].get("lines") or 0))
    for tier, parts in ordered:
        split = parts.get("split") or {}
        shape = parts.get("shape") or {}
        dup = parts.get("duplication") or {}
        def mb(key):
            kb = split.get(key)
            return "-" if kb is None else f"{kb / 1024:.1f} MB"
        cost, denominator = dup.get("split_cost_mb"), dup.get("cgu16_ir_increment_kb")
        share = ("-" if cost is None or not denominator else
                 f"{cost} MB of {denominator / 1024:.1f} MB "
                 f"({dup.get('share_of_cgu16_increment_pct')}%)")
        per_worker = shape.get("per_worker_mb")
        lines.append(
            f"| {tier} | {parts.get('lines'):,} | {mb('frontend_at_codegen_start_kb')} | "
            f"{mb('ir_build_increment_kb')} | {mb('ir_build_end_kb')} | "
            f"{share} | "
            f"{mb('process_peak_kb')} | "
            f"{'unclaimable' if shape.get('per_worker_above_noise') is False else (f'{per_worker} MB' if per_worker is not None else '-')} |")
    return "\n".join(lines) + "\n"


def _summary(payload: dict) -> str:
    lines = ["# codegen-split", ""]
    gate = payload.get("gate") or {}
    lines += [f"gate: `{'ok' if gate.get('ok') else 'failed'}`"
              f" (exit {gate.get('exit')}), arms {gate.get('arms')}", ""]
    for tier, parts in (payload.get("tiers") or {}).items():
        split = parts.get("split") or {}
        shape = parts.get("shape") or {}
        lines += [f"## {tier} — {parts.get('lines')} lines, fingerprint `{(parts.get('fingerprint') or {}).get('sha256', '')[:12]}`", "",
                  "| row | kB | MB |", "|---|---:|---:|"]
        for key in ("frontend_at_codegen_start_kb", "ir_build_increment_kb",
                    "optimizer_transient_above_ir_kb", "llvm_bitcode_kb",
                    "process_peak_kb"):
            kb = split.get(key)
            label = key[:-3]
            lines.append(f"| {label} | {kb if kb is not None else '-'} | "
                         f"{'-' if kb is None else round(kb / 1024, 1)} |")
        lines += ["", f"per worker: {shape.get('per_worker_mb')} MB "
                      f"(cgu16-t4 - cgu16-t1)/3; CGU spread "
                      f"{shape.get('cgu_spread_mb')} MB over 1/16/64/256", ""]
        arms = parts.get("arms") or {}
        lines += ["| arm | ru_maxrss MB | codegen row | pass rows |", "|---|---:|---|---|"]
        for arm, entry in sorted(arms.items()):
            lines.append(f"| {arm} | {entry.get('maxrss_mb')} | "
                         f"{entry.get('codegen_row_present')} | {entry.get('pass_rows')} |")
        lines.append("")
    return "\n".join(lines) + "\n"


def main(argv=None):
    ap = argparse.ArgumentParser(prog="codegen_split", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", required=True, help="artifact directory")
    ap.add_argument("--tiers", default="100k",
                    help="comma separated tier names or line counts (default 100k)")
    ap.add_argument("--budget-s", type=int, default=1800, help="wall budget for the plan")
    ap.add_argument("--progress", action="store_true")
    ap.add_argument("--run", help="assemble the artifact from an existing run directory "
                                  "instead of running the plan (the tiers must exist)")
    ap.add_argument("--arms", help="comma separated arm names to measure (default: every arm)")
    ap.add_argument("--no-generate", action="store_true",
                    help="take the fingerprints from the merged artifacts instead of "
                         "generating the tiers again (assembly of evidence already measured)")
    ap.add_argument("--merge", action="append", default=[],
                    help="merge this artifact's arms into the one written (repeatable); "
                         "used when one rung is measured in several invocations")
    args = ap.parse_args(argv)

    def log(message):
        if args.progress:
            print(message, file=sys.stderr, flush=True)

    os.makedirs(args.out, exist_ok=True)
    tiers, lines_wanted = {}, {}
    for token in [t for t in args.tiers.split(",") if t.strip()]:
        name, lines = _tier_name(token)
        defs = fixture.definitions(ROOT)
        known = {t["name"]: int(t["lines"]) for t in defs["tiers"]}
        lines = lines or known.get(name)
        if not lines:
            print(json.dumps({"error": f"unknown tier {token!r}; name it or give a line count"}),
                  file=sys.stderr)
            return 2
        if args.no_generate:
            tiers[name] = {"lines": lines}
            lines_wanted[name] = lines
            continue
        log(f"generating {name} ({lines} lines)")
        fixture.generate(ROOT, None, lines=lines, dest_dir=fixture.dest(ROOT, name))
        tiers[name] = _fingerprint(ROOT, name)
        lines_wanted[name] = lines
    if not tiers:
        print(json.dumps({"error": "no tier resolved, so nothing would be measured"}),
              file=sys.stderr)
        return 2

    plan_path = os.path.join(args.out, "plan.json")
    expanded = plan_mod.codegen_split(
        ROOT, rungs=[{"name": name, "lines": lines} for name, lines in
                     ((n, tiers[n]["lines"]) for n in tiers)])
    keep = set(tiers) | {"floor"}
    expanded["cases"] = [c for c in expanded["cases"] if c["group"] in keep]
    if args.arms:
        wanted = {a.strip() for a in args.arms.split(",") if a.strip()}
        unknown = wanted - {c["variant"] for c in expanded["cases"]}
        if unknown:
            print(json.dumps({"error": f"unknown arms {sorted(unknown)}"}), file=sys.stderr)
            return 2
        # `floor` stays: the instrument's floor is read beside every arm.
        expanded["cases"] = [c for c in expanded["cases"]
                             if c["variant"] in wanted or c["variant"] == "floor"]
    if not expanded["cases"]:
        print(json.dumps({"error": "the plan expands to zero cases for these tiers"}),
              file=sys.stderr)
        return 2
    util.write_json(plan_path, expanded)
    log(f"plan: {len(expanded['cases'])} cases for {sorted(keep)}")

    if args.run:
        info = util.read_json(os.path.join(args.run, "run.json"), {}) or {}
        run = {"path": args.run, "status": info.get("status")}
    else:
        only = ",".join(list(tiers) + ["floor"])
        log(f"running plan {plan_path} for {only}")
        res = _busty("run", "--plan", plan_path, "--only", only,
                     "--budget-s", str(args.budget_s), "--json",
                     "--progress" if args.progress else "--json",
                     progress=args.progress)
        run = _json(res.stdout) or {}
    if not run.get("path"):
        payload = {"tool": "codegen-split", "error": "the plan produced no run",
                   "stderr": (res.stderr or "")[-2000:], "exit": res.returncode,
                   "gate": {"ok": False, "exit": 2, "why": "no run directory"}}
        util.write_json(os.path.join(args.out, "codegen-split.json"), payload)
        print(json.dumps(payload))
        return 3 if res.returncode == 3 else 2

    numbers = _numbers(run["path"])
    samples = _rows(run["path"])
    arms = _arms(numbers, samples)
    sources = []
    for earlier in args.merge:
        try:
            with open(earlier) as f:
                other = json.load(f)
        except (OSError, ValueError) as exc:
            print(json.dumps({"error": f"{earlier}: {exc}"}), file=sys.stderr)
            return 2
        # Provenance travels with the arms: an artifact assembled from earlier
        # artifacts must still name the host, the rustc and the run each rung was
        # measured on, or it cannot be tied to a machine at all.
        sources.append({"artifact": earlier, "run": other.get("run"),
                        "rustc": other.get("rustc"), "host": other.get("host"),
                        "generated_at": other.get("generated_at"),
                        "rungs": sorted((other.get("tiers") or {}).keys())})
        for key in ("rustc", "host", "run"):
            if not numbers.get(f"__{key}") and other.get(key):
                numbers[f"__{key}"] = other[key]
        for tier, parts in (other.get("tiers") or {}).items():
            for arm, entry in (parts.get("arms") or {}).items():
                arms.setdefault(tier, {}).setdefault(arm, entry)
            # Only rungs this invocation asked for: an artifact that carries an
            # unmeasured shell for another rung must not add it to this one.
            if parts.get("fingerprint") and tier in tiers:
                fp = dict(parts["fingerprint"])
                if not fp.get("bytes"):
                    # A zero here was never a zero: it is a tree that was not read
                    # by this machine. Drop the field rather than publish 0 bytes
                    # beside 8,570 files.
                    fp.pop("bytes", None)
                tiers[tier] = fp
    per_tier = {}
    failures = []
    dropped = {}
    # A tier whose arms are all absent is not a rung: a driver that assembled two
    # invocations carries an empty shell for a rung it did not measure, and
    # quoting it as a row of dashes would be a hole dressed as a table.
    for name in list(arms):
        if not arms[name]:
            dropped[name] = "no arm measured in any artifact this invocation read"
    for name, fingerprint in tiers.items():
        if name in dropped:
            continue
        by_arm = arms.get(name) or {}
        if not by_arm:
            failures.append(f"{name}: no arm produced a codegen_split probe row")
        for arm, entry in sorted(by_arm.items()):
            if entry.get("codegen_row_present") is not True:
                failures.append(f"{name}/{arm}: codegen_row_present is not true "
                                f"(missing {entry.get('rows_missing_required')})")
            # A non-zero exit is data when the arm is a probe of a shape the host
            # may refuse (a single module at 1M can outgrow the runtime) and a
            # failure when it is the default shape every comparison is read from.
            if entry.get("exit") not in (0, None) and arm == DEFAULT_ARM:
                failures.append(f"{name}/{arm}: exit {entry.get('exit')} on the "
                                f"shape the split is read from")
            elif entry.get("exit") not in (0, None):
                entry["declined"] = f"exit {entry.get('exit')}: not a peak, a refused arm"
        parts = {"tier": name, "lines": fingerprint["lines"],
                 "fingerprint": fingerprint, "arms": by_arm,
                 "split": split_block(by_arm), "shape": shape_block(by_arm),
                 "arm_splits": {arm: _arm_split(entry) for arm, entry in by_arm.items()},
                 "duplication": _duplication(by_arm),
                 "query_table": _query_table(numbers)}
        per_tier[name] = parts
    payload = {
        "tool": "codegen-split",
        "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "rustc": ((numbers.get("inventory") or {}).get("rustc")
                  or numbers.get("__rustc") or ""),
        # An assembled artifact names the runs it was built from and leaves the
        # host of record to them: measuring here and merging there are different
        # claims, and one field must not carry both.
        "run": run.get("path") if not sources else None,
        "source_runs": [s["run"] for s in sources if s.get("run")],
        "sources": sources,
        "host": _host() if not sources else None,
        "host_note": ("measured by this process" if not sources else
                      "assembled from source_runs; each source's own host is in sources[]"),
        "tiers": per_tier,
        "scaling": _scaling(per_tier),
        "gate": {"ok": not failures, "arms": sum(len(p["arms"]) for p in per_tier.values()),
                 "failures": failures, "dropped": dropped,
                 "exit": 0 if not failures else 2},
    }
    payload["gate"]["exit"] = 3 if run.get("status") == "budget" else payload["gate"]["exit"]
    util.write_json(os.path.join(args.out, "codegen-split.json"), payload)
    with open(os.path.join(args.out, "summary.md"), "w") as f:
        f.write(_summary(payload))
    with open(os.path.join(args.out, "claims.md"), "w") as f:
        f.write(render_claims(payload))
    print(json.dumps(payload))
    return payload["gate"]["exit"]


if __name__ == "__main__":
    sys.exit(main())
