#!/usr/bin/env python3
"""One tree's digest, and a hard stop when it is not the one a cell was measured on.

`experiments/frontend-1m/scripts/arms.py` defines the digest the repository's cells are keyed
by; `gen_blanket.py` prints the same one, so a tree generated today can be compared with a cell
committed yesterday. A mismatch is exit 2 -- a different crate, whose numbers are not these.

  ./fingerprint.py --tree ~/tb/out/trees/250000-bl
  ./fingerprint.py --tree ~/tb/out/trees/250000-bl --expect 4a64bc69...   # exit 2 on mismatch
"""

import argparse
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def tree_digest(root):
    spec = importlib.util.spec_from_file_location(
        "gen_blanket", os.path.join(HERE, "gen_blanket.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.tree_digest(root)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="fingerprint", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tree", required=True)
    ap.add_argument("--expect", help="the digest the tree must have; an empty value is a failure")
    args = ap.parse_args(argv)
    if not os.path.isdir(args.tree):
        print(json.dumps({"error": "no tree at %s" % args.tree}))
        return 2
    got = tree_digest(args.tree)
    if args.expect is not None and not args.expect.strip():
        print(json.dumps({"error": "no recorded digest was passed: that is not a pass",
                          "tree": args.tree}))
        return 2
    if args.expect and got != args.expect:
        print(json.dumps({"error": "tree digest %s is not %s" % (got, args.expect),
                          "tree": args.tree}))
        return 2
    print(json.dumps({"tree": args.tree, "tree_digest": got,
                      "matches": None if not args.expect else got == args.expect}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
