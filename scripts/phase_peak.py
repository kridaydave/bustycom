#!/usr/bin/env python3
"""Where inside the compile the per-line memory is: arenas at each boundary.

`shape_peak.py` split bustc's slope by input shape: statements 3,705 kB per 1k
lines, instantiations 3,536, types 2,218, items 1,757, all peaking at the `mono`
boundary. Which structure carries that is the next question, and a peak cannot
answer it: the arenas are 1-2% of the peak at the end of the build, so the store
is excluded as the whole story but not located either.

This stops the pipeline at each boundary it has and reads the arenas there.
`BUSTY_STOP_AFTER=<boundary>` makes `bustc` finish the boundary and return before
the next region starts, and `--print=busty-memory` prints the capacity bytes of
`store`, `sources` and `diags` at that instant. The boundaries are the regions
the pipeline actually separates — `parse`, `expand`, `lower`, `resolve`,
`coherence`, `items` (the fused per-item pass, typeck through codegen) and
`link` — and a request for a fused phase (`mir`, `mono`, ...) is refused by the
compiler with the fusion named, rather than honoured by stopping somewhere
nearby.

**A stop that was not reached has no reading.** If the build fails before the
requested boundary, `bustc` refuses with `the stop boundary ... was not reached`
and prints no counters; this script records that as `reached: false` with no
numbers rather than carrying the last boundary's counters over.

One JSON object on stdout, also written to `<out>/phases.json` beside a rendered
`<out>/summary.md`. Exit 0 every (shape, boundary) either measured or refused by
the compiler with its own diagnostic, 2 when a boundary produced neither, 4 when
`bustc` is missing.

  ./scripts/phase_peak.py --shapes items,statements --size 5k --text
  ./scripts/phase_peak.py --boundaries resolve,coherence,items,link --compact
"""

import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, HERE)

from harness.core import exec as ex  # noqa: E402
from harness.core import host, util  # noqa: E402
import head_to_head as h2h  # noqa: E402
import shape_peak as shapes  # noqa: E402

DEFAULT_SHAPES = "items,statements,instantiations"
# The two rows the shape study found on either side of the items baseline, plus
# the baseline itself: the point is to see what the expensive shapes add.
DEFAULT_BOUNDARIES = "parse,lower,resolve,items,link"
DEFAULT_SIZE = "10k"


def measure(entry, boundary, bustc, out_dir, timeout):
    """One stopped run: the arenas at `boundary`, and whether it was reached."""
    out_path = os.path.join(out_dir, "%s.rlib" % boundary)
    env = dict(os.environ)
    env["BUSTY_STOP_AFTER"] = boundary
    env["BUSTY_PHASE_STAMPS"] = os.path.join(out_dir, "%s-stamps.json" % boundary)
    # `--emit=link` is explicit because `--print=<anything>` clears the emit set:
    # without it the `link` boundary is unreachable in the one mode that reads the
    # arenas, and a boundary that cannot be reached is a row this instrument could
    # never fill.
    cmd = h2h.argv_for(bustc, entry, out_path) + ["--emit=link", "--print=busty-memory"]
    rec = ex.run(cmd, cwd=h2h.COMPILER_DIR, timeout=timeout, env=env, monitor_tree=True,
                 rss_interval_s=h2h.SAMPLE_INTERVAL_S, capture_head=h2h.CAPTURE)
    # The tree peak is the headline, not `ru_maxrss`: `wait4` reports the child and
    # all its waited-for descendants, so a `link` boundary's `ru_maxrss` is the
    # linker's high-water mark (62.8 MB against a 20.5 MB tree on a 3k-line crate),
    # and reading it would price `ld` as the compiler. Both are recorded.
    peak = rec.get("tree_rss_kb") or rec.get("maxrss_kb")
    row = {"boundary": boundary, "exit": rec.get("exit"),
           "peak_kb": peak, "peak_mb": h2h._mb(peak),
           "process_maxrss_kb": rec.get("maxrss_kb"),
           "process_maxrss_mb": h2h._mb(rec.get("maxrss_kb")),
           "tree_samples": rec.get("tree_samples"),
           "wall_ms": rec.get("wall_ms"), "reached": False,
           "peak_instrument": "tree VmRSS, 10 ms sampler" if rec.get("tree_rss_kb")
                              else "ru_maxrss (the tree exited inside one poll)"}
    arenas = {}
    for line in (rec.get("stdout_head") or "").splitlines():
        parts = line.split()
        if len(parts) == 2 and parts[0] in ("store", "sources", "diags", "bodies") and parts[1].isdigit():
            arenas[parts[0]] = int(parts[1])
    try:
        with open(env["BUSTY_PHASE_STAMPS"]) as f:
            stamps = json.load(f)
    except (OSError, ValueError):
        stamps = {}
    row["reached"] = bool(stamps.get("stop_reached"))
    row["stamp_stop_after"] = stamps.get("stop_after")
    row["phases_reached"] = [s.get("phase") for s in stamps.get("stamps") or []]
    if row["reached"]:
        row["arenas_bytes"] = arenas
        row["arenas_bytes_total"] = sum(arenas.values())
        row["arenas_mb"] = round(sum(arenas.values()) / 1e6, 3)
        if arenas and peak:
            row["arenas_share_of_peak"] = round(sum(arenas.values()) / 1000.0 / peak, 3)
    else:
        # The compiler's own refusal, verbatim: this script does not paraphrase a
        # reason into a bound it did not measure.
        row["refused"] = [l.strip() for l in (rec.get("stderr_head") or "").splitlines()
                          if l.startswith("error[")][:2]
    return row


def steps_of(rows):
    """What each region added: arena bytes and peak between consecutive boundaries."""
    kept = [r for r in rows if r.get("reached")]
    out = []
    for lo, hi in zip(kept, kept[1:]):
        out.append({
            "from": lo["boundary"], "to": hi["boundary"],
            "store_bytes": (hi["arenas_bytes"].get("store", 0)
                            - lo["arenas_bytes"].get("store", 0)),
            "sources_bytes": (hi["arenas_bytes"].get("sources", 0)
                              - lo["arenas_bytes"].get("sources", 0)),
            "arenas_bytes": hi["arenas_bytes_total"] - lo["arenas_bytes_total"],
            "peak_kb": (hi["peak_kb"] - lo["peak_kb"])
            if hi.get("peak_kb") and lo.get("peak_kb") else None,
        })
    return out


def render(payload):
    lines = ["### arenas at each boundary", ""]
    lines.append("one stopped run per row; a boundary the build did not reach carries no "
                 "number. kB are capacity bytes, MB are process peaks.")
    for shape in payload.get("shapes") or []:
        lines += ["", "**%s** — %s" % (shape["shape"], shape["description"]), "",
                  "| boundary | reached | peak | store | sources | diags | bodies (lower bound) | observed of peak |",
                  "|---|---|---:|---:|---:|---:|---:|---:|"]
        for row in shape["rows"]:
            arenas = row.get("arenas_bytes") or {}
            lines.append("| %s | %s | %s | %s | %s | %s | %s | %s |"
                         % (row["boundary"], "yes" if row["reached"] else "**no**",
                            "-" if not row.get("peak_mb") else "%.1f MB" % row["peak_mb"],
                            "-" if "store" not in arenas else "%.1f kB" % (arenas["store"] / 1000.0),
                            "-" if "sources" not in arenas else "%.1f kB" % (arenas["sources"] / 1000.0),
                            "-" if "diags" not in arenas else "%.1f kB" % (arenas["diags"] / 1000.0),
                            "-" if "bodies" not in arenas else "%.1f MB" % (arenas["bodies"] / 1e6),
                            "-" if not row.get("arenas_share_of_peak")
                            else "%.0f%%" % (100.0 * row["arenas_share_of_peak"])))
        for step in shape.get("steps") or []:
            lines.append("")
            lines.append("step %s → %s: store %+.1f kB, sources %+.1f kB, peak %s"
                         % (step["from"], step["to"], step["store_bytes"] / 1000.0,
                            step["sources_bytes"] / 1000.0,
                            "-" if step["peak_kb"] is None else "%+d kB" % step["peak_kb"]))
        for row in shape["rows"]:
            if not row["reached"] and row.get("refused"):
                lines.append("")
                lines.append("refused at `%s`: %s" % (row["boundary"], row["refused"][0]))
    if payload.get("error"):
        lines += ["", "**error** %s" % payload["error"]]
    lines.append("")
    return "\n".join(lines)


def _text(payload):
    out = []
    for shape in payload.get("shapes") or []:
        for row in shape["rows"]:
            arenas = row.get("arenas_bytes") or {}
            out.append("%-15s %-10s reached=%-5s peak %7s MB  store %7s kB  bodies %7s MB"
                       % (shape["shape"], row["boundary"], row["reached"],
                          "-" if not row.get("peak_mb") else "%.1f" % row["peak_mb"],
                          "-" if "store" not in arenas else "%.1f" % (arenas["store"] / 1000.0),
                          "-" if "bodies" not in arenas else "%.2f" % (arenas["bodies"] / 1e6)))
        for step in shape.get("steps") or []:
            out.append("%-15s step %s→%s  store %+.1f kB  peak %s"
                       % (shape["shape"], step["from"], step["to"], step["store_bytes"] / 1000.0,
                          "-" if step["peak_kb"] is None else "%+d kB" % step["peak_kb"]))
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="phase_peak", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--shapes", default=DEFAULT_SHAPES)
    ap.add_argument("--boundaries", default=DEFAULT_BOUNDARIES)
    ap.add_argument("--size", default=DEFAULT_SIZE, help="one size: the shapes are compared, "
                                                         "not the sizes")
    ap.add_argument("--bustc", default=h2h.DEBUG_BUSTC)
    ap.add_argument("--out", default="memory/phases")
    ap.add_argument("--timeout-s", type=float, default=1800)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--compact", action="store_true")
    args = ap.parse_args(argv)

    out_dir = os.path.join(ROOT, args.out)
    os.makedirs(out_dir, exist_ok=True)

    def finish(payload, code):
        util.write_json(os.path.join(out_dir, "phases.json"), payload)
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
    shape_names = [s.strip() for s in args.shapes.split(",") if s.strip()]
    boundaries = [b.strip() for b in args.boundaries.split(",") if b.strip()]
    unknown = [s for s in shape_names if s not in shapes.GENERATORS]
    if unknown:
        finish({"ok": False, "measured": 0, "error": "no such shape: %s (known: %s)"
                % (", ".join(unknown), ", ".join(sorted(shapes.GENERATORS)))}, 2)
    if not shape_names or not boundaries:
        finish({"ok": False, "measured": 0,
                "error": "no shape or no boundary requested: nothing would be measured"}, 2)

    info = host.host_info()
    noise = host.noise()
    payload = {"ok": True, "error": None, "size": args.size, "boundaries": boundaries,
               "shapes": [],
               "bustc": {"path": os.path.abspath(args.bustc),
                         "sha256": h2h._sha256_file(os.path.abspath(args.bustc)),
                         "profile": "debug"},
               "rustc": h2h._rustc_version(),
               "host": {"hostname": info.get("hostname"),
                        "cpu": info.get("cpu", {}).get("Model name"),
                        "threads": info.get("threads"),
                        "noise": {"level": noise.get("level"),
                                  "can_claim_differences": noise.get("claimable"),
                                  "load": noise.get("load")}},
               "instrument": {"units": "arena counters are bytes; peaks are kB; the render "
                                       "converts the counters to kB",
                              "stop": "BUSTY_STOP_AFTER=<boundary> in bustc: the boundary is "
                                      "finished, the next region is not entered",
                              "arenas": "--print=busty-memory, capacity bytes read at that "
                                        "instant",
                              "refusal": "a boundary the build did not reach carries no "
                                         "number: the compiler refuses it and prints none"}}
    problems = []
    for shape in shape_names:
        entry = shapes.build(shape, args.size, out_dir)
        sub = os.path.join(out_dir, "runs", shape, args.size)
        os.makedirs(sub, exist_ok=True)
        rows = [measure(entry, boundary, os.path.abspath(args.bustc), sub, args.timeout_s)
                for boundary in boundaries]
        payload["shapes"].append({"shape": shape, "lines": entry["lines"],
                                  "files": entry["files"], "source_sha256": entry["sha256"],
                                  "description": shapes.DESCRIPTIONS[shape],
                                  "rows": rows, "steps": steps_of(rows)})
        for row in rows:
            if not row["reached"] and not row.get("refused"):
                problems.append("%s %s: bustc exited %s with no refusal line"
                                % (shape, row["boundary"], row["exit"]))
    if not any(r["reached"] for s in payload["shapes"] for r in s["rows"]):
        problems.append("no boundary was reached in any shape: nothing was measured")
    payload["ok"] = not problems
    payload["error"] = problems or None
    finish(payload, 0 if not problems else 2)


if __name__ == "__main__":
    main()
