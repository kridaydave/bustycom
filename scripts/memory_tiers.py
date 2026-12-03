#!/usr/bin/env python3
"""Measure the memory tiers in CI, gate the peaks, and stop at the runner's ceiling.

For each tier, ascending by line count: generate the crate from
`fixtures/tiers.json`, run the `costs-10x` plan against that one tier, then gate
every case -- both peaks present, every sizes glob matched, no failure that is
not a declined metric. Wall time is never read here.

A tier is only attempted while the measured slope says its peak RSS stays under
the ceiling; the first tier that reaches the ceiling becomes the recorded
ceiling and every larger tier is declined with the measured reason. Nothing is
guessed from line counts alone: the projection is the last measured point plus
the last measured rss_kb-per-line.

One JSON object on stdout, also written to `<out>/gate.json`. Exit 0 every gated
tier passed, 2 a case failed for a reason that is not a declined metric, 3 a
budget ran out.
"""

import argparse
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import fixture, gate, util  # noqa: E402

PLAN = "costs-10x"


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
            "n": entry.get("n"), "n_ok": entry.get("n_ok"),
            "maxrss_kb": None if rss_mb is None else round(rss_mb * 1024),
            "tree_pss_kb": None if pss_mb is None else round(pss_mb * 1024),
            "sizes": sizes,
        }
        incr = entry.get("incremental")
        if incr:
            out[variant]["incremental"] = {
                "cache_bytes": _median(incr, "cache_bytes"),
                "dep_graph_bytes": _median(incr, "dep_graph_bytes"),
            }
    return out


def _exhausted(rows):
    """Did the compiler itself die asking the kernel for memory?"""
    for row in rows:
        if row.get("status") == "ok":
            continue
        exit_code = row.get("exit")
        head = (row.get("err_head") or "").lower()
        if exit_code in (137, 134, 101, -9, -6):
            return f"exit {exit_code}"
        for needle in ("memory allocation of", "cannot allocate memory", "out of memory"):
            if needle in head:
                return f"{needle!r} in stderr"
    return None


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
            return f"{n:.1f} {unit}" if unit != "B" else f"{int(n)} B"
        n /= 1024


def _summary(payload) -> str:
    """Markdown for the workflow's job summary: peaks, bytes, and the slope."""
    lines = ["### memory tiers", ""]
    if payload.get("floor_kb"):
        lines.append(f"floor {_mb(payload['floor_kb'])} (`rustc --version`, "
                     f"exact `ru_maxrss`) · ceiling {payload.get('ceiling_mb')} MB")
        lines.append("")
    lines.append("| Tier | Lines | rlib peak RSS | rlib peak PSS | rlib bytes | rmeta bytes |")
    lines.append("|---|---:|---:|---:|---:|---:|")
    for tier in payload.get("tiers") or []:
        rlib = (tier.get("cases") or {}).get("rlib") or {}
        meta = (tier.get("cases") or {}).get("metadata") or {}
        def size(case, glob):
            return _bytes(((case.get("sizes") or {}).get(glob) or {}).get("bytes"))
        lines.append(f"| {tier['tier']} | {tier['lines']:,} | {_mb(rlib.get('maxrss_kb'))} | "
                     f"{_mb(rlib.get('tree_pss_kb'))} | {size(rlib, '*.rlib')} | "
                     f"{size(meta, '*.rmeta')} |")
    for name, declined in (payload.get("declined") or {}).items():
        lines += ["", f"- **{name} declined** — {declined}"]
    for variant, table in (payload.get("slope") or {}).items():
        overall = table.get("overall")
        if not overall:
            continue
        lines += ["", f"{variant}: {overall['bytes_per_line']} bytes/line, "
                      f"{overall['rss_kb_per_line']} kB/line between {overall['from']} and "
                      f"{overall['to']}" +
                      (f"; the fixed floor stops dominating at "
                       f"{table['floor_cross_lines']:,} lines"
                       if table.get("floor_cross_lines") else "")]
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

    defs = fixture.definitions(ROOT)
    ceiling_mb = args.ceiling_mb or float(defs.get("ceiling_mb") or 5500)
    names = [t["name"] for t in defs["tiers"]]
    if args.tiers:
        wanted = [t.strip() for t in args.tiers.split(",") if t.strip()]
        names = [n for n in names if n in wanted]
        missing = [n for n in wanted if n not in names]
        if missing:
            raise SystemExit(f"busty: no such tier: {', '.join(missing)}")
    by_tier = {t["name"]: int(t["lines"]) for t in defs["tiers"]}

    cases = plan_cases()
    expected = {}
    commands = {}
    for case in cases.get("cases") or []:
        group = case.get("group")
        if group in by_tier:
            expected.setdefault(group, []).append(case["id"])
            commands.setdefault(group, {})[case.get("variant")] = case.get("run")

    out = os.path.join(ROOT, args.out)
    os.makedirs(out, exist_ok=True)
    util.write_json(os.path.join(out, "plan.json"), cases)

    def finish(payload, code):
        payload["ceiling_mb"] = ceiling_mb
        util.write_json(os.path.join(out, "gate.json"), payload)
        with open(os.path.join(out, "summary.md"), "w") as f:
            f.write(_summary(payload))
        json.dump(payload, sys.stdout, indent=2)
        sys.stdout.write("\n")
        sys.exit(code)

    # The floor first: rustc --version alone. Its exact per-process peak is what
    # every tier's slope has to outweigh, and it is cheap.
    log("floor")
    done = _busty("run", "--plan", PLAN, "--only", "floor", "--budget-s", "120", "--json")
    floor_run = _json(done.stdout)
    if floor_run is None or done.returncode == 3:
        finish({"ok": False, "error": "the floor run did not finish",
                "stderr": (done.stderr or "")[-800:]}, 2)
    floor_rows = _rows(floor_run["path"])
    floors = [r["maxrss_kb"] for r in floor_rows if r.get("maxrss_kb")]
    floor_kb = round(sum(floors) / len(floors)) if floors else None

    tiers, declined, points, failures = [], {}, {}, []
    ceiling = None
    for name in names:
        if ceiling is not None:
            declined[name] = ceiling["reason"]
            continue
        lines = by_tier[name]
        log(f"generate {name}")
        generated = fixture.generate(ROOT, name)
        log(f"run {name}")
        done = _busty("run", "--plan", PLAN, "--only", name, "--budget-s",
                      str(args.budget_s), "--json")
        run = _json(done.stdout)
        if run is None:
            failures.append(f"{name}: busty run printed no JSON: "
                            f"{(done.stderr or '').strip()[:300]}")
            break
        if done.returncode == 3:
            failures.append(f"{name}: the {args.budget_s:g} s budget ran out "
                            f"({run.get('counts')})")
            break
        util.write_json(os.path.join(out, f"run-{name}.json"), run)
        rows, summary = _rows(run["path"]), _summary_json(run["path"])
        gated = gate.check(rows, expected=expected.get(name, []))
        peaks = _case_peaks(summary, name)
        peak_kb = max((p.get("maxrss_kb") or 0) for p in peaks.values()) if peaks else 0
        bad = _exhausted(rows)
        record = {"tier": name, "lines": lines, "generated": generated,
                  "run": run.get("run"), "path": run["path"], "commands": commands.get(name),
                  "cases": peaks, "peak_mb": round(peak_kb / 1024, 1) if peak_kb else None,
                  "gate": gated}
        tiers.append(record)
        if bad or (peak_kb and peak_kb / 1024 >= ceiling_mb):
            ceiling = {"tier": name, "lines": lines,
                       "peak_mb": record["peak_mb"], "ceiling_mb": ceiling_mb,
                       "reason": (f"{name} " + (f"died allocating ({bad})" if bad else
                                  f"peaked at {record['peak_mb']} MB, at or above the "
                                  f"{ceiling_mb:g} MB the runner can hold"))
                       + "; larger tiers declined"}
            declined[name] = ceiling["reason"]
            record["at_ceiling"] = True
            break
        if not gated["ok"]:
            failures.extend(gated["failed"])
            break
        for variant, case in peaks.items():
            if case.get("maxrss_kb") and case.get("sizes"):
                size = next(iter(case["sizes"].values()), {})
                points.setdefault(variant, []).append({
                    "tier": name, "lines": lines,
                    "bytes": size.get("bytes") or 0,
                    "rss_kb": case["maxrss_kb"], "pss_kb": case.get("tree_pss_kb") or 0,
                })
        # Ask the measured slope before attempting anything larger.
        bigger = [n for n in names if n not in declined and n != name
                  and by_tier[n] > lines]
        if bigger and peak_kb:
            next_name = bigger[0]
            projected = _project(points.get("rlib", []), by_tier[next_name])
            if projected and projected / 1024 >= ceiling_mb:
                ceiling = {"tier": name, "lines": lines, "peak_mb": record["peak_mb"],
                           "ceiling_mb": ceiling_mb,
                           "projected_mb": round(projected / 1024, 1),
                           "reason": (f"{next_name} declined: projected "
                                      f"{round(projected / 1024, 1)} MB from the measured "
                                      f"{record['peak_mb']} MB at {lines} lines, above the "
                                      f"{ceiling_mb:g} MB ceiling")}
                for larger in bigger:
                    declined[larger] = ceiling["reason"]

    slopes = {variant: gate.slope(pts, floor_kb=floor_kb)
              for variant, pts in sorted(points.items())}
    payload = {"ok": not failures and not any(t["gate"]["failed"] for t in tiers
                                              if not t.get("at_ceiling")),
               "floor_kb": floor_kb, "declined": declined, "tiers": tiers,
               "slope": slopes, "failed": failures}
    finish(payload, 0 if payload["ok"] else 2)


if __name__ == "__main__":
    main()
