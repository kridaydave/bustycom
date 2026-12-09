#!/usr/bin/env python3
"""Peak memory, head to head: `bustc` against `rustc` compiling the same crate.

The bar this repository is built on is 10x less peak memory than rustc, and
until this instrument existed no committed number backed it. Every memory figure
elsewhere measures one side: the rustc tiers (`memory_tiers.py`), the store's own
process (`store_peak.py`), the phase stamps (`compiler_slice.py`). This measures
both compilers on the same bytes, in one session, on one host.

Two arms, one argv. Each input is compiled by `rustc` and by `bustc` with the
identical command line -- `--edition`, `--crate-name`, `--crate-type lib`, one
source path, one `-o` -- so what differs between the arms is the compiler and
nothing else. Neither arm goes through `cargo`: a peak that included the driving
cargo would be a peak of the build system. The repository's own plans compile a
tier this way already (`costs-10x`'s `10k/rlib` case is this argv), so the peak
measured here is of the same work the published rustc peaks describe.

Inputs come in two classes:

  tier      a crate from `fixtures/tiers.json`, written by `harness.core.fixture`
            -- the sizes the 10x claim is about (10k and 100k lines by default).
  portable  a crate this script generates itself from the subset `bustc`
            implements today: free functions, named-field structs with inherent
            impls, unit and payload enums read by `match`, `while`, `if`, `u64`
            arithmetic. It exists because a compiler that refuses an input has
            no peak to report, and the ratio has to be shown to hold or move with
            scale on inputs both compilers actually accept.

Per arm and rep:

  process peak   `wait4` ru_maxrss, kB. The exact high-water mark of the compiler
                 process, from the instrument every peak here is read from.
  tree peak      the sum of VmRSS over the compiler's process tree, 10 ms
                 sampler. It counts a backend the compiler spawns; on a single
                 process it reads at or just under ru_maxrss.
  tree PSS       the same tree, Pss, so a shared page is not counted per process.
  wall           recorded on every row and never gated: a shared runner cannot
                 claim it, and RSS and byte counts survive one.

Reps are interleaved and the order alternates (`rustc` then `bustc`, then
`bustc` then `rustc`), so a box that gets busier mid-sweep moves both arms
together instead of charging one of them. The ratio is the median of the paired
per-rep ratios with the observed range beside it.

A ratio is only reported when it clears the instrument's noise. The floor is the
larger of the two arms' run-to-run spread (1.4826 x MAD, the statistic
`stats.compare` calls `noise_floor_abs`) and their full observed ranges, carried
into ratio space against the bustc median; a ratio at or below `1 + floor/bustc`
is refused and the row says so instead of quoting it.
`noise.level` and `can_claim_differences` are read from the host before and after
the sweep and recorded as `busty` records them.

A refusal is data, not a zero. When `bustc` exits non-zero the row's status is
`refused` and carries the first `error[...]` line it printed, its error count and
its `BUSTY` codes -- never a peak, never a ratio. An input `rustc` cannot compile
is a broken fixture and fails the run: the reference side is the instrument.

One JSON object on stdout, also written to `<out>/head-to-head.json` beside a
rendered `<out>/summary.md`. Exit 0 when every input measured or refused with a
named diagnostic, 2 when an input produced neither (or rustc failed on it), 3
when the wall budget ran out, 4 when `bustc` is missing -- nothing measured.

  ./scripts/head_to_head.py --tiers 10k,100k --text
  ./scripts/head_to_head.py --portable 2k,20k --reps 5 --compact
  ./scripts/head_to_head.py --tiers 10k --bustc compiler/target/debug/bustc
"""

import argparse
import hashlib
import json
import os
import re
import statistics
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import exec as ex  # noqa: E402
from harness.core import fixture, host, util  # noqa: E402

BUSTC = os.path.join(ROOT, "compiler", "target", "debug", "bustc")
COMPILER_DIR = os.path.join(ROOT, "compiler")
DEFAULT_TIERS = "10k,100k"
DEFAULT_PORTABLE = "2k,20k"
# The bar: bustc at a tenth of rustc's peak on the same input.
BAR = 10.0
# 10 ms, the interval every tree series in this repository is sampled at.
SAMPLE_INTERVAL_S = 0.010
# A peak below this is a compiler that did not start, not a measurement.
MIN_PEAK_KB = 1024
# Read enough stderr to find the first refusal and count the rest.
CAPTURE = 1 << 16
FIRST_ERROR = re.compile(r"^error(?:\[[A-Z0-9]+\])?[: ]", re.MULTILINE)
BUSTY_CODE = re.compile(r"^error\[(BUSTY\d+)\]", re.MULTILINE)


def _mb(kb):
    return round(kb / 1000.0, 3) if kb else None


def _median(values):
    vals = [v for v in values if v]
    return statistics.median(vals) if vals else None


def _mad_scaled(values):
    """1.4826 x MAD: the run-to-run floor, the statistic `stats.compare` uses."""
    vals = [v for v in values if v]
    if len(vals) < 2:
        return 0.0
    med = statistics.median(vals)
    return 1.4826 * statistics.median(abs(v - med) for v in vals)


# --- inputs -----------------------------------------------------------------


PORTABLE_PRELUDE = """// generated by scripts/head_to_head.py from the subset `bustc` implements today:
// free functions, named-field structs with inherent impls, unit and payload
// enums read by `match`, `while`, `if` and `u64` arithmetic. No generics, no
// derives, no const parameters, no compound assignment -- each of those is a
// wall `bustc` refuses today, and an input it refuses has no peak to measure.
#![allow(dead_code)]
"""

PORTABLE_ITEM = """
pub struct S{n} {{
    pub a: u64,
    pub b: u64,
}}

impl S{n} {{
    pub fn total(&self) -> u64 {{
        let mut s = self.a ^ self.b;
        let mut k = 0u64;
        while k < {width}u64 {{
            s = s.wrapping_mul(6364136223846793005u64).wrapping_add(k ^ self.b);
            k = k + 1u64;
        }}
        s
    }}
}}

pub enum E{n} {{
    Zero,
    One(u64),
}}

pub fn pick{n}(v: u64) -> u64 {{
    let e = if v > {constant}u64 {{ E{n}::One(v) }} else {{ E{n}::Zero }};
    match e {{
        E{n}::Zero => {constant}u64,
        E{n}::One(w) => w.wrapping_add({constant}u64),
    }}
}}

pub fn run{n}(x: u64) -> u64 {{
    let m = S{n} {{ a: x.wrapping_add({constant}u64), b: x.wrapping_mul(31u64) }};
    let t = m.total();
    let p = pick{n}(t & 15u64);
    if p > {constant}u64 {{
        t.wrapping_add(p)
    }} else {{
        t.wrapping_sub(p)
    }}
}}
"""

# Lines one item contributes, counted from the template: the generator lands the
# crate on its rung by choosing how many items to write.
ITEM_LINES = PORTABLE_ITEM.count("\n") - 2
MODULE_ITEMS = 8


def portable_crate(dest, lines, seed=20261209):
    """Write a crate of about `lines` lines that `bustc` compiles today.

    Every item is a distinct body at a distinct constant, so the count is work
    the compiler must lower, type-check and emit rather than repetition it can
    fold; the bytes are the same on every run.
    """
    items = max(1, int(lines) // ITEM_LINES)
    modules = max(1, (items + MODULE_ITEMS - 1) // MODULE_ITEMS)
    root = [PORTABLE_PRELUDE, ""]
    for m in range(modules):
        root.append("mod m%d;" % m)
        body = []
        for j in range(MODULE_ITEMS):
            n = m * MODULE_ITEMS + j
            if n >= items:
                break
            body.append(PORTABLE_ITEM.format(n=n, constant=(seed + 7919 * n) % 65521 + 1,
                                             width=4 + (n % 5)))
        path = os.path.join(dest, "src", "m%d.rs" % m)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write("".join(body) or "pub fn empty_%d() -> u64 { 0u64 }\n" % m)
    # One root function reaching into every module, so the crate root is not a
    # file with nothing to compile.
    calls = " ^ ".join("m%d::run%d(%du64)" % (m, m * MODULE_ITEMS, m + 1) for m in range(modules))
    root += ["", "pub fn entry() -> u64 {", "    %s" % calls, "}"]
    with open(os.path.join(dest, "src", "lib.rs"), "w") as f:
        f.write("\n".join(root) + "\n")
    total = 0
    for dp, _, fns in os.walk(dest):
        for fn in fns:
            if fn.endswith(".rs"):
                with open(os.path.join(dp, fn)) as f:
                    total += len(f.readlines())
    return {"dir": dest, "lines": total, "items": items, "modules": modules}


def _source_files(directory):
    return sorted(os.path.join(dp, fn) for dp, _, fns in os.walk(directory) for fn in fns
                  if fn.endswith(".rs"))


def _fingerprint(directory):
    """sha256 over the crate's (relative path, bytes) pairs, sorted."""
    digest = hashlib.sha256()
    for path in _source_files(directory):
        digest.update(os.path.relpath(path, directory).encode())
        digest.update(b"\0")
        with open(path, "rb") as f:
            digest.update(f.read())
        digest.update(b"\0")
    return digest.hexdigest()


def lines_of(spec):
    """`2k` -> 2000, `2000` -> 2000, `1m` -> 1000000; anything else -> None."""
    text = str(spec).strip().lower()
    factor = 1
    for suffix, scale in (("k", 1000), ("m", 1000000)):
        if text.endswith(suffix):
            text, factor = text[:-1], scale
            break
    try:
        value = float(text)
    except ValueError:
        return None
    return int(value * factor) if value > 0 else None


def tier_inputs(names):
    """The synthetic rungs, from the generator the plans use."""
    known = {t["name"]: int(t["lines"]) for t in fixture.definitions(ROOT)["tiers"]}
    unknown = [n for n in names if n not in known]
    if unknown:
        raise SystemExit("busty: no such tier: %s (known: %s)"
                         % (", ".join(unknown), ", ".join(sorted(known))))
    edition = str(fixture.definitions(ROOT).get("edition", "2024"))
    out = []
    for name in names:
        gen = fixture.generate(ROOT, name)
        out.append({"name": "tier:%s" % name, "kind": "tier", "label": name,
                    "lines": gen["lines"], "files": gen["files"], "dir": gen["dir"],
                    "path": os.path.join(gen["dir"], "src", "lib.rs"),
                    "sha256": gen["sha256"], "edition": edition})
    return out


def portable_inputs(specs, out_dir):
    """The portable rungs; `2k` is 2,000 lines."""
    out = []
    for spec in specs:
        want = lines_of(spec)
        if not want:
            raise SystemExit("busty: portable rung %r is not a line count (2k, 2000)" % spec)
        dest = os.path.join(out_dir, "portable", spec)
        gen = portable_crate(dest, want)
        out.append({"name": "portable:%s" % spec, "kind": "portable", "label": spec,
                    "lines": gen["lines"], "files": len(_source_files(dest)), "dir": dest,
                    "path": os.path.join(dest, "src", "lib.rs"),
                    "sha256": _fingerprint(dest), "edition": "2024"})
    return out


# --- measurement ------------------------------------------------------------


def argv_for(compiler, entry, out_path):
    """The one command line both arms are given, and the one `costs-10x` uses."""
    return [compiler, "--edition", entry["edition"], "--crate-name",
            entry["name"].replace(":", "_"), "--crate-type", "lib",
            entry["path"], "-o", out_path]


def _run_arm(compiler, entry, index, out_dir, timeout):
    path = os.path.join(out_dir, "out%d.rlib" % index)
    if os.path.exists(path):
        os.remove(path)
    rec = ex.run(argv_for(compiler, entry, path), cwd=COMPILER_DIR, timeout=timeout,
                 monitor_tree=True, rss_interval_s=SAMPLE_INTERVAL_S, capture_head=CAPTURE)
    return {
        "exit": rec.get("exit"),
        "timed_out": bool(rec.get("timed_out")),
        "process_peak_kb": rec.get("maxrss_kb"),
        "tree_peak_kb": rec.get("tree_rss_kb"),
        "tree_pss_kb": rec.get("tree_pss_kb"),
        "tree_samples": rec.get("tree_samples"),
        "wall_ms": rec.get("wall_ms"),
        "bytes": os.path.getsize(path) if os.path.exists(path) else None,
        "stderr": rec.get("stderr_head") or "",
    }


def sweep(entry, rustc, bustc, reps, warmup, out_dir, timeout, budget, deadline):
    """Interleave the two arms over `warmup + reps` rounds, order alternating.

    Returns (rustc_runs, bustc_runs, outcome) where outcome is "measured",
    "refused", "failed" or "budget".
    """
    os.makedirs(os.path.join(out_dir, "rustc"), exist_ok=True)
    os.makedirs(os.path.join(out_dir, "bustc"), exist_ok=True)
    r_runs, b_runs = [], []
    for i in range(warmup + reps):
        if budget and time.time() > deadline:
            return r_runs, b_runs, "budget"
        order = [(rustc, r_runs, "rustc"), (bustc, b_runs, "bustc")]
        if i % 2:
            order.reverse()
        for compiler, runs, name in order:
            rec = _run_arm(compiler, entry, i, os.path.join(out_dir, name), timeout)
            rec["warm"] = i < warmup
            runs.append(rec)
            if rec["timed_out"]:
                return r_runs, b_runs, ("failed" if name == "rustc" else "refused")
            if rec["exit"] != 0:
                # An input rustc refuses is a broken fixture, not a measurement.
                # A bustc refusal is the answer for this rung: keep going to the
                # next input rather than spending more reps on a compiler that
                # has already said no.
                return r_runs, b_runs, ("failed" if name == "rustc" else "refused")
    return r_runs, b_runs, "measured"


def _arm_summary(runs):
    kept = [r for r in runs if not r.get("warm")]
    # A rung that refused on its first round has no measured rep, and its one
    # warm run is then the only peak the arm produced. It is reported, labelled,
    # rather than dropped: a refused row still wants the reference side's peak.
    warm_only = not kept
    if warm_only:
        kept = list(runs)
    peaks = [r.get("tree_peak_kb") or r.get("process_peak_kb") for r in kept]
    process = [r.get("process_peak_kb") for r in kept]
    tree = [r.get("tree_peak_kb") for r in kept]
    return {
        "reps": len(kept),
        "warm_only": warm_only,
        "exits": [r.get("exit") for r in kept],
        "peak_kb": peaks,
        "peak_mb": [_mb(p) for p in peaks],
        "median_kb": _median(peaks),
        "median_mb": _mb(_median(peaks)),
        "process_peak_kb": process,
        "process_median_mb": _mb(_median(process)),
        "tree_peak_kb": tree,
        "tree_median_mb": _mb(_median(tree)),
        "spread_kb": (max(peaks) - min(peaks)) if len(peaks) > 1 else 0,
        "noise_floor_kb": round(_mad_scaled(peaks), 1),
        "tree_samples": [r.get("tree_samples") for r in kept],
        "wall_ms": [r.get("wall_ms") for r in kept],
        "wall_median_ms": round(_median([r.get("wall_ms") for r in kept]) or 0, 1),
        "bytes": _median([r.get("bytes") for r in kept]),
    }


def refusal_of(runs):
    """The first error line a refusing compiler printed, and how many followed."""
    text = ""
    for rec in runs:
        text += rec.get("stderr") or ""
    lines = [l.strip() for l in text.splitlines() if FIRST_ERROR.match(l)]
    codes = sorted(set(BUSTY_CODE.findall(text)))
    return {"first_error": lines[0] if lines else None,
            "errors": len(lines),
            "busty_codes": codes,
            "stderr_bytes": len(text)}


def ratio_of(rustc_peaks, bustc_peaks):
    """The paired ratio, refused when it sits inside the instrument's own noise.

    `pairs` are rep i to rep i, so drift across the sweep moves both arms and
    the ratio stays the ratio. The floor is the wider arm's run-to-run spread,
    carried into ratio space below.
    """
    pairs = [(r, b) for r, b in zip(rustc_peaks, bustc_peaks) if r and b]
    if len(pairs) < 2:
        return {"value": None, "claimable": False,
                "refused": "fewer than two paired reps, so no ratio is claimable"}
    ratios = sorted(r / b for r, b in pairs)
    diffs = [r - b for r, b in pairs]
    # The floor is the larger of the two arms' MAD estimates and their full
    # observed ranges. Three reps can agree closely enough that the MAD is zero,
    # and a zero floor would let a ratio with no spread evidence claim anything;
    # the range is the coarser estimate that does not collapse to zero.
    def _spread(vals):
        vals = [v for v in vals if v]
        return (max(vals) - min(vals)) if len(vals) > 1 else 0.0
    arms = ([r for r, _ in pairs], [b for _, b in pairs])
    floor_kb = max([_mad_scaled(a) for a in arms] + [_spread(a) for a in arms])
    b_median = statistics.median([b for _, b in pairs])
    ratio_floor = 1.0 + floor_kb / b_median if b_median else None
    med = statistics.median(ratios)
    out = {
        "value": round(med, 3),
        "range": [round(ratios[0], 3), round(ratios[-1], 3)],
        "paired_reps": len(pairs),
        "pairing": "rep i to rep i, interleaved and order-alternating",
        "diff_median_kb": round(statistics.median(diffs), 1),
        "noise_floor_kb": round(floor_kb, 1),
        "ratio_floor": round(ratio_floor, 3) if ratio_floor else None,
        "claimable": True,
        "refused": None,
    }
    if statistics.median(diffs) <= floor_kb:
        out["claimable"] = False
        out["refused"] = (
            "the paired difference (%s kB) is inside the run-to-run floor (%s kB): "
            "this instrument cannot resolve it" % (round(statistics.median(diffs), 1),
                                                   round(floor_kb, 1)))
    elif ratio_floor and med <= ratio_floor:
        out["claimable"] = False
        out["refused"] = ("the ratio %s is at or below the noise floor %s (1 + %s kB / %s kB)"
                          % (round(med, 3), round(ratio_floor, 3), round(floor_kb, 1),
                             round(b_median, 1)))
    return out


def measure(entries, bustc, reps, warmup, out_dir, timeout, budget, deadline):
    rows = []
    for entry in entries:
        sub = os.path.join(out_dir, "runs", entry["name"].replace(":", "-"))
        r_runs, b_runs, outcome = sweep(entry, "rustc", bustc, reps, warmup, sub, timeout,
                                       budget, deadline)
        row = {
            "input": entry["name"], "kind": entry["kind"], "label": entry["label"],
            "lines": entry["lines"], "files": entry["files"], "source_sha256": entry["sha256"],
            "dir": entry["dir"], "argv": argv_for("<compiler>", entry, "<out>.rlib"),
            "status": "refused" if outcome == "refused" else
                      "failed" if outcome == "failed" else
                      "budget" if outcome == "budget" else "measured",
            "arms": {"rustc": _arm_summary(r_runs), "bustc": _arm_summary(b_runs)},
        }
        row["arms"]["rustc"]["compiler"] = "rustc"
        row["arms"]["bustc"]["compiler"] = bustc
        if row["status"] == "refused":
            row["refused"] = refusal_of(b_runs)
            # The peak a refused compiler reached before it stopped is recorded,
            # never rendered as a comparable one: it is the cost of a partial run.
            row["refused"]["peak_before_refusal_mb"] = row["arms"]["bustc"]["median_mb"]
            row["arms"]["bustc"]["partial"] = True
            row["ratio"] = None
            row["ten_x"] = "unmeasurable"
        elif row["status"] == "measured":
            # One basis for both arms and every rep: the tree peak when the
            # sampler saw the tree alive in all of them, else the exact
            # ru_maxrss. Mixing the two inside one ratio would compare a sampled
            # sum against a per-process high-water mark.
            basis = "tree" if _tree_basis(row["arms"]) else "process"
            row["basis"] = basis
            row["ratio"] = ratio_of(*_peaks(row["arms"], basis))
            row["ten_x"] = ("met" if row["ratio"]["claimable"] and row["ratio"]["value"] >= BAR
                            else "missed" if row["ratio"]["claimable"] else "unmeasured")
        else:
            row["ratio"] = None
            row["ten_x"] = "unmeasurable"
        rows.append(row)
        if outcome == "budget":
            break
    return rows


def _tree_basis(arms):
    """True when every measured rep of both arms has a sampled tree peak."""
    for name in ("rustc", "bustc"):
        tree = arms[name]["tree_peak_kb"]
        if not tree or not all(tree):
            return False
    return True


def _peaks(arms, basis):
    key = "tree_peak_kb" if basis == "tree" else "process_peak_kb"
    return arms["rustc"][key], arms["bustc"][key]


def gate(rows):
    """Every input measured or refused with a diagnostic -- or a named failure."""
    problems = []
    if not rows:
        return ["no input resolved: nothing was measured"]
    for row in rows:
        tag = row["input"]
        if row["status"] == "failed":
            problems.append("%s: rustc did not compile the input, so there is no "
                            "reference side to measure against: %s"
                            % (tag, (row["arms"]["bustc"]["exits"])))
        elif row["status"] == "budget":
            problems.append("%s: the wall budget ran out before this input finished" % tag)
        elif row["status"] == "refused" and not row["refused"]["first_error"]:
            problems.append("%s: bustc exited non-zero and printed no diagnostic: a "
                            "compiler that dies silently neither measured nor refused" % tag)
        elif row["status"] == "measured":
            for name in ("rustc", "bustc"):
                peaks = row["arms"][name]["peak_kb"]
                if not peaks or min(peaks or [0]) < MIN_PEAK_KB:
                    problems.append("%s/%s: peak %r is under the %d kB floor, so the "
                                    "compiler did not run" % (tag, name, peaks, MIN_PEAK_KB))
    return problems


def summary_of(rows):
    measured = [r for r in rows if r["status"] == "measured"]
    claimable = [r for r in measured if r["ratio"] and r["ratio"]["claimable"]]
    refused = [r for r in rows if r["status"] == "refused"]
    met = [r for r in claimable if r["ratio"]["value"] >= BAR]
    if claimable and len(met) == len(claimable):
        verdict = "met"
    elif claimable:
        verdict = "missed"
    else:
        verdict = "unmeasurable"
    return {
        "inputs": len(rows), "measured": len(measured), "claimable": len(claimable),
        "refused": len(refused), "failed": len([r for r in rows if r["status"] == "failed"]),
        "bar": BAR,
        "ten_x": verdict,
        "detail": ("bustc refused every input: no head-to-head ratio exists on today's "
                   "compilers" if not measured else
                   "no measured ratio cleared the noise floor" if not claimable else
                   "%d of %d claimable rows at or above %gx" % (len(met), len(claimable), BAR)),
        "wall_gated": False,
    }


def render(payload):
    s = payload.get("summary") or {}
    rows = payload.get("rows") or []
    lines = ["### head to head: bustc against rustc, peak memory", ""]
    noise = (payload.get("host") or {}).get("noise") or {}
    lines.append("host %s, noise.level `%s`, can_claim_differences `%s`, reps %s "
                 "(+%s warmup), one argv both arms."
                 % ((payload.get("host") or {}).get("hostname"),
                    noise.get("level"),
                    "true" if noise.get("can_claim_differences") else "false",
                    payload.get("reps"), payload.get("warmup")))
    lines.append("")
    lines.append("| input | lines | rustc peak | bustc peak | ratio | range | status |")
    lines.append("|---|---:|---:|---:|---:|---|---|")
    for row in rows:
        rr = row["arms"]["rustc"].get("median_mb")
        bb = None if row["arms"]["bustc"].get("partial") else row["arms"]["bustc"].get("median_mb")
        ratio = (row.get("ratio") or {}).get("value")
        rng = (row.get("ratio") or {}).get("range")
        status = row["status"]
        if status == "refused":
            status = "refused: %s" % (row["refused"].get("first_error") or "no diagnostic")
            status = status[:100] + "..." if len(status) > 100 else status
        elif ratio is None:
            status = "unmeasured"
        lines.append("| %s | %d | %s | %s | %s | %s | %s |"
                     % (row["input"], row["lines"],
                        "-" if not rr else "%.1f MB" % rr,
                        "-" if not bb else "%.1f MB" % bb,
                        "-" if not ratio else "%.2fx" % ratio,
                        "-" if not rng else "%.2f-%.2f" % tuple(rng),
                        status))
    lines.append("")
    if s.get("ten_x"):
        lines.append("**%s**: %s. Wall is recorded and never gated."
                     % (s.get("ten_x"), s.get("detail")))
    if payload.get("error") and not rows:
        lines.append("")
        lines.append("**error** %s" % payload["error"])
    lines.append("")
    return "\n".join(lines)


def _text(payload):
    out = []
    if payload.get("error") and not payload.get("rows"):
        return "error: %s" % payload["error"]
    for row in payload.get("rows") or []:
        rr, bb = row["arms"]["rustc"], row["arms"]["bustc"]
        ratio = (row.get("ratio") or {}).get("value")
        bustc_cell = "-" if bb.get("partial") or not bb.get("median_mb") else "%.1f" % bb["median_mb"]
        out.append("%-14s %7d lines  rustc %8s MB  bustc %8s MB  ratio %s  %s"
                   % (row["input"], row["lines"],
                      "-" if not rr.get("median_mb") else "%.1f" % rr["median_mb"],
                      bustc_cell, "-" if not ratio else "%.2fx" % ratio, row["status"]))
        if row["status"] == "refused":
            out.append("               refused: %s (errors %d, stopped after %s MB, not a peak)"
                       % (row["refused"].get("first_error") or "no diagnostic",
                          row["refused"].get("errors", 0),
                          row["refused"].get("peak_before_refusal_mb")))
        elif row.get("ratio") and row["ratio"].get("refused"):
            out.append("               ratio refused: %s" % row["ratio"]["refused"])
    s = payload.get("summary") or {}
    out.append("%s: %s" % (s.get("ten_x"), s.get("detail")))
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="head_to_head", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tiers", default=DEFAULT_TIERS,
                    help="comma-separated tier names from fixtures/tiers.json; empty to skip")
    ap.add_argument("--portable", default=DEFAULT_PORTABLE,
                    help="comma-separated line counts for portable crates; empty to skip")
    ap.add_argument("--reps", type=int, default=3, help="measured reps per arm (default 3)")
    ap.add_argument("--warmup", type=int, default=1, help="warmup reps per arm (default 1)")
    ap.add_argument("--bustc", default=BUSTC, help="the compiler under test")
    # Under `memory/`, which is gitignored: a local run never dirties the tree, and
    # it lands where the CI lane puts it.
    ap.add_argument("--out", default="memory/head-to-head")
    ap.add_argument("--budget-s", type=float, default=1800)
    ap.add_argument("--text", action="store_true", help="human-readable lines")
    ap.add_argument("--compact", action="store_true", help="one JSON line")
    args = ap.parse_args(argv)

    out_dir = os.path.join(ROOT, args.out)
    os.makedirs(out_dir, exist_ok=True)

    def finish(payload, code):
        util.write_json(os.path.join(out_dir, "head-to-head.json"), payload)
        with open(os.path.join(out_dir, "summary.md"), "w") as f:
            f.write(render(payload))
        if args.text:
            print(_text(payload))
        elif args.compact:
            print(json.dumps(payload, separators=(",", ":")))
        else:
            json.dump(payload, sys.stdout, indent=2)
            sys.stdout.write("\n")
        sys.exit(code)

    if not os.path.isfile(args.bustc):
        finish({"ok": False, "error": "no bustc at %s: build it with (cd compiler && cargo "
                                      "build -p busty-driver --bin bustc)" % args.bustc,
                "measured": 0}, 4)

    deadline = time.time() + args.budget_s
    entries = []
    try:
        tiers = [t.strip() for t in (args.tiers or "").split(",") if t.strip()]
        portable = [p.strip() for p in (args.portable or "").split(",") if p.strip()]
        entries += tier_inputs(tiers)
        entries += portable_inputs(portable, out_dir)
    except SystemExit as exc:
        if isinstance(exc.code, str):
            finish({"ok": False, "error": exc.code, "measured": 0}, 2)
        raise
    if not entries:
        finish({"ok": False, "error": "no input requested: nothing would be measured",
                "measured": 0}, 2)

    info = host.host_info()
    noise_before = host.noise()
    rows = measure(entries, os.path.abspath(args.bustc), args.reps, args.warmup, out_dir,
                   timeout=max(60.0, args.budget_s), budget=args.budget_s, deadline=deadline)
    noise_after = host.noise()
    problems = gate(rows)
    if any(row["status"] == "budget" for row in rows):
        finish({"ok": False, "error": "the wall budget ran out", "rows": rows,
                "summary": summary_of(rows), "measured": len(rows)}, 3)

    summary = summary_of(rows)
    payload = {
        "ok": not problems,
        "error": problems[0] if len(problems) == 1 else (problems or None),
        "measured": summary["claimable"],
        "bustc": {"path": os.path.abspath(args.bustc),
                  "sha256": _sha256_file(os.path.abspath(args.bustc)),
                  "profile": "debug" if os.path.abspath(args.bustc).startswith(COMPILER_DIR)
                             else None},
        "rustc": _rustc_version(),
        "host": {"hostname": info.get("hostname"),
                 "cpu": info.get("cpu", {}).get("Model name"),
                 "threads": info.get("threads"),
                 "kernel": info.get("kernel"),
                 "noise": {"level": noise_after.get("level"),
                           "can_claim_differences": noise_after.get("claimable"),
                           "flags": noise_after.get("flags"),
                           "load": noise_after.get("load"),
                           "before": {"level": noise_before.get("level"),
                                      "load": noise_before.get("load")}}},
        "instrument": {"peak": "wait4 ru_maxrss (process) and 10 ms tree VmRSS (tree)",
                       "ratio_basis": "tree peak, falling back to ru_maxrss when the tree "
                                      "exited inside one poll interval",
                       "floor": "1.4826 x MAD of the wider arm, carried into ratio space",
                       "pairing": "rep i to rep i, interleaved, order alternates"},
        "inputs": entries, "reps": args.reps, "warmup": args.warmup,
        "rows": rows, "summary": summary,
        "artifacts": {"json": os.path.join(args.out, "head-to-head.json"),
                      "summary": os.path.join(args.out, "summary.md")},
    }
    finish(payload, 0 if not problems else 2)


def _sha256_file(path):
    digest = hashlib.sha256()
    try:
        with open(path, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                digest.update(chunk)
    except OSError:
        return None
    return digest.hexdigest()


def _rustc_version():
    """The toolchain the rustc arm resolves to, read from the directory it runs in.

    The arm runs with `cwd=compiler/`, where `rust-toolchain.toml` pins the rustc
    whose `proc_macro` bridge the host speaks, so the version is read there too:
    a version read from another directory would name a toolchain the arm never used.
    """
    cwd = COMPILER_DIR if os.path.isdir(COMPILER_DIR) else ROOT
    rec = ex.run(["rustc", "-vV"], cwd=cwd, timeout=20, capture_head=4096)
    sysroot = ex.run(["rustc", "--print", "sysroot"], cwd=cwd, timeout=20, capture_head=4096)
    return {"exit": rec.get("exit"),
            "vV": (rec.get("stdout_head") or "").strip(),
            "sysroot": (sysroot.get("stdout_head") or "").strip(),
            "cwd": os.path.relpath(cwd, ROOT)}


if __name__ == "__main__":
    main()
