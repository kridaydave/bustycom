#!/usr/bin/env python3
"""Count a shape's MIR bodies, blocks and statements per body, from a real dump.

`-Zunpretty=mir` prints every body after borrow checking. Two trees of the same
shape and statement count, one with 64 bodies and one with 128, differ by
exactly 64 bodies, so the difference of the two totals is one body's cost with
no modelling: the prelude and module `run` bodies cancel.

Every body in a generated crate is the same shape with different constants, so
"per body" is exact by construction and this file records the two totals it
came from.

  ./mir_count.py --shape loan --stmts 6 --out ~/mir/mir-counts.json

One JSON object on stdout (a list of one row per --shape/--stmts, all shapes at
once by default); exit 2 on a dump that did not parse.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GEN = os.path.join(HERE, "gen_shape.py")

SMALL, LARGE = 64, 128


def dump(rustc, tree, env):
    """(bodies, blocks, statements, bytes) of one crate's MIR dump."""
    p = subprocess.run([rustc, "--edition", "2021", "--crate-type", "lib",
                        "--crate-name", "mircount", "-Zunpretty=mir",
                        os.path.join(tree, "src", "lib.rs")],
                       capture_output=True, text=True, env=env)
    if p.returncode != 0:
        return None, p.stderr[-2000:]
    bodies = blocks = statements = 0
    for line in p.stdout.splitlines():
        if line.startswith("fn "):
            bodies += 1
        elif line.startswith("    bb") and line.rstrip().endswith("{"):
            blocks += 1
        elif line.startswith("        ") and line.rstrip().endswith(";"):
            statements += 1
    return {"bodies": bodies, "blocks": blocks, "statements": statements,
            "bytes": len(p.stdout.encode())}, None


def main(argv=None):
    ap = argparse.ArgumentParser(prog="mir_count", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--shape", action="append", choices=["loan", "noloan"])
    ap.add_argument("--body", action="append", choices=["lean", "heavy"])
    ap.add_argument("--stmts", action="append", type=int)
    ap.add_argument("--rustc", default=os.path.expanduser(
        "~/.rustup/toolchains/1.96.1-x86_64-unknown-linux-gnu/bin/rustc"))
    ap.add_argument("--out", help="write the rows here as well")
    args = ap.parse_args(argv)
    shapes = args.shape or ["loan", "noloan"]
    bodies = args.body or ["lean"]
    stmts_list = args.stmts or [6]
    env = dict(os.environ, RUSTC_BOOTSTRAP="1")
    work = tempfile.mkdtemp(prefix="mir-count-")
    rows = []
    try:
        for body in bodies:
          for shape in shapes:
              for m in stmts_list:
                  totals = {}
                  for n in (SMALL, LARGE):
                      tree = os.path.join(work, "%s-%s-%dx%d" % (body, shape, n, m))
                      gen = subprocess.run([sys.executable, GEN, "--shape", shape,
                                            "--body", body,
                                            "--items", str(n), "--stmts", str(m),
                                            "--out", tree],
                                           capture_output=True, text=True)
                      if gen.returncode != 0:
                          print(json.dumps({"error": "gen_shape failed: %s" % gen.stdout}))
                          return 2
                      got, err = dump(args.rustc, tree, env)
                      if got is None:
                          print(json.dumps({"error": "dump failed for %s: %s" % (tree, err)}))
                          return 2
                      totals[n] = got
                  per = {}
                  for key in ("bodies", "blocks", "statements", "bytes"):
                      per[key] = (totals[LARGE][key] - totals[SMALL][key]) / (LARGE - SMALL)
                  rows.append({"shape": shape, "body": body, "stmts": m,
                               "totals": {str(k): v for k, v in totals.items()},
                               "per_body": per,
                               "per_body_stmts_per_source": round(per["statements"] / m, 4)})
                  print("RESULT " + json.dumps(rows[-1]), flush=True)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    out = {"basis": "per body, from the difference of a %d-body and a %d-body dump "
                    "of the same shape and statement count" % (SMALL, LARGE),
           "rows": rows}
    if args.out:
        os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
        with open(args.out, "w") as f:
            json.dump(out, f, indent=1)
            f.write("\n")
    print(json.dumps(out, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
