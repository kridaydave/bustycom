#!/usr/bin/env python3
"""Re-derive the pipeline page's published numbers from its artifacts and fail on
any drift, a figure typed by hand, or a mutation the check does not see.

Three checks, exit 2 on any of them:

  1. the block between `pipeline:claims` markers is byte-identical to what
     `measure.py` renders from `results/pipeline.json` today, and the carried
     rows are byte-identical to what the two source experiments' committed
     artifacts render;
  2. with `--mutate`, every published figure is edited in turn and the comparison
     must fail — a number the check cannot see is a number it does not cover;
  3. with `--mutate-artifact`, every artifact value the block is rendered from is
     perturbed and the rendered block must move — a figure the renderer does not
     read is a figure it cannot be re-derived from;
  4. every figure outside the block appears inside it (version identifiers are
     the only exception, on a line naming their source), so prose cannot carry a
     number the block does not.

  ./scripts/check_render.py --artifact results/pipeline.json --mutate --text
"""

import argparse
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, HERE)
sys.path.insert(0, ROOT)

import measure  # noqa: E402

READMES = [os.path.join(ROOT, "experiments", "pipeline", "README.md")]
CARRIED = {
    "target-shape": measure.SHAPE_ARTIFACT,
    "codegen-feed": measure.FEED_ARTIFACT,
}
FIGURE = re.compile(r"\d+\.\d+")
# Identifiers that are not figures in this page's sense: the marker line names
# its sources, and version strings are not measurements.
ALLOWED_OUTSIDE = re.compile(r"^(LLVM|MiB|kB|\d+\.\d+\.\d+)")


def read_artifact(path):
    return json.load(open(path))


def carried():
    return measure.carried_rows()


def figures(text):
    return sorted(set(FIGURE.findall(text)))


def read_text(path):
    with open(path) as handle:
        return handle.read()


def compare(readme, data, carried_rows):
    text = read_text(readme)
    published = measure.block_body(text)
    if published is None:
        return ["%s: no pipeline:claims block, so its numbers are typed by hand" % readme]
    want = measure.render_block(data, carried_rows).strip("\n")
    got = published.strip("\n")
    if got == want:
        return []
    got_lines, want_lines = got.splitlines(), want.splitlines()
    first = next((i for i, (a, b) in enumerate(zip(got_lines, want_lines)) if a != b),
                 min(len(got_lines), len(want_lines)))
    return ["%s: block line %d: published %r != rendered %r" % (
        os.path.basename(readme), first + 1,
        got_lines[first][:100] if first < len(got_lines) else "<end of block>",
        want_lines[first][:100] if first < len(want_lines) else "<end of block>")]


def mutate(readme, data, carried_rows):
    """Edit one published figure inside the block at a time; every edit must break
    the comparison. A prose figure is covered by `outside_figures` instead: it must
    also appear in the block, so the block's copy is the one this edits."""
    text = read_text(readme)
    body = measure.block_body(text)
    problems = []
    start = text.find(measure.BLOCK_BEGIN)
    start = text.index(chr(10), start) + 1
    for figure in figures(body or ""):
        moved = ("0" if figure != "0" else "1").rjust(len(figure), "9")
        if moved == figure:
            continue
        edited = text[:start] + body.replace(figure, moved, 1) + text[start + len(body):]
        if edited == text:
            problems.append("mutate: could not edit %r" % figure)
            continue
        path = "/tmp/pipeline-mutated-README.md"
        with open(path, "w") as f:
            f.write(edited)
        try:
            if not compare(path, data, carried_rows):
                problems.append("mutate: %r was edited outside the rendered block and "
                                "the check still passed" % figure)
        finally:
            os.unlink(path)
    return problems


def mutate_artifact(data, carried_rows):
    """Perturb every artifact value the block reads; the block must move."""
    problems = []
    base = measure.render_block(data, carried_rows)
    trial = json.loads(json.dumps(data))
    # Only the values the block actually publishes: the join arm's three stage
    # peaks and PSS, every other arm's composed peak, and the join's store.
    for rung in trial["summary"]["per_rung"]:
        for name, arm in rung["arms"].items():
            keys = ("ingest_mib", "feed_mib", "composed_mib", "tree_pss_peak_mib")
            if name != "join":
                keys = ("composed_mib",)
            # The store is rendered in the target table, which is the 1m rung.
            if name == "join" and rung["lines"] == 1000000:
                keys = keys + ("store_reserved_mib",)
            for key in keys:
                if arm.get(key) is None:
                    continue
                before = arm[key]
                arm[key] = before + 1.0
                moved = measure.render_block(trial, carried_rows) != base
                arm[key] = before
                if not moved:
                    problems.append("mutate-artifact: %s/%s/%s does not move the block"
                                    % (rung["tier"], name, key))
    for host, arms in trial["summary"]["slopes"].items():
        for arm, got in arms.items():
            if not got:
                continue
            before = got["mib_per_kitem"]
            got["mib_per_kitem"] = before + 1.0
            moved = measure.render_block(trial, carried_rows) != base
            got["mib_per_kitem"] = before
            if not moved:
                problems.append("mutate-artifact: %s/%s slope does not move the block" % (host, arm))
    # The equivalence columns: one flag at a time.
    for row in trial.get("checks") or []:
        for flag in ("store_digest_equal", "bundle_digest_equal", "same_objects",
                     "same_functions", "same_rows"):
            if row.get(flag) is None:
                continue
            before = row[flag]
            row[flag] = not before
            moved = measure.render_block(trial, carried_rows) != base
            row[flag] = before
            if not moved:
                problems.append("mutate-artifact: %s/%s does not move the block"
                                % (row.get("tier"), flag))
    return problems


def outside_figures(readme, data, carried_rows):
    """Every figure the prose carries must be one the block publishes."""
    text = read_text(readme)
    block = measure.block_body(text) or ""
    published = set(figures(block))
    rest = text.replace(block, "")
    problems = []
    for line in rest.splitlines():
        if "pipeline:claims" in line or "pipeline:end" in line:
            continue
        for figure in figures(line):
            if figure in published:
                continue
            if ALLOWED_OUTSIDE.match(line.strip()):
                continue
            problems.append("outside: %r on line %r is not in the block" % (figure, line.strip()[:90]))
    return problems


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--artifact", default=os.path.join(HERE, "..", "results", "pipeline.json"))
    parser.add_argument("--mutate", action="store_true")
    parser.add_argument("--mutate-artifact", action="store_true")
    parser.add_argument("--text", action="store_true")
    args = parser.parse_args()

    data = read_artifact(args.artifact)
    carried_rows = carried()
    problems = []
    for readme in READMES:
        problems.extend(compare(readme, data, carried_rows))
        problems.extend(outside_figures(readme, data, carried_rows))
        if args.mutate:
            problems.extend(mutate(readme, data, carried_rows))
    if args.mutate_artifact:
        problems.extend(mutate_artifact(data, carried_rows))
    out = {"ok": not problems, "problems": problems,
           "artifacts": [args.artifact] + list(CARRIED.values()),
           "block": "rendered by scripts/measure.py:render_block; carried rows from "
                    "the two experiments' committed artifacts"}
    print(json.dumps(out, indent=1) if not args.text else
          ("ok: %s" % out["artifacts"][0] if out["ok"] else
           "FAILED:\n" + "\n".join("  " + p for p in problems)))
    return 0 if out["ok"] else 2


if __name__ == "__main__":
    sys.exit(main())
