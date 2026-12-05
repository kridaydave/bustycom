#!/usr/bin/env python3
"""Regenerate each cell and fail when its bytes are not the ones that were measured.

A measurement is only about the crate it was taken on. Every arms artifact
records each cell's tree digest and source size; this re-renders the cells and
compares, so a change to `gen_cell.py` that silently moved a cell's bytes cannot
ride along with old numbers. Exit 2 on any mismatch, naming the cell.

  verify_fixtures.py --arms experiments/ast-window/arms-100000-poopmachine.json \\
                     --arms experiments/ast-window/arms-250000-... --work DIR
"""

import argparse
import importlib.util
import json
import os
import shutil
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def _gen_cell():
    spec = importlib.util.spec_from_file_location("ast_window_gen",
                                                  os.path.join(HERE, "gen_cell.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def main(argv=None):
    ap = argparse.ArgumentParser(prog="verify_fixtures", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--arms", action="append", default=[], metavar="PATH")
    ap.add_argument("--work")
    args = ap.parse_args(argv)
    if not args.arms:
        print(json.dumps({"error": "no arms artifacts: nothing to verify"}))
        return 2
    mod = _gen_cell()
    work = args.work or tempfile.mkdtemp(prefix="ast-window-verify-")
    checked, bad = [], []
    for path in args.arms:
        with open(path) as f:
            art = json.load(f)
        rung = art["rung_lines"]
        for cell, row in sorted(art["cells"].items()):
            want = row["fixture"]
            out = os.path.join(work, "%d-%s" % (rung, cell))
            got = mod.generate(cell, rung, out)
            if got["digest"] != want["digest"] or got["source_bytes"] != want["source_bytes"]:
                bad.append({"rung": rung, "cell": cell,
                            "recorded": want["digest"], "rendered": got["digest"],
                            "recorded_bytes": want["source_bytes"],
                            "rendered_bytes": got["source_bytes"]})
            else:
                checked.append({"rung": rung, "cell": cell, "digest": got["digest"]})
    out = {"checked": len(checked), "mismatched": bad,
           "cells": sorted({c["cell"] for c in checked})}
    print(json.dumps(out))
    return 2 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
