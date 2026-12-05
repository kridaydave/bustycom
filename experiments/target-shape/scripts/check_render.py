#!/usr/bin/env python3
"""Re-render the README's block from the artifact and fail on any drift.

The block is not written by hand: `scripts/measure.py render` owns the arithmetic
and the prose, so a figure can only be right when the artifact and the markdown
agree. This script renders it again from `results/peak.json`, compares that with
what the README carries between its markers character for character, and fails on
a character of drift.

Three things it checks, and each one exists because the alternative is a greener
check than the truth:

- **the block**, re-rendered and diffed;
- **every number outside the block**, which must also appear inside it: a
  measured figure that escaped the block is a figure nothing re-derives, and
  moving a rule over the whole page beats a rule plus a carve-out;
- **every printed multiple**, which must print both its operands in one unit: a
  ratio that divides a MiB numerator by a decimal-MB denominator reads as one
  basis while dividing two;
- **the mutations**, with `--mutate`: every numeric token in the block is changed
  in a copy of the README and the check must then fail. A check that passes its
  own mutations is not a check.

  ./scripts/check_render.py                       # the committed pair
  ./scripts/check_render.py --mutate              # plus the mutation test
  ./scripts/check_render.py --artifact ... --readme ...

Exit 0 when the block re-derives and no mutation passes, 2 on any disagreement.
One JSON object on stdout unless `--text`.
"""

import argparse
import difflib
import importlib.util
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
DEFAULT_ARTIFACT = os.path.join(CRATE, "results", "peak.json")
DEFAULT_README = os.path.join(CRATE, "README.md")
BEGIN = ("<!-- target-shape:claims (rendered from results/peak.json by "
         "scripts/measure.py render; re-derived and compared by scripts/check_render.py) -->")
END = "<!-- /target-shape:claims -->"
# A figure that escaped the block. A unit is the obvious form, but a measurement
# also escapes as a bare count (181,068) or a bare decimal (93.3), and both were
# surviving a mutation of the block until this was widened: a number outside the
# block must appear inside it, whatever it is wearing.
UNIT = re.compile(
    r"\d[\d,]*(?:\.\d+)?\s?(?:MiB|MB|kB|KB|GB|%|×)"   # a number with a unit
    r"|\b\d{1,3}(?:,\d{3})+\b"                          # a grouped count
    r"|\b\d+\.\d+\b"                                    # a decimal
    r"|\b\d{4,}\b"                                        # an ungrouped count
)
# A printed multiple is a ratio, and a ratio line has to print both operands in
# one unit. D-18 was the other shape — a MiB numerator over a decimal-MB
# denominator, which reads as one basis while dividing two — so the check needs
# the operands to be visible, in the same unit, on the line that states the value.
MULTIPLE = re.compile(r"\d[\d,]*(?:\.\d+)?\s*×")
OPERANDS = re.compile(r"(?P<a>[\d,.]+)\s*(?P<ua>MiB|MB|kB|GB)\s*÷\s*"
                      r"(?P<b>[\d,.]+)\s*(?P<ub>MiB|MB|kB|GB)")


def basis_problems(carried):
    """Every printed multiple prints both operands, in one unit."""
    problems = []
    for number, line in enumerate(carried.splitlines(), 1):
        if not MULTIPLE.search(line):
            continue
        operands = OPERANDS.search(line)
        if not operands:
            problems.append("block line %d prints a multiple with no `A MiB ÷ B MiB` beside "
                            "it: %s" % (number, line.strip()[:120]))
        elif operands.group("ua") != operands.group("ub"):
            problems.append("block line %d divides %s by %s, so the ratio mixes bases: %s"
                            % (number, operands.group("ua"), operands.group("ub"),
                               line.strip()[:120]))
    return problems


def basis_self_test():
    """The basis check must fail on the line it exists for."""
    mixed = "| under rustc's pre-codegen set | 62.29× | 6,093.5 MiB ÷ 97.8 MB (the peak converted) |"
    bare = "| under rustc's pre-codegen set | 62.29× | 6,093 ÷ 97.8 |"
    clean = "| under rustc's pre-codegen set | 65.32× | 6,093.5 MiB ÷ 93.3 MiB |"
    problems = []
    if not basis_problems(bare):
        problems.append("the basis check accepted a multiple with no operands")
    if basis_problems(clean):
        problems.append("the basis check rejected a multiple with one basis: %s"
                        % basis_problems(clean)[0])
    if not any("mixes bases" in p for p in basis_problems(mixed)):
        problems.append("the basis check accepted a line whose operands carry different units")
    return problems


def load_measure():
    spec = importlib.util.spec_from_file_location("target_shape_measure",
                                                  os.path.join(HERE, "measure.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def block(text):
    start = text.find(BEGIN)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(END, start)
    if end < 0:
        return None
    return start, end


def check(artifact, readme_text, measure):
    problems = []
    bounds = block(readme_text)
    if bounds is None:
        return ["the README has no `target-shape:claims` block to check"]
    start, end = bounds
    carried = readme_text[start:end]
    rendered = measure.render(artifact) + "\n"
    if carried.strip("\n") != rendered.strip("\n"):
        diff = "\n".join(difflib.unified_diff(
            carried.strip("\n").splitlines(), rendered.strip("\n").splitlines(),
            "README", "re-rendered", lineterm=""))
        problems.append("the block in the README does not re-derive from the artifact:\n" + diff)

    inside = set(UNIT.findall(carried))
    outside = readme_text[:start] + readme_text[end:]
    for figure in sorted(set(UNIT.findall(outside))):
        if figure not in inside:
            problems.append("the prose carries %r and the block does not, so no check "
                            "re-derives it" % figure)
    problems += basis_problems(carried)
    return problems


def mutations(readme_text, start, end, measure, artifact):
    """Every numeric token in the block, changed: the check must fail on each."""
    carried = readme_text[start:end]
    caught = []
    missed = []
    for match in re.finditer(r"-?\d[\d,]*(?:\.\d+)?", carried):
        token = match.group(0)
        mutated_token = mutate_number(token)
        if mutated_token == token:
            continue
        mutated_readme = (readme_text[:start]
                          + carried[:match.start()] + mutated_token
                          + carried[match.end():] + readme_text[end:])
        if check(artifact, mutated_readme, measure):
            caught.append(token)
        else:
            missed.append(token)
    return caught, missed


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


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--artifact", default=DEFAULT_ARTIFACT)
    parser.add_argument("--readme", default=DEFAULT_README)
    parser.add_argument("--mutate", action="store_true")
    parser.add_argument("--text", action="store_true")
    args = parser.parse_args(argv)

    measure = load_measure()
    try:
        artifact = json.load(open(args.artifact))
    except (OSError, ValueError) as exc:
        print(json.dumps({"ok": False, "error": "cannot read %s: %s" % (args.artifact, exc)}))
        return 2
    try:
        readme_text = open(args.readme).read()
    except OSError as exc:
        print(json.dumps({"ok": False, "error": "cannot read %s: %s" % (args.readme, exc)}))
        return 2

    problems = check(artifact, readme_text, measure)
    bounds = block(readme_text)
    caught = missed = []
    if args.mutate and bounds:
        problems += basis_self_test()
        caught, missed = mutations(readme_text, bounds[0], bounds[1], measure, artifact)
        if not caught:
            problems.append("the mutation test caught no number, so it tested nothing")
        if missed:
            problems.append("%d published number(s) survive a mutation: %s"
                            % (len(missed), ", ".join(sorted(set(missed))[:8])))
    ok = not problems
    payload = {"ok": ok, "artifact": args.artifact, "readme": args.readme,
               "problems": problems,
               "mutations": {"caught": len(caught), "missed": len(missed)} if args.mutate else None}
    print(json.dumps(payload, indent=1 if args.text else None))
    return 0 if ok else 2


if __name__ == "__main__":
    sys.exit(main())
