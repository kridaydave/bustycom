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
        if row.get("status") == "ok" and row.get("maxrss_kb"):
            entry["n_ok"] += 1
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
        out[case] = {
            "peak_pass": ranked[0]["pass"],
            "peak_rss_mb": ranked[0]["rss_end_mb"],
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
    """Does the object count actually move with the cap? Returns (ok, reason)."""
    by_cap = {}
    for row in curve:
        # The cap is the case's group (`cgu16/time_passes-opt3`), never its variant:
        # the variant names the profile, and both caps run under both profiles.
        cap = str(row["case"]).split("/")[0].replace("cgu", "")
        by_cap.setdefault(cap, []).append(row)
    missing = [cap for cap in CGU_CAPS if not by_cap.get(cap)]
    if missing:
        return False, f"no cgu case ran for cap {', '.join(missing)}"
    counts = {}
    for cap in CGU_CAPS:
        objs = [r["objs"] for r in by_cap[cap] if r["objs"]]
        if not objs:
            return False, (f"cap {cap} recorded no *.rcgu.o objects: -Csave-temps did not "
                           f"write the codegen units, so the count is not a measurement")
        counts[cap] = int(max(objs))
    ordered = [counts[cap] for cap in CGU_CAPS]
    if len(set(ordered)) == 1:
        return False, (f"every cap produced {ordered[0]} codegen units: the sweep never "
                       f"applied the cap, so it prices a knob it did not turn")
    moved = [b > a for a, b in zip(ordered, ordered[1:])]
    if not all(moved):
        return False, (f"codegen-unit count is not monotone in the cap: "
                       f"{dict(zip(CGU_CAPS, ordered))}")
    return True, ""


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
    wanted = sorted({c["group"].replace("tier", "") for c in plan.get("cases") or []
                     if str(c.get("group", "")).startswith("tier")})
    if args.tiers:
        wanted = [t.strip() for t in args.tiers.split(",") if t.strip()]
    wanted = [t for t in wanted if any(c["group"] == f"tier{t}" for c in plan.get("cases") or [])]
    missing = [t for t in wanted if t not in by_tier]
    if missing:
        bad(f"no such tier: {', '.join(missing)}")

    for name in wanted:
        log(f"generate {name}")
        try:
            fixture.generate(ROOT, name)
        except SystemExit as exc:
            bad(str(exc.code) if isinstance(exc.code, str) else f"cannot generate {name}",
                tier=name)

    util.write_json(os.path.join(out, "plan.json"), plan)
    log("run")
    run_cmd = ["run", "--plan", PLAN, "--budget-s", str(args.budget_s), "--json"]
    if only:
        run_cmd += ["--only", ",".join(only)]
    done = _busty(*run_cmd, timeout=args.budget_s + 120)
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
               "tiers": wanted, "cases": cases, "boundaries": bounds, "cgu": curve,
               "failed": failures}
    finish(payload, 0 if not failures else 2)


if __name__ == "__main__":
    main()
