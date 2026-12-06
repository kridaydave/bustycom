#!/usr/bin/env python3
"""Record every rustc invocation cargo makes, then run it untouched.

Cargo calls this as `rustc_recorder.py /path/to/rustc <args...>` for every unit.
The argv is appended to `$ARGV_OUT` as one JSON array per line and the real rustc
is exec'd with the same argv, so the build is exactly the build cargo planned: no
flag is added, removed or reordered. `compat_inventory.py` reads that log to learn
each unit's crate name, edition, crate types and features, and where its dep-info
file went.

Appending is one small `write` to an O_APPEND file, which cargo's parallel units
can interleave without losing a line.
"""

import json
import os
import sys

argv = sys.argv[1:]
if not argv:
    sys.exit("rustc_recorder: cargo passed no rustc to wrap")
log = os.environ.get("ARGV_OUT")
if log:
    line = (json.dumps(argv) + "\n").encode()
    fd = os.open(log, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o644)
    try:
        os.write(fd, line)
    finally:
        os.close(fd)
os.execv(argv[0], argv)
