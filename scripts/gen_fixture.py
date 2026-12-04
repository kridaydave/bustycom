#!/usr/bin/env python3
"""Generate one memory-tier crate from fixtures/tiers.json.

The output is deterministic: the same seed and line count give the same bytes,
so a CI run compares like with like. Generated source is gitignored.

  ./scripts/gen_fixture.py --list
  ./scripts/gen_fixture.py --tier 500k
  ./scripts/gen_fixture.py --lines 2000 --out /tmp/busty-fixture/probe

One JSON object on stdout; exit 2 on bad input.
"""

import argparse
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import fixture  # noqa: E402


def main(argv=None):
    ap = argparse.ArgumentParser(prog="gen_fixture", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tier", help="a tier named in fixtures/tiers.json")
    ap.add_argument("--lines", type=int, help="generate exactly this many lines instead")
    ap.add_argument("--out", help="directory to write; defaults to bench/fixture/<tier>")
    ap.add_argument("--seed", type=int)
    ap.add_argument("--fanout", type=int)
    ap.add_argument("--list", action="store_true", help="print the tier definitions")
    args = ap.parse_args(argv)

    try:
        if args.list:
            data = fixture.definitions(ROOT)
            out = {"seed": data["seed"], "fanout": data["fanout"],
                   "tiers": [{"name": t["name"], "lines": int(t["lines"])}
                             for t in data["tiers"]],
                   "dest": os.path.join(ROOT, fixture.DEST)}
        else:
            if not args.tier and not args.lines:
                raise SystemExit("busty: pass --tier or --lines")
            out = fixture.generate(ROOT, args.tier, lines=args.lines, dest_dir=args.out,
                                   seed=args.seed, fanout=args.fanout)
    except SystemExit as exc:
        if isinstance(exc.code, str):
            json.dump({"error": exc.code}, sys.stdout)
            sys.stdout.write("\n")
            sys.exit(2)
        raise
    json.dump(out, sys.stdout, indent=2)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
