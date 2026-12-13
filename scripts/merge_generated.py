#!/usr/bin/env python3
"""Resolve a merge of two regenerations: take the side that measured last.

Called by git as the `busty-generated` merge driver (`.gitattributes`):

    %O  the merge base   %A  ours   %B  theirs

Every file that names this driver is *wholly generated* — a scoreboard, a set of
phase stamps, an inventory — so merging two of them line by line is meaningless and
a conflict marker in one is a broken artifact nobody should resolve by hand. The
driver picks the side with the later timestamp in `measured_at` (or `generated_at`,
or `at`), and writes it to `%A` with exit 0, which is an ordinary clean merge as far
as git is concerned.

Choosing a side is not choosing the truth: the scheduled writer
(the `derive` workflow, `.github/workflows/derive.yml`) re-measures master and replaces the file on
every run, and `scripts/check_derived.py` fails a branch that had to merge one of
these at all. The driver's job is that the merge never stops for a person.
"""

import json
import os
import sys

STAMPS = ("measured_at", "generated_at", "at", "written_at")


def stamps(document):
    """Every timestamp claim in a document, at any depth.

    Not only the top level: the inventory keeps its own under `provenance`, and a
    driver that could not see it would keep whichever side it was handed rather than
    the newer one.
    """
    found = []
    stack = [document]
    while stack:
        node = stack.pop()
        if isinstance(node, dict):
            for key, value in node.items():
                if key in STAMPS and isinstance(value, str) and value:
                    found.append(value)
                elif isinstance(value, (dict, list)):
                    stack.append(value)
        elif isinstance(node, list):
            stack.extend(item for item in node if isinstance(item, (dict, list)))
    return found


def stamp(path):
    """The file's latest timestamp claim, or None if it has none or is not JSON."""
    try:
        with open(path, encoding="utf-8") as f:
            document = json.load(f)
    except (OSError, ValueError):
        return None
    found = stamps(document)
    return max(found) if found else None


def main(argv):
    if len(argv) != 4:
        print("usage: merge_generated.py <base> <ours> <theirs>", file=sys.stderr)
        return 2
    _, _base, ours, theirs = argv
    if not os.path.exists(theirs):
        return 0
    if not os.path.exists(ours):
        with open(ours, "wb") as out, open(theirs, "rb") as f:
            out.write(f.read())
        return 0
    a, b = stamp(ours), stamp(theirs)
    # A file with no readable timestamp cannot be ordered, and a generated file that
    # cannot be ordered is not a generated file: leave ours in place and say so, so
    # the writer's gate is what decides rather than a coin.
    if a is None or b is None or b <= a:
        print("merge_generated: kept %s (their stamp %r, ours %r)" % (ours, b, a), file=sys.stderr)
        return 0
    with open(theirs, "rb") as f:
        body = f.read()
    with open(ours, "wb") as f:
        f.write(body)
    print("merge_generated: took %s (their stamp %r, ours %r)" % (theirs, b, a), file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
