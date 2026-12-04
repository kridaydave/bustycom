#!/usr/bin/env python3
"""Where the codegen peak sits, and whether the CGU cap moves it.

Generates the tier crates the `codegen` plan compiles, runs the plan, and prints
one JSON object on stdout, also written to `<out>/gate.json`. Three answers and
one refusal:

- `boundaries` -- per case, the `-Ztime-passes` rows ranked by `rss_end`, the
  peak row, and the `total` row. The `total` row is not a peak: on `bench/mid` it
  reads tens of MB below the peak pass, and reading it as the peak understates by
  a third. This file never quotes it as one.
- `cgu` -- per `-Ccodegen-units` cap: peak RSS, the count of `*.rcgu.o` objects
  on disk, and their bitcode bytes. The object count is the check that the sweep
  is real.
- `gate` -- exit 2 when a case recorded no peak, or when the CGU object count
  does not move across 1/16/64/256. A sweep whose CGU count did not change is a
  failed measurement, not a cheap null: it would price the cap without ever
  applying it.

Wall is recorded and never gated: a shared runner cannot claim it, and peak RSS
and byte counts survive one. Exit 0 every case measured, 2 a case or the gate
failed, 3 the plan ran out of its wall budget.
"""

import argparse
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import fixture, gate, util  # noqa: E402

PLAN = "codegen"
# The plan is static JSON and cannot take a path variable, so the sweep crate lives
# where the plan says: /tmp/busty-codegen/wide. `--out` holds the run's artifacts, not
# the source the plan compiles.
SWEEP_DIR = "/tmp/busty-codegen"
FLOOR_CASE = "floor/rustc_version"
# The cap sweep, ascending. Every one of these must produce a distinct object
# count, or the sweep never applied the cap it is pricing.
CGU_CAPS = ("1", "16", "64", "256")


def _busty(*argv, timeout=None):
    cmd = [os.path.join(ROOT, "busty")] + list(argv)
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=timeout)


def _json(stdout):
    try:
        return json.loads(stdout)
    except json.JSONDecodeError:
        return None


def _rows(path):
    return util.read_jsonl(os.path.join(path, "samples.jsonl"))


def _numbers(path):
    return util.read_json(os.path.join(path, "numbers.json"), {}) or {}


def _median(values):
    values = [v for v in values if v is not None]
    if not values:
        return None
    values = sorted(values)
    mid = len(values) // 2
    if len(values) % 2:
        return values[mid]
    return (values[mid - 1] + values[mid]) / 2


def _case_table(rows):
    """{case: {n, n_ok, maxrss_kb, wall_ms}} from the plan's own samples."""
    table = {}
    for row in rows:
        entry = table.setdefault(row["case"], {"n": 0, "n_ok": 0, "maxrss_kb": [], "wall_ms": []})
        entry["n"] += 1
        if row.get("status") == "ok":
            entry["n_ok"] += 1
        # A failed assertion does not un-measure a peak: the process ran, `wait4`
        # read its high-water mark, and discarding it would let an assertion that
        # names the wrong row erase the number the run exists to produce.
        if row.get("maxrss_kb"):
            entry["maxrss_kb"].append(row["maxrss_kb"])
            entry["wall_ms"].append(row.get("wall_ms"))
        for pattern, size in (row.get("sizes") or {}).items():
            entry.setdefault("sizes", {}).setdefault(pattern, {"files": [], "bytes": []})
            entry["sizes"][pattern]["files"].append(size.get("files"))
            entry["sizes"][pattern]["bytes"].append(size.get("bytes"))
    for entry in table.values():
        entry["maxrss_kb"] = _median(entry["maxrss_kb"])
        entry["wall_ms"] = _median(entry["wall_ms"])
        for size in (entry.get("sizes") or {}).values():
            size["files"] = _median(size["files"])
            size["bytes"] = _median(size["bytes"])
    return table


def boundaries(numbers):
    """{case: {peak_pass, peak_rss_mb, boundary_peak_mb, total_row_mb, passes}}.

    `passes` is the full per-pass table, ranked by `rss_end` descending, so the
    peak pass is the first row and the `total` row is somewhere at the bottom
    where it belongs.
    """
    out = {}
    for case, entry in ((numbers.get("probes") or {}).get("time_passes_by_case") or {}).items():
        passes = entry.get("passes") or []
        if not passes:
            continue
        ranked = sorted(passes, key=lambda p: p.get("rss_end_mb") or 0, reverse=True)
        total = next((p for p in passes if p.get("pass") == "total"), None)
        # The total row is the whole invocation, not a pass, so it can never be the
        # peak pass: a crate whose total reads highest would otherwise name it as the
        # boundary the peak sits on. It is kept beside the peak, never as one.
        named = [p for p in ranked if p.get("pass") != "total"]
        if not named:
            continue
        out[case] = {
            "peak_pass": named[0]["pass"],
            "peak_rss_mb": named[0]["rss_end_mb"],
            "total_row_mb": (total or {}).get("rss_end_mb"),
            "passes": ranked,
        }
    return out


def cgu_curve(table, cases):
    """[{case, cap, opt, maxrss_kb, objs, bc_bytes}] for every cgu case, by cap."""
    out = []
    for case in cases:
        entry = table.get(case["id"])
        if not entry:
            continue
        sizes = entry.get("sizes") or {}
        out.append({"case": case["id"], "variant": case.get("variant"),
                    "maxrss_kb": entry["maxrss_kb"],
                    "objs": (sizes.get("*.rcgu.o") or {}).get("files"),
                    "bc_bytes": (sizes.get("*.rcgu.bc") or {}).get("bytes")})
    return out


def gate_cgu(curve):
    """Does the object count actually move with the cap, in every profile?

    Returns (ok, reason). The cap is the case's group (`cgu16/time_passes-opt3`),
    the profile its variant, and the two are checked separately: a rising opt0
    sweep beside a flat opt3 sweep is one measurement, not two, and taking the
    maximum across profiles would pass it.
    """
    by = {}
    for row in curve:
        group, _, variant = str(row["case"]).partition("/")
        cap = group.replace("cgu", "")
        opt = variant.rsplit("opt", 1)[-1] if "opt" in variant else "?"
        by.setdefault(opt, {})[cap] = row
    profiles = [opt for opt in sorted(by) if by[opt]]
    if not profiles:
        return False, "no cgu case ran, so the cap was never priced"
    for opt in profiles:
        missing = [cap for cap in CGU_CAPS if not by[opt].get(cap)]
        if missing:
            return False, f"no cgu case ran for cap {', '.join(missing)} at opt{opt}"
        counts = {}
        for cap in CGU_CAPS:
            objs = by[opt][cap]["objs"]
            if not objs:
                return False, (f"cap {cap} at opt{opt} recorded no *.rcgu.o objects: "
                               f"-Csave-temps did not write the codegen units, so the "
                               f"count is not a measurement")
            counts[cap] = int(objs)
        ordered = [counts[cap] for cap in CGU_CAPS]
        if len(set(ordered)) == 1:
            return False, (f"opt{opt}: every cap produced {ordered[0]} codegen units: the "
                           f"sweep never applied the cap, so it prices a knob it did not turn")
        if not all(b > a for a, b in zip(ordered, ordered[1:])):
            return False, (f"opt{opt}: codegen-unit count is not monotone in the cap: "
                           f"{dict(zip(CGU_CAPS, ordered))}")
    return True, ""


def tiers_for(groups):
    """The tier crates a selection of plan groups compiles.

    A `tier10k/opt0` case compiles 10k; a `cgu16/opt0` case compiles the 100k tier,
    so a cgu-only run still needs 100k generated. The fixtures are gitignored and
    no other case in the run writes them, so getting this wrong is a run that fails
    every probe on a missing source file.
    """
    groups = [str(g) for g in groups]
    wanted = {g.replace("tier", "") for g in groups if g.startswith("tier")}
    # A cgu case compiles the generated wide crate, not the 100k tier: the tier's
    # `#[inline]` leaves merge back into one CGU at opt-level 3, so the cap never
    # applies there and every cap would read one object.
    if any(g.startswith("cgu") for g in groups):
        wanted.add("wide")
    return sorted(wanted)


def wide_crate(dest: str, *, modules: int = 256, fns: int = 16) -> dict:
    """A crate whose codegen units are real at both opt levels.

    `#[inline(never)]` on every leaf is the point: with `#[inline]` the partitioner
    merges the callers back into one CGU at `-Copt-level=3` and `-Ccodegen-units`
    stops applying, which is exactly the sweep-that-is-not-a-sweep the gate
    refuses. 256 modules of 16 functions is enough to fill all four caps. Written
    fresh each run so the bytes are the same every time.
    """
    src = ["#![allow(dead_code)]", "pub struct S { pub a: u64, pub b: u64 }"]
    n = 0
    for m in range(modules):
        src.append(f"pub mod m{m} {{")
        src.append("    use super::S;")
        for j in range(fns):
            n += 1
            src.append(f"""    #[inline(never)]
    pub fn f{m}_{j}(x: S) -> u64 {{
        let mut acc = x.a ^ {n};
        for k in 0..8u64 {{ acc = acc.wrapping_mul(6364136223846793005).wrapping_add(k ^ x.b); }}
        acc.wrapping_add({n}) }}""")
        src.append("}")
    path = os.path.join(dest, "src", "lib.rs")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write("\n".join(src) + "\n")
    return {"dir": dest, "path": path, "modules": modules, "fns": modules * fns,
            "lines": len(src)}


def _summary(payload) -> str:
    lines = ["### codegen peak", ""]
    if payload.get("floor_kb"):
        lines += [f"floor {payload['floor_kb'] / 1000:.1f} MB (`rustc --version`, exact "
                  f"`ru_maxrss`)", ""]
    if payload.get("boundaries"):
        lines += ["| case | peak pass | boundary peak | `total` row | ru_maxrss |",
                  "|---|---|---:|---:|---:|"]
        for case, b in sorted(payload["boundaries"].items()):
            case_row = (payload.get("cases") or {}).get(case) or {}
            rss = case_row.get("maxrss_kb")
            lines.append(f"| {case} | {b['peak_pass']} | {b['peak_rss_mb']:.1f} MB | "
                         f"{b['total_row_mb'] or 0:.1f} MB | "
                         f"{'-' if not rss else f'{rss / 1000:.1f} MB'} |")
    if payload.get("cgu"):
        lines += ["", "| case | ru_maxrss | codegen units on disk | bitcode bytes |",
                  "|---|---:|---:|---:|"]
        for row in payload["cgu"]:
            rss = "-" if not row["maxrss_kb"] else f"{row['maxrss_kb'] / 1000:.1f} MB"
            objs = "-" if row["objs"] is None else int(row["objs"])
            bc = "-" if row["bc_bytes"] is None else f"{row['bc_bytes'] / 1e6:.2f} MB"
            lines.append(f"| {row['case']} | {rss} | {objs} | {bc} |")
    for failure in payload.get("failed") or []:
        lines += ["", f"**failed** {failure}"]
    if payload.get("error"):
        lines += ["", f"**error** {payload['error']}"]
    lines.append("")
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="codegen_peak", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tiers", help="comma-separated tier names to generate; default: the "
                                    "tiers the codegen plan compiles")
    ap.add_argument("--budget-s", type=float, default=1800, help="wall budget for the plan")
    ap.add_argument("--only", help="comma-separated plan groups (mid, hello, tier10k, "
                                    "tier100k, cgu1, cgu16, cgu64, cgu256); default: all")
    ap.add_argument("--out", default="codegen")
    ap.add_argument("--progress", action="store_true")
    args = ap.parse_args(argv)

    def log(message):
        if args.progress:
            print(message, file=sys.stderr, flush=True)

    out = os.path.join(ROOT, args.out)
    os.makedirs(out, exist_ok=True)

    def finish(payload, code):
        util.write_json(os.path.join(out, "gate.json"), payload)
        with open(os.path.join(out, "summary.md"), "w") as f:
            f.write(_summary(payload))
        json.dump(payload, sys.stdout, indent=2)
        sys.stdout.write("\n")
        sys.exit(code)

    def bad(message, **extra):
        finish({"ok": False, "error": message, **extra}, 2)

    try:
        plan = _json(_busty("plan", PLAN, "--json").stdout)
        if plan is None:
            bad(f"busty plan {PLAN} printed no JSON")
        defs = fixture.definitions(ROOT)
        by_tier = {t["name"]: int(t["lines"]) for t in defs["tiers"]}
        only = [g.strip() for g in (args.only or "").split(",") if g.strip()]
        if only:
            known = {c["group"] for c in plan.get("cases") or []}
            unknown = [g for g in only if g not in known]
            if unknown:
                bad(f"no such codegen group: {', '.join(unknown)}")
            plan = {**plan, "cases": [c for c in plan["cases"] if c["group"] in only]}
    except SystemExit as exc:
        if isinstance(exc.code, str):
            bad(exc.code)
        raise

    # Which tiers this plan compiles, from the case ids: `tier10k/opt0` compiles 10k.
    wanted = tiers_for(c.get("group", "") for c in plan.get("cases") or [])
    if args.tiers:
        wanted = [t.strip() for t in args.tiers.split(",") if t.strip()]
    missing = [t for t in wanted if t != "wide" and t not in by_tier]
    if missing:
        bad(f"no such tier: {', '.join(missing)}")

    for name in wanted:
        log(f"generate {name}")
        try:
            if name == "wide":
                wide_crate(os.path.join(SWEEP_DIR, "wide"))
            else:
                fixture.generate(ROOT, name)
        except SystemExit as exc:
            bad(str(exc.code) if isinstance(exc.code, str) else f"cannot generate {name}",
                tier=name)

    util.write_json(os.path.join(out, "plan.json"), plan)
    log("run")
    run_cmd = ["run", "--plan", PLAN, "--budget-s", str(args.budget_s), "--json"]
    if only:
        run_cmd += ["--only", ",".join(only)]
    try:
        done = _busty(*run_cmd, timeout=args.budget_s + 120)
    except subprocess.TimeoutExpired:
        # The runner stops scheduling at its budget but lets an active case finish,
        # and a case's own timeout (1800 s here) can exceed the budget. So a run that
        # outlives budget+120 is a budget outcome: report it as one, with the reason,
        # instead of a traceback and no gate.json.
        finish({"ok": False, "budget_s": args.budget_s,
                "error": f"the plan outlived its {args.budget_s:.0f} s budget by the driver's "
                         f"120 s grace and was killed; one case's own timeout can exceed the "
                         f"budget, so actual wall lies between the last case and the whole plan",
                "killed_at_s": int(args.budget_s + 120)}, 3)
    run = _json(done.stdout)
    if done.returncode == 3:
        payload = {"ok": False, "budget_s": args.budget_s,
                   "error": "the plan ran out of its wall budget", "run": run}
        finish(payload, 3)
    if not (run or {}).get("path"):
        bad("the plan produced no run directory",
            detail=(run or {}).get("error") or (done.stderr or "").strip()[-800:])

    rows = _rows(run["path"])
    numbers = _numbers(run["path"])
    cases = _case_table(rows)
    failures = []

    floor_case = cases.get(FLOOR_CASE)
    floor_kb = (floor_case or {}).get("maxrss_kb")
    # A subset run (`--only mid,hello`) carries no floor case, and that is not a
    # failure; a full run without one has no anchor for any peak it reports.
    if floor_case is not None and not floor_kb:
        failures.append(f"{FLOOR_CASE}: no peak recorded, so nothing anchors the rest")
    if floor_kb is None and not args.only:
        failures.append(f"{FLOOR_CASE}: the plan ran no floor case")

    checked = gate.check(rows, expected=[c["id"] for c in plan.get("cases") or []],
                         declinable=False)
    if not checked["ok"]:
        failures.extend(checked["failed"])

    bounds = boundaries(numbers)
    for case in plan.get("cases") or []:
        if case.get("kind") != "probe":
            continue
        entry = cases.get(case["id"]) or {}
        if not entry.get("maxrss_kb"):
            failures.append(f"{case['id']}: no ru_maxrss recorded, so the peak is missing")
        if case["id"] not in bounds:
            failures.append(f"{case['id']}: no per-pass rows captured")

    curve = cgu_curve(cases, [c for c in plan.get("cases") or []
                              if str(c.get("group", "")).startswith("cgu")])
    if curve:
        ok, reason = gate_cgu(curve)
        if not ok:
            failures.append(f"cgu sweep: {reason}")

    payload = {"ok": not failures, "run": run["path"], "floor_kb": floor_kb,
               "generated": wanted, "cases": cases, "boundaries": bounds, "cgu": curve,
               "failed": failures}
    finish(payload, 0 if not failures else 2)


if __name__ == "__main__":
    main()
