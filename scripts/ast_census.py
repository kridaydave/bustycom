#!/usr/bin/env python3
"""What the parsed tree costs, per node and per class, at a fixed crate size.

The boundary study says the statements shape carries more of its memory before
lowering than any other shape, and the head-to-head says that shape is the one
where bustc loses to rustc. This asks the representation question directly: what
does one node of this tree cost, which classes carry the bytes, and how much of a
node is its span — the three numbers that decide whether "pack the AST" is a
bounded change or a rewrite.

`bustc --print=busty-ast-census` counts as it builds, so every figure here comes
from one compile of one generated crate: no sampling, no inference, no model. A
row that could not be counted exits 2 rather than printing zeros.

One JSON object on stdout, also `<out>/census.json` beside `<out>/summary.md`.

  ./scripts/ast_census.py --shapes items,statements --size 5k --text
  ./scripts/ast_census.py --size 10k --release compiler/target/release/bustc --compact
"""

import argparse
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.join(ROOT, "scripts"))

from harness.core import util  # noqa: E402
import shape_peak  # noqa: E402

BUSTC = os.path.join(ROOT, "compiler", "target", "debug", "bustc")
SHAPES = ("items", "statements", "types", "instantiations")


def census_of(bustc, crate, out_dir, timeout):
    """One compile, asked for the census: the JSON object bustc prints last."""
    os.makedirs(out_dir, exist_ok=True)
    rmeta = os.path.join(out_dir, "census.rmeta")
    cmd = [bustc, "--edition", "2024", "--crate-type", "lib",
           "--crate-name", "census_" + os.path.basename(out_dir).replace("-", "_"),
           "--emit=metadata", "-o", rmeta, "--print=busty-ast-census", crate["path"]]
    rec = {"command": cmd, "crate": crate["name"], "lines": crate["lines"]}
    try:
        run = subprocess.run(cmd, cwd=os.path.join(ROOT, "compiler"), timeout=timeout,
                             capture_output=True, text=True)
    except subprocess.TimeoutExpired:
        rec.update({"status": "timeout", "error": "the compile did not finish in %ss" % timeout})
        return rec
    rec["exit"] = run.returncode
    payload = None
    for line in run.stdout.splitlines():
        line = line.strip()
        if line.startswith("{"):
            try:
                payload = json.loads(line)
            except ValueError:
                continue
    if payload is None:
        first = [l for l in run.stderr.splitlines() if l.startswith("error")]
        rec.update({"status": "refused" if run.returncode else "no_census",
                    "error": (first or ["bustc printed no census object"])[0][:300]})
        return rec
    rec["status"] = "measured"
    rec["census"] = payload
    return rec


def row_of(run):
    """One shape's row: the census normalised by lines, plus the class split."""
    census = run["census"]
    lines = run["lines"] or 1
    classes = sorted(census["classes"], key=lambda c: -c["inline_bytes"])
    total = census["inline_bytes"] or 1
    nodes = census["nodes"] or 1
    row = {
        "crate": run["crate"], "shape": run["crate"].split(":")[0], "lines": run["lines"],
        "status": run["status"],
        "bodies": census["bodies"],
        "nodes": census["nodes"],
        "stmt_nodes": census["stmt_nodes"],
        "expr_nodes": census["expr_nodes"],
        "nodes_per_klines": round(1000.0 * census["nodes"] / lines, 1),
        "inline_bytes": census["inline_bytes"],
        "inline_kb_per_klines": round(1000.0 * census["inline_bytes"] / lines / 1000.0, 1),
        "bytes_per_node": census["bytes_per_node"],
        "span_bytes": census["span_bytes"],
        "span_share": round(census["span_bytes"] / total, 4),
        "boxes": census["boxes"],
        "boxes_per_node": round(census["boxes"] / nodes, 3),
        "heap_bytes": census["heap_bytes"],
        "sizes": census["sizes"],
        "classes": [
            {"class": c["class"], "nodes": c["nodes"], "inline_bytes": c["inline_bytes"],
             "share": round(c["inline_bytes"] / total, 4), "boxes": c["boxes"]}
            for c in classes
        ],
    }
    return row


def summarise(rows, profile):
    """The per-shape table, and what a packed node would have to reach."""
    measured = [r for r in rows if r["status"] == "measured"]
    out = {"profile": profile, "rows": rows, "measured": len(measured)}
    if not measured:
        out["verdict"] = "no crate produced a census"
        return out
    biggest = max(measured, key=lambda r: r["bytes_per_node"])
    smallest = min(measured, key=lambda r: r["bytes_per_node"])
    out["bytes_per_node"] = {r["shape"]: r["bytes_per_node"] for r in measured}
    out["spread"] = round(biggest["bytes_per_node"] / smallest["bytes_per_node"], 2)
    lead = max(measured, key=lambda r: r["inline_kb_per_klines"])
    out["verdict"] = (
        "a node costs %.1f B on %s and %.1f B on %s, a %.2fx spread; the tree costs "
        "%.1f kB of inline storage per 1k source lines on %s, of which %.0f%% is spans"
        % (smallest["bytes_per_node"], smallest["shape"], biggest["bytes_per_node"],
           biggest["shape"], out["spread"], lead["inline_kb_per_klines"], lead["shape"],
           100.0 * lead["span_share"])
    )
    return out


def render(payload):
    # The early exits (a binary that is not there, a shape that could not be
    # counted) finish with a payload that has no `profiles`. Without this branch
    # the traceback replaced the exit code, so a missing release binary read as a
    # crash instead of the exit 4 that names the file it wanted.
    if "profiles" not in payload:
        return "### what the parsed tree costs\n\ncensus did not run: %s\n" % payload.get("error")
    lines = ["### what the parsed tree costs", ""]
    lines.append("one compile per row; `nodes` are counted as the tree is built, and "
                 "`inline kB/1k lines` is the tree's own storage per thousand source lines.")
    for profile in payload["profiles"]:
        lines += ["", "**%s build**" % profile["profile"], "",
                  "| shape | lines | nodes | nodes/1k lines | inline kB/1k lines | B per node "
                  "| span share | boxes per node |",
                  "|---|---:|---:|---:|---:|---:|---:|---:|"]
        for r in profile["rows"]:
            if r["status"] != "measured":
                lines.append("| %s | %s | - | - | - | - | - | refused: %s |"
                             % (r["shape"], r["lines"], r.get("error", r["status"])))
                continue
            lines.append("| %s | %d | %d | %.1f | %.1f | **%.1f** | %.0f%% | %.2f |"
                         % (r["shape"], r["lines"], r["nodes"], r["nodes_per_klines"],
                            r["inline_kb_per_klines"], r["bytes_per_node"],
                            100.0 * r["span_share"], r["boxes_per_node"]))
        for r in profile["rows"]:
            if r["status"] != "measured":
                continue
            lines += ["", "%s — the classes that carry it:" % r["shape"], "",
                      "| class | nodes | inline bytes | share | boxes |",
                      "|---|---:|---:|---:|---:|"]
            for c in r["classes"][:6]:
                lines.append("| %s | %d | %.1f kB | %.0f%% | %d |"
                             % (c["class"], c["nodes"], c["inline_bytes"] / 1000.0,
                                100.0 * c["share"], c["boxes"]))
        lines += ["", profile["verdict"]]
    return "\n".join(lines) + "\n"


def _text(payload):
    if "profiles" not in payload:
        return "census did not run: %s" % payload.get("error")
    out = []
    for profile in payload["profiles"]:
        out.append("[%s build]" % profile["profile"])
        for r in profile["rows"]:
            if r["status"] != "measured":
                out.append("%-14s %s" % (r["shape"], r.get("error", r["status"])))
                continue
            out.append("%-14s %6d lines  %6d nodes  %7.1f nodes/1k  %7.1f kB/1k  "
                       "%6.1f B/node  span %2.0f%%  boxes %.2f"
                       % (r["shape"], r["lines"], r["nodes"], r["nodes_per_klines"],
                          r["inline_kb_per_klines"], r["bytes_per_node"],
                          100.0 * r["span_share"], r["boxes_per_node"]))
        out.append(profile["verdict"])
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="ast_census", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--bustc", default=BUSTC, help="the compiler to ask")
    ap.add_argument("--release", dest="release_bustc",
                    help="a second binary; its rows are reported as the release build")
    ap.add_argument("--shapes", default=",".join(SHAPES))
    ap.add_argument("--size", default="5k")
    ap.add_argument("--out", default="memory/ast-census")
    ap.add_argument("--timeout", type=float, default=900.0)
    ap.add_argument("--text", action="store_true", help="human-readable lines")
    ap.add_argument("--compact", action="store_true", help="one JSON line")
    args = ap.parse_args(argv)

    # `census_of` runs bustc with `cwd=compiler`, so a path that is relative to
    # the repository root is checked with `isfile` and then not found by the
    # executor: the CI step passes `compiler/target/debug/bustc` and died with
    # `FileNotFoundError` one directory too deep. Resolve both binaries here, so
    # the existence check and the compile look at the same file.
    for flag in ("bustc", "release_bustc"):
        value = getattr(args, flag)
        if value and not os.path.isabs(value):
            setattr(args, flag, os.path.join(ROOT, value))

    out_dir = os.path.join(ROOT, args.out)
    os.makedirs(out_dir, exist_ok=True)
    shapes = [s.strip() for s in args.shapes.split(",") if s.strip()]
    if not shapes:
        shapes = list(SHAPES)

    def finish(payload, code):
        util.write_json(os.path.join(out_dir, "census.json"), payload)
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

    binaries = [("debug", args.bustc)]
    if args.release_bustc:
        binaries.append(("release", args.release_bustc))
    for _, path in binaries:
        if not os.path.isfile(path):
            finish({"ok": False, "error": "no bustc at %s" % path, "measured": 0}, 4)

    profiles = []
    for profile, path in binaries:
        rows = []
        for shape in shapes:
            crate = shape_peak.build(shape, args.size, os.path.join(out_dir, profile))
            run = census_of(path, crate, os.path.join(out_dir, profile, "runs", shape), args.timeout)
            rows.append(row_of(run) if run["status"] == "measured" else {
                "shape": shape, "lines": crate["lines"], "status": run["status"],
                "error": run.get("error")})
        profiles.append(summarise(rows, profile))

    problems = ["%s: %s" % (p["profile"], r["shape"]) for p in profiles
                for r in p["rows"] if r["status"] != "measured"]
    payload = {"ok": not problems and all(p["measured"] for p in profiles),
               "error": problems or None,
               "size": args.size,
               "profiles": profiles,
               "measured": sum(p["measured"] for p in profiles),
               "verdict": " | ".join(p["verdict"] for p in profiles),
               "artifacts": {"json": os.path.join(args.out, "census.json"),
                             "summary": os.path.join(args.out, "summary.md")}}
    finish(payload, 0 if payload["ok"] else 2)


if __name__ == "__main__":
    main()
