#!/usr/bin/env python3
"""Re-derive the README's block from the artifact and fail on any drift.

The block is not written by hand: ``scripts/measure.py render`` owns the
arithmetic and the prose, so a figure can only be right when the artifact and the
markdown agree. This script renders it again from ``results/feed.json``, compares
that with what the README carries between its markers character for character,
and fails on a character of drift.

Three things it checks, and each exists because the alternative is a greener
check than the truth:

- **the block**, re-rendered and diffed;
- **every number outside the block**, which must also appear inside it. A
  measured figure that escaped the block is a figure nothing re-derives. The only
  exceptions are version identifiers, each allowed only on a line that names its
  source (``llvm-sys`` or ``LLVM``);
- **the mutations**, with ``--mutate``: every numeric token in the block is
  changed in a copy of the README and the check must then fail. A check that
  passes its own mutations is not a check.

  ./scripts/check_render.py                       # the committed pair
  ./scripts/check_render.py --mutate              # plus the mutation test

Exit 0 when the block re-derives and no mutation passes, 2 on any disagreement.
"""

import argparse
import copy
import difflib
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import measure  # noqa: E402

README = os.path.join(os.path.dirname(HERE), "README.md")
DEFAULT_ARTIFACT = os.path.join(os.path.dirname(HERE), "results", "feed.json")
BEGIN = "<!-- codegen-feed:claims"
END = "<!-- /codegen-feed:claims -->"

# A figure escapes as a number with a unit, a grouped count, a decimal, or an
# ungrouped four-digit count. Same table the sibling check uses.
UNIT = re.compile(
    r"\d[\d,]*(?:\.\d+)?\s?[x×]\b"
    r"|\d[\d,]*(?:\.\d+)?\s?(?:MiB|MB|kB|KB|GB|%|×)"
    r"|\b\d{1,3}(?:,\d{3})+\b"
    r"|\b\d+\.\d+\b"
    r"|\b\d{4,}\b"
)
# Version identifiers, not measurements. Each is allowed only on a line that
# names the source: a pin bump then fails the check instead of silently
# exempting a measured figure.
ALLOW = {
    "231.0": "llvm-sys 231.0",
    "201.1": "llvm-sys 201.1",
    "20.1": "LLVM 20.1",
}

NUM = re.compile(r"-?\d[\d,]*(?:\.\d+)?")


def block_bounds(text):
    start = text.find(BEGIN)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(END, start)
    if end < 0:
        return None
    return start, end


def check(artifact, readme_text):
    """All problems with this pair. Empty means the page re-derives."""
    problems = []
    bounds = block_bounds(readme_text)
    if bounds is None:
        return ["the README has no `codegen-feed:claims` block to check"]
    start, end = bounds
    carried = readme_text[start:end]
    rendered, summary, verdict = measure.render_block(artifact)
    if carried.strip("\n") != rendered.strip("\n"):
        diff = "\n".join(difflib.unified_diff(
            carried.strip("\n").splitlines(), rendered.strip("\n").splitlines(),
            "README", "re-rendered", lineterm=""))
        problems.append("the block in the README does not re-derive from the artifact:\n" + diff)

    inside = set(UNIT.findall(carried))
    outside = (readme_text[:start] + readme_text[end:]).splitlines()
    for line_no, line in enumerate(outside, 1):
        for figure in sorted(set(UNIT.findall(line))):
            if figure in inside:
                continue
            source = ALLOW.get(figure)
            if source and source in line:
                continue
            problems.append(
                "line %d carries %r outside the block and the block does not, so no "
                "check re-derives it: %s" % (line_no, figure, line.strip()[:120]))

    if not verdict.get("ok"):
        problems.extend("gate: " + p for p in verdict.get("problems") or [])
    return problems


def mutate_number(token):
    digits = token.replace(",", "")
    try:
        value = float(digits)
    except ValueError:
        return token
    if value == 0:
        return token[:-1] + "1" if token[-1].isdigit() else token
    changed = value * 1.5 if value > 4 else value + 1
    if "." in token:
        out = "{:,.1f}".format(changed) if "," in token else "{:.1f}".format(changed)
    else:
        out = "{:,.0f}".format(changed) if "," in token else "{:.0f}".format(changed)
    return out


def outside_mutations(readme_text, artifact):
    """Every figure outside the block, changed: the scan must then fail.

    The outside scan is the check the last review round found missing its own
    mutation test, so it gets one: each UNIT figure outside the block is edited
    in place and `check` must reject the page (allow-listed version identifiers
    excepted, since they are not measurements).
    """
    bounds = block_bounds(readme_text)
    start, end = bounds
    outside = readme_text[:start] + readme_text[end:]
    caught, missed = [], []
    for figure in sorted(set(UNIT.findall(outside))):
        if figure in ALLOW:
            continue
        match = NUM.match(figure)
        if not match:
            continue
        token = match.group(0)
        mutated = mutate_number(token)
        if mutated == token:
            continue
        changed_outside = outside.replace(figure, figure.replace(token, mutated), 1)
        changed = readme_text[:start] + changed_outside + readme_text[end:]
        if check(artifact, changed):
            caught.append(figure)
        else:
            missed.append(figure)
    return caught, missed


def mutations(readme_text, start, end, artifact):
    """Every numeric token in the block, changed: the check must fail on each."""
    carried = readme_text[start:end]
    caught, missed = [], []
    for match in NUM.finditer(carried):
        token = match.group(0)
        mutated = mutate_number(token)
        if mutated == token:
            continue
        changed = (readme_text[:start] + carried[:match.start()] + mutated
                   + carried[match.end():] + readme_text[end:])
        if check(artifact, changed):
            caught.append(token)
        else:
            missed.append(token)
    return caught, missed


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--artifact", default=DEFAULT_ARTIFACT)
    ap.add_argument("--readme", default=README)
    ap.add_argument("--mutate", action="store_true")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args()

    artifact = json.load(open(args.artifact))
    text = open(args.readme).read()
    problems = check(artifact, text)
    caught = missed = out_caught = out_missed = []
    if args.mutate:
        bounds = block_bounds(text)
        caught, missed = mutations(text, bounds[0], bounds[1], artifact)
        if not caught:
            problems.append("the block mutation test caught no number, so it tested nothing")
        if missed:
            problems.append("%d block number(s) survive a mutation: %s"
                            % (len(missed), ", ".join(sorted(set(missed))[:8])))
        out_caught, out_missed = outside_mutations(text, artifact)
        if not out_caught:
            problems.append("the prose mutation test caught no number, so it tested nothing")
        if out_missed:
            problems.append("%d prose figure(s) survive a mutation: %s"
                            % (len(out_missed), ", ".join(sorted(set(out_missed))[:8])))

    out = {"ok": not problems, "problems": problems, "artifact": args.artifact,
           "mutations": {"block_caught": len(caught), "block_missed": len(missed),
                         "prose_caught": len(out_caught) if args.mutate else 0,
                         "prose_missed": len(out_missed) if args.mutate else 0}
           if args.mutate else None}
    if args.text:
        rendered, _, _ = measure.render_block(artifact)
        print(rendered)
        print()
    print(json.dumps(out, indent=1))
    return 0 if not problems else 2


if __name__ == "__main__":
    sys.exit(main())
