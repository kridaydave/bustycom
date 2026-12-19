#!/usr/bin/env python3
"""Which dimension of the input carries bustc's memory: shape at a fixed size.

`head_to_head.py` measured that `bustc` grows **1,759 kB per 1k lines** where
`rustc` grows 3,219, so the head-to-head ratio decays toward `rustc/bustc`
marginal = 1.85x and 10x on that shape would need a ~5.4x cut in bustc's own
slope. That number is a sum over everything one line of code can carry: an item,
a statement, a type, a monomorphised instance. This script splits it.

Four crates of the same *size* and the same language subset, differing in what a
line of source carries:

  items           one struct with two fields, an inherent impl, a unit/payload
                  enum read by `match`, and three functions per item -- the shape
                  `head_to_head.py`'s portable rungs use, so its slope is the
                  1,759 kB per 1k lines being explained.
  statements      few items, each body a straight line of ~24 arithmetic
                  statements: a line of source is a statement of work.
  types           many distinct structs of 16 fields each and a sum over all of
                  them: a line of source is a field on a crate-wide type.
  instantiations  one generic `probe<T: Kernel>` instantiated at many distinct
                  marker types: a line of source buys a monomorphised instance.

Every shape is compiled by both compilers at two sizes, the reps interleaved,
and the slope of each arm's peak between the two sizes is the number that
matters -- the marginal kB per 1k lines for that dimension. Beside each rung sits
one extra bustc run asked for `BUSTY_PHASE_STAMPS` and `--print=busty-memory`, so
a shape whose slope is large also says *where* the peak sits (a phase boundary)
and how much of it the crate-wide arenas hold.

One JSON object on stdout, also written to `<out>/shapes.json` beside a rendered
`<out>/summary.md`. Exit 0 every shape and size measured, 2 when a shape could
not be measured (a refusal is data on its row, a missing rustc peak is a broken
fixture), 3 the wall budget ran out, 4 no bustc.

  ./scripts/shape_peak.py --sizes 10k,20k --text
  ./scripts/shape_peak.py --shapes items,statements --compact
"""

import argparse
import json
import os
import statistics
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, HERE)

from harness.core import exec as ex  # noqa: E402
from harness.core import host, util  # noqa: E402
import head_to_head as h2h  # noqa: E402

DEFAULT_SHAPES = "items,statements,types,instantiations"
DEFAULT_SIZES = "10k,20k"
PER_MODULE = 8
STATEMENTS_PER_BODY = 24
FIELDS_PER_TYPE = 16
MUL = "6364136223846793005u64"

GENERIC_PROBE = """pub trait Kernel {
    fn seed(&self) -> u64;
}

pub fn probe<T: Kernel>(t: &T) -> u64 {
    t.seed().wrapping_mul(3u64)
}
"""

DESCRIPTIONS = {
    "items": "a struct of two fields, an impl, an enum read by match, three functions",
    "statements": "%d arithmetic statements per body, few items" % STATEMENTS_PER_BODY,
    "types": "a %d-field struct and a sum over every field" % FIELDS_PER_TYPE,
    "instantiations": "one generic probe instantiated at many marker types",
}


def _statements_item(n):
    lines = ["pub fn run%d(x: u64) -> u64 {" % n, "    let mut a = x.wrapping_add(%du64);" % n]
    for k in range(STATEMENTS_PER_BODY):
        lines.append("    a = a.wrapping_mul(%s) ^ %du64;" % (MUL, (n * 31 + k * 7) % 65521 + 1))
    lines += ["    a", "}"]
    return "\n".join(lines) + "\n"


def _types_item(n):
    fields = ["    pub f%d: u64," % k for k in range(FIELDS_PER_TYPE)]
    terms = " ^ ".join("self.f%d" % k for k in range(FIELDS_PER_TYPE))
    return "\n".join(
        ["pub struct T%d {" % n] + fields + ["}", "",
         "impl T%d {" % n, "    pub fn total(&self) -> u64 { %s }" % terms, "}"]
    ) + "\n"


def _instantiation_item(n):
    return "\n".join([
        "pub struct M%d { pub tag: u64 }" % n,
        "impl Kernel for M%d { fn seed(&self) -> u64 { self.tag ^ %du64 } }" % (n, n + 1),
        "pub fn inst%d(x: u64) -> u64 {" % n,
        "    let m = M%d { tag: x };" % n,
        "    probe(&m)",
        "}",
    ]) + "\n"


GENERATORS = {
    "items": None,  # `head_to_head.portable_crate`, the shape the slope came from
    "statements": _statements_item,
    "types": _types_item,
    "instantiations": _instantiation_item,
}
# Lines one item block contributes, measured from its own template: the crate is
# built by choosing how many blocks to write, then reported with the count it got.
BLOCK_LINES = {
    "statements": STATEMENTS_PER_BODY + 4,
    "types": FIELDS_PER_TYPE + 6,
    "instantiations": 8,
}


def counted_crate(dest, lines, shape):
    """Write a crate of about `lines` lines built from `shape`'s item block."""
    item = GENERATORS[shape]
    per = BLOCK_LINES[shape]
    count = max(1, int(lines) // per)
    modules = max(1, (count + PER_MODULE - 1) // PER_MODULE)
    root = ["// generated by scripts/shape_peak.py, shape `%s`; not committed." % shape,
            "#![allow(dead_code)]", ""]
    if shape == "instantiations":
        root.append(GENERIC_PROBE)
    for m in range(modules):
        root.append("mod m%d;" % m)
        body = ["use crate::{probe, Kernel};"] if shape == "instantiations" else []
        for j in range(PER_MODULE):
            n = m * PER_MODULE + j
            if n >= count:
                break
            body.append(item(n))
        path = os.path.join(dest, "src", "m%d.rs" % m)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write("\n".join(body) + "\n")
    calls = []
    for m in range(modules):
        n = m * PER_MODULE
        if shape == "statements":
            calls.append("m%d::run%d(%du64)" % (m, n, m + 1))
        elif shape == "types":
            calls.append("m%d::T%d { f0: %du64, f1: 0u64, f2: 0u64, f3: 0u64, f4: 0u64, "
                         "f5: 0u64, f6: 0u64, f7: 0u64, f8: 0u64, f9: 0u64, f10: 0u64, "
                         "f11: 0u64, f12: 0u64, f13: 0u64, f14: 0u64, f15: 0u64 }.total()"
                         % (m, n, m + 1))
        else:
            calls.append("m%d::inst%d(%du64)" % (m, n, m + 1))
    root += ["", "pub fn entry() -> u64 {", "    %s" % " ^ ".join(calls), "}"]
    with open(os.path.join(dest, "src", "lib.rs"), "w") as f:
        f.write("\n".join(root) + "\n")
    total = 0
    files = 0
    for dp, _, fns in os.walk(dest):
        for fn in fns:
            if fn.endswith(".rs"):
                files += 1
                with open(os.path.join(dp, fn)) as f:
                    total += len(f.readlines())
    return {"dir": dest, "lines": total, "files": files, "blocks": count}


def build(shape, size, out_dir):
    """One shape at one size, with the fingerprint that says it is that crate."""
    dest = os.path.join(out_dir, "crates", shape, size)
    if shape == "items":
        gen = h2h.portable_crate(dest, h2h.lines_of(size))
        files = len(h2h._source_files(dest))
    else:
        gen = counted_crate(dest, h2h.lines_of(size), shape)
        files = gen["files"]
    return {"name": "%s:%s" % (shape, size), "kind": "shape", "label": size,
            "shape": shape, "lines": gen["lines"], "files": files, "dir": gen["dir"],
            "path": os.path.join(gen["dir"], "src", "lib.rs"),
            "sha256": h2h._fingerprint(gen["dir"]), "edition": "2024"}


def measure_shape(shape, sizes, bustc, reps, warmup, out_dir, timeout, budget, deadline):
    rungs = []
    for size in sizes:
        entry = build(shape, size, out_dir)
        sub = os.path.join(out_dir, "runs", shape, size)
        # Four values since #1434: `sweep` also returns the `alt` arm's runs, which this
        # instrument does not ask for. It took `alt` as a keyword with a default and
        # changed its tuple at the same time, so every caller that unpacked three died
        # with `ValueError` the first time the lane ran -- a signature change is not
        # complete until the callers say so.
        r_runs, b_runs, _alt_runs, outcome = h2h.sweep(entry, "rustc", bustc, reps, warmup,
                                                      sub, timeout, budget, deadline)
        # One mapping, in `h2h`: a local default of `measured` here let a rung this
        # harness stopped at its wall enter the slope with a partial peak.
        status = h2h.status_of(outcome)
        rung = {"size": size, "lines": entry["lines"], "files": entry["files"],
                "source_sha256": entry["sha256"], "dir": entry["dir"], "status": status,
                "arms": {"rustc": h2h._arm_summary(r_runs), "bustc": h2h._arm_summary(b_runs)}}
        if status in ("refused", "timeout"):
            rung[status] = h2h.refusal_of(b_runs)
        if status == "measured":
            rung["ratio"] = h2h.ratio_of([r.get("tree_peak_kb") or r.get("process_peak_kb")
                                          for r in r_runs if not r.get("warm")],
                                         [r.get("tree_peak_kb") or r.get("process_peak_kb")
                                          for r in b_runs if not r.get("warm")])
            rung["attribution"] = h2h.attribution(entry, bustc, os.path.join(sub, "attribution"),
                                                 timeout)
        rungs.append(rung)
        if outcome == "budget":
            break
    return rungs


def slope_of(rungs):
    """The marginal kB per 1k lines between the smallest and largest measured rung."""
    kept = sorted((r for r in rungs if r["status"] == "measured"), key=lambda r: r["lines"])
    if len(kept) < 2:
        return {"refused": "fewer than two measured sizes: a slope needs two points"}
    lo, hi = kept[0], kept[-1]
    dlines = (hi["lines"] - lo["lines"]) / 1000.0
    out = {"lines": [lo["lines"], hi["lines"]], "points": len(kept),
           "basis": "marginal between the smallest and largest measured rung, not a fit"}
    for arm in ("bustc", "rustc"):
        out[arm + "_kb_per_klines"] = round(
            (hi["arms"][arm]["median_kb"] - lo["arms"][arm]["median_kb"]) / dlines, 1)
    return out


def summary_of(shapes, baseline_slope):
    rows = []
    for shape in shapes:
        slope = shape.get("slope") or {}
        b = slope.get("bustc_kb_per_klines")
        r = slope.get("rustc_kb_per_klines")
        row = {"shape": shape["shape"], "bustc_kb_per_klines": b, "rustc_kb_per_klines": r,
               "marginal_ratio": (round(b / r, 2) if b and r else None)}
        if b and baseline_slope:
            row["share_of_baseline"] = round(b / baseline_slope, 2)
        rows.append(row)
    measured = [r for r in rows if r["bustc_kb_per_klines"] is not None]
    ranked = sorted(measured, key=lambda r: r["bustc_kb_per_klines"], reverse=True)
    return {"rows": rows,
            "baseline_kb_per_klines": baseline_slope,
            "dominant": ranked[0]["shape"] if ranked else None,
            "verdict": ("per-line memory ranks %s (%s kB per 1k lines) against the items shape's "
                        "%s kB" % (ranked[0]["shape"], ranked[0]["bustc_kb_per_klines"],
                                   baseline_slope) if ranked and baseline_slope else
                        "no shape produced a slope")}


def render(payload):
    lines = ["### which shape carries the peak", ""]
    s = payload.get("summary") or {}
    lines.append("one size ladder per shape, both compilers, one argv; the marginal slope between "
                 "the two sizes is kB per 1k lines.")
    lines += ["", "| shape | bustc kB/1k lines | rustc kB/1k lines | bustc/rustc | share of items |",
              "|---|---:|---:|---:|---:|"]
    for row in s.get("rows") or []:
        lines.append("| %s | %s | %s | %s | %s |"
                     % (row["shape"], row["bustc_kb_per_klines"], row["rustc_kb_per_klines"],
                        row["marginal_ratio"],
                        "-" if row.get("share_of_baseline") is None
                        else "%.2fx" % row["share_of_baseline"]))
    lines += ["", "| shape | size | lines | rustc peak | bustc peak | ratio | peak phase | arenas |",
              "|---|---|---:|---:|---:|---|---|---:|"]
    for shape in payload.get("shapes") or []:
        for rung in shape["rungs"]:
            attribution = rung.get("attribution") or {}
            arenas = attribution.get("arenas_bytes_total")
            lines.append("| %s | %s | %d | %s | %s | %s | %s | %s |"
                         % (shape["shape"], rung["size"], rung["lines"],
                            "-" if not rung["arms"]["rustc"]["median_mb"]
                            else "%.1f MB" % rung["arms"]["rustc"]["median_mb"],
                            "-" if not rung["arms"]["bustc"]["median_mb"]
                            else "%.1f MB" % rung["arms"]["bustc"]["median_mb"],
                            "-" if not (rung.get("ratio") or {}).get("value")
                            else "%.2fx" % rung["ratio"]["value"],
                            attribution.get("peak_phase") or "-",
                            "-" if not arenas else "%.1f MB" % (arenas / 1e6)))
    for shape in payload.get("shapes") or []:
        for rung in shape["rungs"]:
            if rung["status"] == "refused":
                lines += ["", "**refused** %s %s: %s"
                          % (shape["shape"], rung["size"],
                             rung["refused"].get("first_error") or "no diagnostic")]
    if s.get("verdict"):
        lines += ["", s["verdict"]]
    if payload.get("error"):
        lines += ["", "**error** %s" % payload["error"]]
    lines.append("")
    return "\n".join(lines)


def _text(payload):
    out = []
    s = payload.get("summary") or {}
    for row in s.get("rows") or []:
        out.append("%-15s bustc %8s kB/1k lines   rustc %8s   ratio %s   share of items %s"
                   % (row["shape"], row["bustc_kb_per_klines"], row["rustc_kb_per_klines"],
                      row["marginal_ratio"],
                      "-" if row.get("share_of_baseline") is None
                      else "%.2fx" % row["share_of_baseline"]))
    for shape in payload.get("shapes") or []:
        for rung in shape["rungs"]:
            if rung["status"] != "measured":
                out.append("%-15s %-4s %s %s" % (shape["shape"], rung["size"], rung["status"],
                                                 (rung.get("refused") or {}).get("first_error") or ""))
    if s.get("verdict"):
        out.append(s["verdict"])
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="shape_peak", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--shapes", default=DEFAULT_SHAPES)
    ap.add_argument("--sizes", default=DEFAULT_SIZES, help="two sizes are the least a slope needs")
    ap.add_argument("--reps", type=int, default=2)
    ap.add_argument("--warmup", type=int, default=1)
    ap.add_argument("--bustc", default=h2h.DEBUG_BUSTC)
    ap.add_argument("--out", default="memory/shapes")
    ap.add_argument("--budget-s", type=float, default=1800)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--compact", action="store_true")
    args = ap.parse_args(argv)

    out_dir = os.path.join(ROOT, args.out)
    os.makedirs(out_dir, exist_ok=True)

    def finish(payload, code):
        util.write_json(os.path.join(out_dir, "shapes.json"), payload)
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
        finish({"ok": False, "measured": 0,
                "error": "no bustc at %s: build it with (cd compiler && cargo build -p "
                         "busty-driver --bin bustc)" % args.bustc}, 4)
    shapes = [s.strip() for s in args.shapes.split(",") if s.strip()]
    sizes = [s.strip() for s in args.sizes.split(",") if s.strip()]
    unknown = [s for s in shapes if s not in GENERATORS]
    if unknown:
        finish({"ok": False, "measured": 0, "error": "no such shape: %s (known: %s)"
                % (", ".join(unknown), ", ".join(sorted(GENERATORS)))}, 2)
    bad_sizes = [s for s in sizes if not h2h.lines_of(s)]
    if bad_sizes:
        finish({"ok": False, "measured": 0,
                "error": "not a line count: %s" % ", ".join(bad_sizes)}, 2)
    if not shapes or not sizes:
        finish({"ok": False, "measured": 0,
                "error": "no shape or no size requested: nothing would be measured"}, 2)

    info = host.host_info()
    noise = host.noise()
    deadline = time.time() + args.budget_s
    out = {"ok": True, "error": None, "shapes": [], "reps": args.reps, "warmup": args.warmup,
           "bustc": {"path": os.path.abspath(args.bustc), "profile": "debug"},
           "rustc": h2h._rustc_version(),
           "host": {"hostname": info.get("hostname"),
                    "cpu": info.get("cpu", {}).get("Model name"),
                    "threads": info.get("threads"),
                    "noise": {"level": noise.get("level"),
                              "can_claim_differences": noise.get("claimable"),
                              "load": noise.get("load"), "flags": noise.get("flags")}},
           "instrument": {"peak": "trace of mid-level lowering; see head_to_head.py",
                          "attribution": "one extra run per rung: BUSTY_PHASE_STAMPS + "
                                         "--print=busty-memory, never part of a ratio"}}
    for shape in shapes:
        rungs = measure_shape(shape, sizes, os.path.abspath(args.bustc), args.reps, args.warmup,
                             out_dir, max(60.0, args.budget_s), args.budget_s, deadline)
        out["shapes"].append({"shape": shape, "description": DESCRIPTIONS[shape],
                              "rungs": rungs, "slope": slope_of(rungs)})
    baseline = next((s["slope"].get("bustc_kb_per_klines") for s in out["shapes"]
                     if s["shape"] == "items"), None)
    out["summary"] = summary_of(out["shapes"], baseline)
    problems = []
    for shape in out["shapes"]:
        for rung in shape["rungs"]:
            if rung["status"] == "budget":
                problems.append("%s %s: the wall budget ran out" % (shape["shape"], rung["size"]))
            elif rung["status"] == "failed":
                problems.append("%s %s: rustc did not compile the shape, so there is no "
                                "reference side" % (shape["shape"], rung["size"]))
            elif rung["status"] == "refused" and not rung["refused"].get("first_error"):
                problems.append("%s %s: bustc exited non-zero and printed no diagnostic"
                                % (shape["shape"], rung["size"]))
    if all(s["slope"].get("refused") for s in out["shapes"]):
        problems.append("no shape produced two measured sizes: nothing has a slope")
    out["ok"] = not problems
    out["error"] = problems or None
    finish(out, 0 if not problems else (3 if any("budget" in p for p in problems) else 2))


if __name__ == "__main__":
    main()
