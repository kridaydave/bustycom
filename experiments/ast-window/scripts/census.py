#!/usr/bin/env python3
"""Count a fixture's identifier texts and bytes, so a lever has its denominator.

This is a count over the source text, never a runtime reading: the interner and
source-text levers are regressed against it, and it is recorded in the artifact
with the tree it was taken from.

  census.py --fixture ~/f1m/trees/1000000 [--out census-1000000.json]

One JSON object on stdout; exit 2 when the directory holds no `.rs` file.
"""

import argparse
import hashlib
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def _gen_cell():
    spec = importlib.util.spec_from_file_location("ast_window_gen",
                                                  os.path.join(HERE, "gen_cell.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def census(root):
    files, lines, size = {}, 0, 0
    for dirpath, _dirnames, filenames in os.walk(root):
        for name in sorted(filenames):
            if not name.endswith(".rs"):
                continue
            path = os.path.join(dirpath, name)
            with open(path) as f:
                text = f.read()
            files["./" + os.path.relpath(path, root).replace(os.sep, "/")] = text
            lines += text.count("\n")
            size += len(text.encode())
    if not files:
        raise SystemExit(f"busty: {root} holds no .rs file")
    mod = _gen_cell()
    digest = hashlib.sha256()
    for path, text in sorted(files.items()):
        digest.update(("%s  %s\n" % (hashlib.sha256(text.encode()).hexdigest(), path)).encode())
    return {"dir": os.path.abspath(root), "files": len(files), "lines": lines,
            "source_bytes": size, "tree_digest": digest.hexdigest(),
            "symbols": mod.census(files)}


def main(argv=None):
    ap = argparse.ArgumentParser(prog="census", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fixture", required=True)
    ap.add_argument("--out")
    args = ap.parse_args(argv)
    try:
        out = census(args.fixture)
    except SystemExit as exc:
        if isinstance(exc.code, str):
            print(json.dumps({"error": exc.code}))
            sys.exit(2)
        raise
    if args.out:
        with open(args.out, "w") as f:
            json.dump(out, f, indent=1)
            f.write("\n")
    print(json.dumps({k: v for k, v in out.items() if k != "symbols"}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
