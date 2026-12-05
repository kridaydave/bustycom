#!/usr/bin/env python3
"""What a fixed-size stderr capture does to a `-Ztime-passes` table.

The 500k tier's table is ~20 MB because a multi-threaded lowering prints one
`drop_ast` row per module, and the memory job's 4 MB head capture is two orders
of magnitude short. This reads a table that a run kept whole, parses it once as
the whole file and once cut to a capture size, and prints what each sees. It is
the control for the defect (`codegen_rows_in_table: 0`) and for the fix (the
whole table as its own artifact).

  capture_cut.py --table RUNS/.../stderr_full_rep1.txt --cut 4000000 --out OUT
"""

import argparse
import hashlib
import json
import os
import sys


def parse(text):
    rows, codegen = 0, 0
    for line in text.splitlines():
        if not line.startswith("time: "):
            continue
        rows += 1
        if '"pass":"codegen_crate"' in line or '"pass":"codegen_to_LLVM_IR"' in line:
            codegen += 1
    return {"rows": rows, "codegen_rows": codegen}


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
        "whole": whole,
        "captured": cut,
        "defect_visible": whole["codegen_rows"] > 0 and cut["codegen_rows"] == 0,
        "run_id": args.run_id,
        "table": os.path.basename(args.table),
    }
    text = json.dumps(out, indent=1)
    if args.out:
        os.makedirs(os.path.dirname(args.out) or ".", exist_ok=True)
        with open(args.out, "w") as f:
            f.write(text + "\n")
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
