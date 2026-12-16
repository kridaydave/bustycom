#!/usr/bin/env python3
"""Set every compiler source's mtime to one instant, and prove the tree agrees.

A gate measures a frozen binary against a checkout, and `harness.core.identity` decides
whether that binary belongs to that tree: a source newer than the binary means the build
covered something this measurement is not about. That answer is only as good as the
freeze, so the freeze has to name the same files the check reads. It did not: runners
spelled the set by hand as `-name '*.rs' -o -name 'Cargo.toml'`, which is blind to
`hashmap_runtime.c` and `std_runtime.c` -- two C sources compiled into the binary. A
runtime edit before a freeze left `stale: false` standing, and three landings in one
shift touched runtime C.

So the pattern lives in exactly one place. This walks `identity.source_paths` and touches
what it names; nothing here spells an extension.

    ./scripts/freeze_sources.py --at 2026-12-15T00:00:00Z

  `--at`      the instant every source takes (default: the epoch of `--from`, below)
  `--root`    the tree to freeze (default: this checkout)
  `--check`   freeze nothing, report what is newer than `--at` (exit 1 when anything is)
  `--json`    one object instead of a sentence

Exit 0 when nothing is newer than the instant afterwards, 1 when something is, 2 on bad
input. A freeze that cannot say whether the tree agrees is the case this file exists to
remove, so the check runs on the way out whether or not `--check` was asked for.
"""

import argparse
import json
import os
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import identity  # noqa: E402

# The binary a gate ships is frozen an hour before the sources so the provenance
# comparison has a direction; a runner passing `--at` explicitly overrides this.
DEFAULT_SOURCE_INSTANT = "2026-12-15T00:00:00Z"


def instant(text):
    """A UTC ISO-8601 second, as seconds since the epoch."""
    try:
        return time.mktime(time.strptime(text, "%Y-%m-%dT%H:%M:%SZ")) - time.timezone
    except ValueError:
        raise SystemExit(json.dumps({"error": "not an ISO-8601 UTC second: %s" % text}))


def stamp(seconds):
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(seconds))


def run(root, at, apply):
    paths = sorted(identity.source_paths(root))
    if apply:
        for path in paths:
            os.utime(path, (at, at))
    newer = [path for path in paths if os.path.getmtime(path) > at]
    return {
        "root": os.path.abspath(root),
        "at": stamp(at),
        "touched": len(paths) if apply else 0,
        "sources": len(paths),
        "newer": [os.path.relpath(path, root) for path in newer],
    }


def main(argv):
    parser = argparse.ArgumentParser(add_help=True)
    parser.add_argument("--root", default=ROOT)
    parser.add_argument("--at", default=DEFAULT_SOURCE_INSTANT)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)

    at = instant(args.at)
    record = run(args.root, at, apply=not args.check)
    ok = not record["newer"]

    if args.json:
        print(json.dumps(dict(record, ok=ok), indent=2))
    elif ok and args.check:
        print("checked %d sources: nothing newer than %s"
              % (record["sources"], record["at"]))
    elif ok:
        print("froze %d sources at %s; nothing newer"
              % (record["touched"], record["at"]))
    else:
        print("%d of %d sources are newer than %s:"
              % (len(record["newer"]), record["sources"], record["at"]))
        for path in record["newer"]:
            print("  " + path)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
