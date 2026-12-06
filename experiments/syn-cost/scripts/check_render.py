#!/usr/bin/env python3
"""Re-derive the README's block from the artifact and fail on any drift.

Same contract as the sibling experiments' checks: the block is rendered, never
written by hand, so a figure can only be right when the artifact and the markdown
agree. This script renders it again, diffs it against what the README carries,
scans every figure outside the block against the block, and — with `--mutate` —
edits one number at a time and requires the check to fail.

  ./scripts/check_render.py                # the committed pair
  ./scripts/check_render.py --mutate       # plus the mutation test

Exit 0 when the block re-derives and no mutation passes, 2 on any disagreement.
"""

import argparse
import difflib
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import render  # noqa: E402

README = os.path.join(os.path.dirname(HERE), "README.md")
DEFAULT_ARTIFACT = os.path.join(os.path.dirname(HERE), "results", "syn-cost.json")
BEGIN = "<!-- syn-cost:claims"
END = "<!-- /syn-cost:claims -->"

UNIT = re.compile(
    r"\d[\d,]*(?:\.\d+)?\s?[x×]\b"
    r"|\d[\d,]*(?:\.\d+)?\s?(?:MiB|MB|kB|KB|GB|%|×)"
    r"|\b\d{1,3}(?:,\d{3})+\b"
    r"|\b\d+\.\d+\b"
    r"|\b\d{4,}\b"
)
# Version identifiers, allowed only on a line that names their source.
ALLOW = {
    "2.0.119": "syn 2.0.119",
    "1.0.107": "proc-macro2 1.0.107",
}
NUM = re.compile(r"-?\d[\d,]*(?:\.\d+)?")


def bounds(text):
    start = text.find(BEGIN)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(END, start)
    if end < 0:
        return None
    return start, end


def check(artifact, text):
    problems = []
    where = bounds(text)
    if where is None:
        return ["the README has no syn-cost:claims block"]
    start, end = where
    carried = text[start:end]
    rendered = render.block(artifact)
    if carried.strip("\n") != rendered.strip("\n"):
        diff = "\n".join(difflib.unified_diff(
            carried.strip("\n").splitlines(), rendered.strip("\n").splitlines(),
            "README", "re-rendered", lineterm=""))
        problems.append("the block does not re-derive from the artifact:\n" + diff)

    inside = set(UNIT.findall(carried))
    for line_no, line in enumerate((text[:start] + text[end:]).splitlines(), 1):
        for figure in sorted(set(UNIT.findall(line))):
            if figure in inside:
                continue
            source = ALLOW.get(figure)
            if source and source in line:
                continue
            problems.append("line %d carries %r outside the block: no check re-derives it"
                            % (line_no, figure))

    verdict = render.verdict(artifact)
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
        return token[:-1] + "1"
    changed = value * 1.5 if value > 4 else value + 1
    if "." in token:
        return "{:,.1f}".format(changed) if "," in token else "{:.1f}".format(changed)
    return "{:,.0f}".format(changed) if "," in token else "{:.0f}".format(changed)


def mutations(artifact, text):
    start, end = bounds(text)
    carried = text[start:end]
    caught, missed = [], []
    for match in NUM.finditer(carried):
        token = match.group(0)
        mutated = mutate_number(token)
        if mutated == token:
            continue
        changed = text[:start] + carried[:match.start()] + mutated + carried[match.end():] + text[end:]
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
    caught, missed = [], []
    if args.mutate:
        caught, missed = mutations(artifact, text)
        if not caught:
            problems.append("the mutation test caught no number, so it tested nothing")
        if missed:
            problems.append("%d number(s) survive a mutation: %s"
                            % (len(missed), ", ".join(sorted(set(missed))[:8])))

    result = {"ok": not problems, "problems": problems,
              "mutations_caught": len(caught), "mutations_missed": len(missed)}
    if args.text:
        print(json.dumps(result, indent=1))
    else:
        print(json.dumps(result))
    return 0 if not problems else 2


if __name__ == "__main__":
    sys.exit(main())
