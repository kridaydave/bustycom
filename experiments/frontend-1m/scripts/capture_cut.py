#!/usr/bin/env python3
"""What a fixed-size stderr capture does to a `-Ztime-passes` table.

The 500k tier's table is ~20 MB because a multi-threaded lowering prints one
`drop_ast` row per module, and the memory job's 4 MB head capture is two orders
of magnitude short. This reads a table that a run kept whole, parses it once as
the whole file and once cut to a capture size, and prints what each sees. It is
the control for the defect (`codegen_rows_in_table: 0`) and for the fix (the
whole table as its own artifact).

Two counts are reported, and each names the pattern set it counts, because one
name for two patterns is how D-13 read `2` where the map read `4`:

* `codegen_rows_in_table` — the map's set (the five codegen-phase pass names
  `experiments/frontend-1m/scripts/arms.py` counts). This is the field, spelled
  the same way, that `map.json` and the README carry per rung.
* `codegen_boundary_rows` — the two rows a codegen window is read from,
  `codegen_crate` and `codegen_to_LLVM_IR`.

  capture_cut.py --table RUNS/.../stderr_full_rep1.txt --cut 4000000 --out OUT
"""

import argparse
import hashlib
import json
import os
import sys

CODEGEN_ROWS_IN_TABLE = ("codegen_crate", "codegen_to_LLVM_IR", "LLVM_passes",
                         "finish_ongoing_codegen", "codegen_module")
BOUNDARY_ROWS = ("codegen_crate", "codegen_to_LLVM_IR")


def parse(text):
    counts = {}
    rows = 0
    for line in text.splitlines():
        if not line.startswith("time: "):
            continue
        rows += 1
        try:
            name = json.loads(line[6:]).get("pass")
        except (json.JSONDecodeError, AttributeError):
            name = None
        if not name:
            # A row this parser cannot read is still counted by the pattern it
            # carries, so a malformed line can hide a codegen row from neither
            # count nor both.
            name = next((n for n in CODEGEN_ROWS_IN_TABLE
                         if f'"pass":"{n}"' in line), None)
        if name is not None:
            counts[name] = counts.get(name, 0) + 1
    return {"rows": rows,
            "codegen_rows_in_table": sum(counts.get(n, 0) for n in CODEGEN_ROWS_IN_TABLE),
            "codegen_boundary_rows": sum(counts.get(n, 0) for n in BOUNDARY_ROWS)}


def main(argv=None):
    ap = argparse.ArgumentParser(prog="capture_cut", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--table", required=True, help="a whole `-Ztime-passes` stderr")
    ap.add_argument("--cut", type=int, default=4_000_000,
                    help="capture size in bytes (the plan's tier case says 4 MB)")
    ap.add_argument("--out", help="JSON to write")
    ap.add_argument("--run-id", help="the CI run the table came from")
    args = ap.parse_args(argv)
    data = open(args.table, "rb").read()
    whole = parse(data.decode("utf-8", "replace"))
    cut = parse(data[:args.cut].decode("utf-8", "replace"))
    out = {
        "table_bytes": len(data),
        "table_sha256": hashlib.sha256(data).hexdigest(),
        "capture_bytes": args.cut,
        "patterns": {"codegen_rows_in_table": list(CODEGEN_ROWS_IN_TABLE),
                     "codegen_boundary_rows": list(BOUNDARY_ROWS)},
        "whole": whole,
        "captured": cut,
        "defect_visible": (whole["codegen_rows_in_table"] > 0
                           and cut["codegen_rows_in_table"] == 0),
        "run_id": args.run_id,
        "table": os.path.basename(args.table),
    }
    text = json.dumps(out, indent=1)
    if args.out:
        os.makedirs(os.path.dirname(args.out) or ".", exist_ok=True)
        with open(args.out, "w") as f:
            f.write(text + "\n")
    print(text)
    # A table that parsed to no rows proves nothing about a capture: same rule as
    # the plan gates, an empty input is a failure and not a clean control.
    return 2 if whole["rows"] == 0 else 0


if __name__ == "__main__":
    sys.exit(main())
