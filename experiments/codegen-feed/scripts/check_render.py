#!/usr/bin/env python3
"""Re-derive the README's published block and fail on any drift.

The block is rendered from ``results/feed.json``; this script renders it again
and compares character for character. ``--mutate`` edits one published figure at
a time in a copy of the artifact, re-renders, and asserts the block moves — a
check that cannot fail on a mutation of the line it exempts is not a check.

Exit 0 when the block matches and every mutation was detected; 2 otherwise.
"""

import argparse
import copy
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import measure  # noqa: E402

README = os.path.join(os.path.dirname(HERE), "README.md")
START = "<!-- codegen-feed:claims"
END = "<!-- /codegen-feed:claims -->"


def readme_block():
    text = open(README).read()
    lo = text.index(START)
    lo = text.index("\n", lo) + 1
    hi = text.index(END)
    return text[lo:hi].strip("\n")


def mutated(art, arm, delta):
    out = copy.deepcopy(art)
    for row in out["rows"]:
        if row.get("arm") == arm and row.get("peak_mib") is not None:
            row["peak_mib"] = round(row["peak_mib"] + delta, 3)
            return out
    raise AssertionError("no %s row to mutate" % arm)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--artifact", default=os.path.join(
        os.path.dirname(HERE), "results", "feed.json"))
    ap.add_argument("--mutate", action="store_true")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args()

    art = json.load(open(args.artifact))
    block, summary, verdict = measure.render_block(art)
    committed = readme_block()
    problems = []
    if block != committed:
        problems.append("the README block does not match the artifact")
        for a, b in zip(block.splitlines(), committed.splitlines()):
            if a != b:
                problems.append("  artifact: %s" % a)
                problems.append("  README  : %s" % b)
                break
    if not verdict.get("ok"):
        problems.extend("gate: " + p for p in verdict.get("problems") or [])

    mutations = []
    if args.mutate:
        for arm in ("feed", "feedfresh", "batch"):
            for delta in (1.0, -1.0):
                m = mutated(art, arm, delta)
                other, _, _ = measure.render_block(m)
                if other == committed:
                    problems.append("mutation %s%+g was not detected" % (arm, delta))
                else:
                    mutations.append("%s%+g" % (arm, delta))
        # The free-of-charge row is the one a reader would doubt first: mutate
        # the floor itself and require the published block to move.
        m = copy.deepcopy(art)
        for row in m["rows"]:
            if row.get("arm") == "floor1" and row.get("peak_mib") is not None:
                row["peak_mib"] = round(row["peak_mib"] + 2.0, 3)
                break
        other, _, _ = measure.render_block(m)
        if other == committed:
            problems.append("mutation floor1+2 was not detected")
        else:
            mutations.append("floor1+2")

    out = {"ok": not problems, "problems": problems, "mutations_detected": mutations,
           "artifact": args.artifact}
    if args.text:
        print(block)
        print()
    print(json.dumps(out, indent=1))
    return 0 if not problems else 2


if __name__ == "__main__":
    sys.exit(main())
