#!/usr/bin/env python3
"""Where in the build the peak sits, per arm, with no instrument in the peak.

The ladder says *how much* a swapped backend changes the peak. This says *where*,
and it answers that twice, because the first answer turned out to need a second:

  nocodegen  the same compile with `-Zno-codegen`: everything rustc does before a
             backend runs, at the same 10 ms PSS cadence as the ladder. `peak
             (full) − peak (codegen skipped)` is what codegen adds to the process
             peak, measured with no extra instrument in either operand. Run for
             both arms, so "the front half did not move" is two readings of the
             same crate rather than an assumption: forge's `-Zno-codegen` compile
             is rustc's.

  passes     one compile with `-Ztime-passes -Ztime-passes-format=json`, whose
             rows carry rustc's own `rss_start`/`rss_end` per pass. This names the
             phase (`codegen_crate`) and gives the resident bytes at codegen's
             start, but the flag inflates the peak — the codegen-1m page prices
             that at 1M: 9,655.2 MB instrumented against 8,354.4-8,688.7 MB plain.
             So its peaks are recorded and its *shape* is quoted, never its peak.

The pass table is kept whole in shape, trimmed in size: rustc emits one row per
module for some passes (457,004 rows for a 1M compile, 456,946 of them repeats of a pass), so the
table file keeps the highest-`rss_end` row of every distinct pass and a header
line that states how many rows were dropped and by what rule. The artifact also
carries `max_rss_end_kb` over the untrimmed table, so a reader can check that the
quoted pair is the maximum rather than the last row printed.

A compile with no `codegen_crate` row is a failed measurement, not an empty one:
exit 2.
"""

import argparse
import json
import os
import shutil
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
sys.path.insert(0, ROOT)

from harness.core import fixture, host as hostmod  # noqa: E402

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(HERE, "scripts"))
import forge_measure as fm  # noqa: E402

PASSES = os.path.join(HERE, "passes")
ARTIFACT = os.path.join(HERE, "results", "phases.json")


def parse_rows(path):
    rows = []
    with open(path, errors="replace") as f:
        for line in f:
            if not line.startswith("time: "):
                continue
            try:
                rows.append(json.loads(line[len("time: "):]))
            except json.JSONDecodeError:
                continue
    return rows


def trim(rows, path):
    """Keep the highest-`rss_end` row of each pass, and say what was dropped."""
    best = {}
    for row in rows:
        name = row.get("pass")
        if name and (name not in best or row["rss_end"] > best[name]["rss_end"]):
            best[name] = row
    kept = [best[k] for k in sorted(best)]
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(f"# -Ztime-passes json rows: {len(rows)} total, {len(best)} distinct passes, "
                f"{len(rows) - len(kept)} dropped (kept the highest-rss_end row of each pass)\n")
        for row in kept:
            f.write("time: " + json.dumps(row, sort_keys=True) + "\n")
    return {"path": os.path.relpath(path, HERE), "sha256": fm.sha256_file(path),
            "rows_total": len(rows), "rows_kept": len(kept),
            "rows_dropped": len(rows) - len(kept)}


def measure(tier, rung, arm, pin, work, args_reps=2):
    dest = os.path.join(work, "fixture", tier)
    if os.path.isdir(dest):
        shutil.rmtree(dest)
    fixture.generate(ROOT, rung.get("tier"), lines=None if rung.get("tier") else rung["lines"],
                     dest_dir=dest)
    src = os.path.join(dest, "src", "lib.rs")
    host = fm.host_base()
    os.makedirs(PASSES, exist_ok=True)
    out_dir = os.path.join(work, "out", tier)
    os.makedirs(out_dir, exist_ok=True)
    env = fm.arm_env(arm, pin)
    env.setdefault("RUSTC_BOOTSTRAP", "1")
    cname = "fixture_" + tier.replace("-", "_")
    base = [env["RUSTC"], "--edition", "2024", "--crate-name", cname, "--crate-type", "lib", src]

    # The front-half reading is the one the page uses as an operand, and one
    # reading of a peak on a busy host is not a number: reps, and the median.
    noc_reps = []
    for _ in range(args_reps):
        skipped = os.path.join(out_dir, f"{arm}-{len(noc_reps)}.rmeta")
        noc = fm.run_under_sampler(base + ["-Zno-codegen", "-o", skipped], ROOT, env,
                                   os.path.join(work, f"{tier}-{arm}-nocodegen.stderr"), 5400)
        if noc["exit"] != 0 or not os.path.exists(skipped):
            raise SystemExit(f"phase: {arm} at {tier}: -Zno-codegen exited {noc['exit']}")
        noc_reps.append({"exit": noc["exit"], "wall_s": noc["wall_s"], "cpu_s": noc["cpu_s"],
                         "peaks": noc["peaks"], "rmeta_bytes": os.path.getsize(skipped)})
    peaks_sorted = sorted(r["peaks"]["tree_pss_kb"] for r in noc_reps)
    noc_median = peaks_sorted[len(peaks_sorted) // 2]  # median of an odd count; --reps defaults to 3

    rlib = os.path.join(out_dir, f"{arm}.rlib")
    err = os.path.join(PASSES, f"{host}-{tier}-{arm}.stderr")
    raw = os.path.join(work, f"{tier}-{arm}-passes.stderr")
    rec = fm.run_under_sampler(base + ["-o", rlib, "-Ztime-passes", "-Ztime-passes-format=json"],
                               ROOT, env, raw, 5400)
    rows = parse_rows(raw)
    os.remove(raw)
    codegen = max((r for r in rows if r.get("pass") == "codegen_crate"),
                  key=lambda r: r["rss_end"], default=None)
    mono = max((r for r in rows if r.get("pass") == "monomorphization_collector_graph_walk"),
               key=lambda r: r["rss_end"], default=None)
    if codegen is None:
        raise SystemExit(f"phase: {arm} at {tier} produced no codegen_crate row "
                         f"({len(rows)} rows, exit {rec['exit']})")
    top = max(rows, key=lambda r: r["rss_end"])
    return {
        "host": host, "tier": tier, "lines": rung["lines"], "arm": arm,
        "compiler": fm.compiler_line(env),
        "arm_identity": fm.arm_identity(arm, pin),
        # This probe's own host grade, so the page can print the grade of the run
        # the number came from rather than borrowing the ladder's.
        "noise": (lambda n: {"level": n["level"], "claimable": n["claimable"],
                             "load": {"normalized": (n.get("load") or {}).get("normalized")}})(
            hostmod.noise(0.5)),
        "command": [os.path.basename(base[0]), " ".join(base[1:6])],
        "nocodegen": {"reps": noc_reps, "median_tree_pss_kb": noc_median,
                      "peaks": {"tree_pss_kb": noc_median,
                                "sum_vmhwm_kb": sorted(r["peaks"]["sum_vmhwm_kb"]
                                                       for r in noc_reps)[len(noc_reps) // 2]},
                      "cpu_s": round(sum(r["cpu_s"] for r in noc_reps) / len(noc_reps), 2)},
        "instrumented": {"exit": rec["exit"], "wall_s": rec["wall_s"], "cpu_s": rec["cpu_s"],
                         "peaks": rec["peaks"]},
        "passes": trim(rows, err),
        # rustc's JSON pass rows carry rss in *bytes*; everything else in this
        # experiment is kB, so convert once, here, and say so.
        "codegen": {"pass": codegen["pass"], "time_s": round(codegen["time"], 3),
                    "rss_start_kb": codegen["rss_start"] // 1024,
                    "rss_end_kb": codegen["rss_end"] // 1024},
        "max_rss_end_kb": top["rss_end"] // 1024, "max_rss_end_pass": top["pass"],
        "mono_end_kb": ((mono or {}).get("rss_end") or 0) // 1024 or None,
        "rlib_bytes": os.path.getsize(rlib) if os.path.exists(rlib) else 0,
    }


def cmd_run(args):
    plan = fm.read_json(fm.PLAN)
    pin = fm.read_json(fm.PIN)
    tiers = [t.strip() for t in args.tiers.split(",") if t.strip()]
    arms = [a.strip() for a in args.arms.split(",") if a.strip()]
    known = {r["id"].replace("tier-", ""): r for r in plan["rungs"]}
    if not tiers or not arms:
        raise SystemExit("phase: the selection resolved to no work")
    work = args.work or os.path.join(os.environ.get("HOME", "/tmp"), "busty-forge")
    artifact = (fm.read_json(args.out) if (args.merge and os.path.exists(args.out))
                else {"experiment": "forge-phases", "runs": []})
    held = {(r["host"], r["tier"], r["arm"]): i for i, r in enumerate(artifact["runs"])}
    errors = []
    for tier in tiers:
        if tier not in known:
            errors.append(f"{tier}: not a rung in plan.json")
            continue
        for arm in arms:
            print(f"=== phase {tier} {arm} ===", file=sys.stderr, flush=True)
            try:
                rec = measure(tier, known[tier], arm, pin, work, args.reps)
            except SystemExit as exc:
                errors.append(str(exc))
                continue
            if rec["instrumented"]["exit"] != 0:
                errors.append(f"{tier}/{arm}: the instrumented compile exited "
                              f"{rec['instrumented']['exit']}")
            for key in ("nocodegen", "instrumented"):
                if not rec[key]["peaks"]["tree_pss_kb"]:
                    errors.append(f"{tier}/{arm}: {key} peak is zero")
            idx = held.get((rec["host"], tier, arm))
            if idx is None:
                held[(rec["host"], tier, arm)] = len(artifact["runs"])
                artifact["runs"].append(rec)
            else:
                artifact["runs"][idx] = rec
    artifact["runs"].sort(key=lambda r: (r["host"], r["lines"], r["arm"]))
    # The published decomposition is the CI runner's, for the same reason the ladder
    # is: the page grades one host's rows and a device row has no grade beside it.
    host = fm.host_base()
    out = args.out if host == "ci" else os.path.join(HERE, "results", f"{host}-phases.json")
    fm.write_json(out, artifact)
    if host == "ci":
        fm.render(fm.read_json(fm.ARTIFACT) if os.path.exists(fm.ARTIFACT) else {"rungs": []},
                  artifact, fm.README, write=True)
    payload = {"ok": not errors, "runs": len(artifact["runs"]), "host": host,
               "rendered": host == "ci",
               "artifact": os.path.relpath(out, ROOT), "errors": errors}
    fm.emit(payload, args)
    return 0 if not errors else 2


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("run", help="one instrumented compile and one codegen-skipped compile per arm")
    p.add_argument("--tiers", default="250k")
    p.add_argument("--arms", default="rustc,forge")
    p.add_argument("--reps", type=int, default=3)
    p.add_argument("--out", default=ARTIFACT)
    p.add_argument("--work")
    p.add_argument("--merge", action="store_true")
    p.add_argument("--text", action="store_true")
    p.add_argument("--compact", action="store_true")
    args = ap.parse_args(argv)
    try:
        return cmd_run(args)
    except SystemExit as exc:
        if isinstance(exc.code, int) and exc.code in (0, None):
            raise
        fm.emit({"ok": False, "error": str(exc.code)}, args)
        return 2


if __name__ == "__main__":
    sys.exit(main())
