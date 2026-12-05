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
# one unit and agree with them. D-18 was the shape that reads as one basis while
# dividing two — a MiB numerator over a decimal-MB denominator — so the check
# wants the operands visible, in one unit, on the line that states the value, and
# the quotient beside them to be the one they divide to. A line that keeps its
# units straight and prints the wrong number is the same defect one step later.
MULTIPLE = re.compile(r"(?P<value>\d[\d,]*(?:\.\d+)?(?:\s*[–-]\s*\d[\d,]*(?:\.\d+)?)?)"
                      r"\s*(?:×|x(?![a-z]))")
OPERANDS = re.compile(r"(?P<a>[\d,.]+)\s*(?P<ua>MiB|MB|kB|GB)\s*÷\s*"
                      r"(?P<b>[\d,.]+)\s*(?P<ub>MiB|MB|kB|GB)")
# A printed operand is rounded (93.291 MiB ÷ 93.3 MiB in a cell), so the quotient
# can only be checked to a band; 1% is far inside the 4.6% a mixed basis moves.
QUOTIENT_TOLERANCE = 0.01


def _printed_multiples(line):
    values = []
    for match in MULTIPLE.finditer(line):
        for part in re.split(r"[–-]", match.group("value")):
            values.append(float(part.strip().replace(",", "")))
    return values


def basis_problems(carried):
    """Every printed multiple prints both operands, in one unit, and divides to itself."""
    problems = []
    for number, line in enumerate(carried.splitlines(), 1):
        multiples = _printed_multiples(line)
        if not multiples:
            continue
        pairs = [(float(m.group("a").replace(",", "")), m.group("ua"),
                  float(m.group("b").replace(",", "")), m.group("ub"))
                 for m in OPERANDS.finditer(line)]
        if not pairs:
            problems.append("block line %d prints a multiple with no `A MiB ÷ B MiB` beside "
                            "it: %s" % (number, line.strip()[:120]))
            continue
        mixed = [pair for pair in pairs if pair[1] != pair[3]]
        if mixed:
            problems.append("block line %d divides %s by %s, so the ratio mixes bases: %s"
                            % (number, mixed[0][1], mixed[0][3], line.strip()[:120]))
            continue
        quotients = [a / b for a, _, b, _ in pairs if b]
        for value in multiples:
            if not any(abs(value - q) <= QUOTIENT_TOLERANCE * q for q in quotients):
                problems.append("block line %d prints %s× and its operands divide to %s: %s"
                                % (number, ("%g" % value),
                                   ", ".join("%.2f" % q for q in quotients),
                                   line.strip()[:120]))
    return problems


def basis_self_test():
    """The basis check must fail on each line it exists for, and pass the real one."""
    bare = "| under rustc's pre-codegen set | 62.29× | 6,093 ÷ 97.8 |"
    mixed = "| under rustc's pre-codegen set | 62.29× | 6,093.5 MiB ÷ 97.8 MB (the peak converted) |"
    ascii_x = "| under rustc's pre-codegen set | 62.29x | 6,093.5 MiB ÷ 97.8 MB |"
    wrong = "| under rustc's pre-codegen set | 62.29× | 6,093.5 MiB ÷ 93.291 MiB |"
    clean = "| under rustc's pre-codegen set | 65.32× | 6,093.5 MiB ÷ 93.291 MiB |"
    clean_x = "| under rustc's pre-codegen set | 65.32x | 6,093.5 MiB ÷ 93.291 MiB |"
    ranged = "| the bar | 8.92–9.12× under | 831.9 MiB ÷ 93.291 MiB and 851.0 MiB ÷ 93.291 MiB |"
    problems = []
    for label, line, needle in (("a multiple with no operands", bare, "no `A MiB"),
                                ("operands in different units", mixed, "mixes bases"),
                                ("an ASCII `x` with mixed units", ascii_x, "mixes bases"),
                                ("a clean-basis quotient that is not the operands'",
                                 wrong, "operands divide to")):
        if not any(needle in problem for problem in basis_problems(line)):
            problems.append("the basis check accepted %s: %s" % (label, line))
    for label, line in (("a multiple with one basis", clean),
                        ("an ASCII `x` with one basis", clean_x),
                        ("a range whose endpoints are both the operands'", ranged)):
        if basis_problems(line):
            problems.append("the basis check rejected %s: %s" % (label, basis_problems(line)[0]))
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
