#!/usr/bin/env python3
"""Fail when a published ratio is not one the artifact derives, or mixes bases.

Three review rounds found the same defect: a ratio in prose that divided one unit
by another and read like a measurement. Prose is where that class lives, so the
pages no longer carry hand-written ratios at all.

`experiments/store-peak/README.md` carries a `store-peak:claims` block and
`experiments/flat-store/README.md` a `store-peak:process` block, both rendered
from `experiments/store-peak/peak.json` by `scripts/store_peak.py`. This checks
three things and exits 2 on any of them:

  1. every block's content is byte-identical to what the artifact renders now, so
     a number cannot be typed over;
  2. every ratio line inside a block prints both operands and one unit
     (`8,318.6 MiB ÷ 220.8 MiB`), so a mixed-basis ratio cannot be written;
  3. no ratio appears anywhere else on either page.

One JSON object on stdout. Exit 0 clean, 2 a published ratio is not derived from
the artifact.

  ./scripts/check_ratios.py --text
  ./scripts/check_ratios.py --artifact experiments/store-peak/peak.json
"""

import argparse
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.join(ROOT, "scripts"))

import store_peak  # noqa: E402

# Every page is scanned end to end. There is no carve-out: the flat-store page's
# other rendered block (`real-source:claims`) is stripped by `outside_ratios` only
# because its own checker, `check_claims.py`, re-derives and compares it — and a
# test mutates a number in that block and asserts that checker fails first.
PAGES = {
    "experiments/store-peak/README.md": {"blocks": ["claims"], "whole_page": True},
    "experiments/flat-store/README.md": {"blocks": ["process"], "whole_page": True},
}


def check(artifact_path, pages=None, root=None):
    """Every problem, named by page and block; empty means every ratio derives."""
    pages = pages or PAGES
    root = root or ROOT
    data = json.load(open(artifact_path))
    rendered = store_peak.render_blocks(data)
    problems = []
    for page, spec in pages.items():
        text = open(os.path.join(root, page)).read()
        names = spec["blocks"] if isinstance(spec, dict) else spec
        for name in names:
            body = store_peak.block_body(text, name)
            if body is None:
                problems.append("%s: no %s block, so its ratios are typed by hand" % (page, name))
                continue
            if body != rendered[name].strip("\n"):
                got = body.splitlines()
                want = rendered[name].strip("\n").splitlines()
                first = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b),
                             min(len(got), len(want)))
                detail = ("line %d: published %r != rendered %r"
                          % (first + 1,
                             got[first][:90] if first < len(got) else "<end of block>",
                             want[first][:90] if first < len(want) else "<end of block>"))
                problems.append("%s: the %s block does not match the artifact (%s)"
                                % (page, name, detail))
            problems += ["%s: %s" % (page, p) for p in store_peak.basis_problems(name, body)]
        if spec.get("whole_page", True):
            problems += ["%s: %s" % (page, p) for p in store_peak.outside_ratios(text)]
    return problems


def main(argv=None):
    ap = argparse.ArgumentParser(prog="check_ratios", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--artifact",
                    default=os.path.join(ROOT, "experiments", "store-peak", "peak.json"))
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    try:
        problems = check(args.artifact)
    except (OSError, ValueError, KeyError) as exc:
        print(json.dumps({"ok": False, "error": str(exc), "problems": []}))
        return 2
    out = {"ok": not problems, "artifact": args.artifact,
           "pages": sorted(PAGES), "problems": problems}
    if args.text:
        for line in problems:
            print("FAIL " + line)
        print("ratios: %s" % ("ok, every published ratio derives from the artifact"
                              if not problems else "%d problem(s)" % len(problems)))
    else:
        print(json.dumps(out, indent=2))
    return 0 if not problems else 2


if __name__ == "__main__":
    sys.exit(main())
