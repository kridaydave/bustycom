#!/usr/bin/env python3
"""Why a lane failed, in the lane's own words.

`gate_lanes.sh` reaps three lanes and prints *which* one exited non-zero. That is the
lane and nothing else: the failing test's name lives in `lane-compiler.log`'s
`failures:` block, the condition in the `panicked at` line beside it, and the row a
`--gate` refused lives in the shard records or the union record. A job that prints only
an exit code sends the reader back to a reproduction, and that cost an hour twice in
one night — #1381's `compiler 101` was diagnosed only after a 47-second build gave the
real cause away by another route, and #1361's was never read from the log at all.

So this prints the sentence, capped, for the lane the summary already named:

  ./scripts/lane_failure.py compiler        # the target, the test and its assertion
  ./scripts/lane_failure.py harness         # the python failure lines
  ./scripts/lane_failure.py conformance     # the rows the gate refused, or its own reason

Exit 0 when it printed something, 1 when the lane's log and records left nothing to
read — which is itself a fact worth printing, because an empty log is what a lane that
died before it wrote anything looks like (TBE-381).
"""

import argparse
import json
import os
import re
import sys

CAP = 12

TARGET = re.compile(r"^\s*Running\s+(.+?)\s*$")
FAILURES = re.compile(r"^failures:\s*$")
PANIC = re.compile(r"panicked at\s+(.+?):\s*$")
RESULT = re.compile(r"^test result:\s*(FAILED|failed)")
COMPILE_ERROR = re.compile(r"^error(\[E\d+\])?:")
PY_FAIL = re.compile(r"^(FAIL|ERROR):\s+(.+?)\s*$")
PY_ASSERT = re.compile(r"^(AssertionError|\w+Error):\s*(.*)$")


def compiler_failures(text):
    """The `Running <target>` line, then the names and assertions of what failed."""
    found = []
    target = None
    in_failures = False
    lines = text.splitlines()
    for at, line in enumerate(lines):
        match = TARGET.match(line)
        if match:
            target = match.group(1)
            in_failures = False
            continue
        if FAILURES.match(line):
            in_failures = True
            if target:
                found.append("in %s" % target)
            continue
        if in_failures:
            if not line.strip():
                continue
            if not line.startswith((" ", "\t")):
                in_failures = False
            else:
                name = line.strip()
                if name and not name.startswith("----"):
                    found.append("  %s" % name)
                continue
        match = PANIC.search(line)
        if match:
            found.append("panicked at %s" % match.group(1))
            for after in lines[at + 1 : at + 3]:
                if after.strip():
                    found.append("  %s" % after.strip()[:200])
                    break
            continue
        if COMPILE_ERROR.match(line):
            found.append(line.strip()[:200])
        elif RESULT.match(line):
            found.append(line.strip())
    return found


def harness_failures(text):
    """The python failure lines, and a rust panic if one reached the harness lane."""
    found = []
    for line in text.splitlines():
        stripped = line.strip()
        match = PY_FAIL.match(stripped)
        if match:
            found.append("%s: %s" % (match.group(1), match.group(2)[:180]))
            continue
        match = PY_ASSERT.match(stripped)
        if match and stripped.startswith(match.group(1)):
            found.append("  %s: %s" % (match.group(1), match.group(2)[:180]))
            continue
        if PANIC.search(stripped):
            found.append(stripped[:200])
        elif '"ok": false' in stripped:
            found.append(stripped[:200])
    return found


def _reasons(record):
    """Every sentence a gate record carries about why it refused."""
    out = []
    if isinstance(record, dict):
        for key in ("problems", "reasons", "detail"):
            value = record.get(key)
            if isinstance(value, list):
                out.extend(str(item) for item in value if str(item).strip())
            elif isinstance(value, str) and value.strip():
                out.append(value.strip())
        gate = record.get("gate")
        if isinstance(gate, dict):
            out.extend(_reasons(gate))
    elif isinstance(record, list):
        for item in record:
            out.extend(_reasons(item))
    return out


def _refused_cases(record):
    """The cases a record measured and did not pass, with the row's own verdict."""
    out = []
    if not isinstance(record, dict):
        return out
    for case in record.get("cases") or []:
        if not isinstance(case, dict):
            continue
        kind = case.get("kind")
        verdict = case.get("verdict")
        if verdict in (None, "passed"):
            continue
        if kind == "pass" or (kind == "refused" and verdict == "passed"):
            out.append("%s: %s (%s)" % (case.get("case", "?"), verdict, kind))
    return out


def conformance_failures(directory):
    """The union record's own reasons first, then the shards' failing rows."""
    found = []
    union = os.path.join(directory, "conformance-run.json")
    if os.path.exists(union):
        try:
            with open(union, encoding="utf-8") as handle:
                found.extend(_reasons(json.load(handle)))
        except (OSError, ValueError):
            pass
    for name in sorted(os.listdir(directory)):
        if not (name.startswith("conformance-shard-") and name.endswith(".json")):
            continue
        try:
            with open(os.path.join(directory, name), encoding="utf-8") as handle:
                record = json.load(handle)
        except (OSError, ValueError):
            continue
        found.extend(_refused_cases(record))
    if not found:
        for name in sorted(os.listdir(directory)):
            if not (name.startswith("conformance-shard-") and name.endswith(".log")):
                continue
            try:
                with open(os.path.join(directory, name), encoding="utf-8", errors="replace") as handle:
                    for line in handle:
                        if line.strip():
                            found.append(line.strip()[:200])
            except OSError:
                continue
    return found


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as handle:
            return handle.read()
    except OSError:
        return ""


def summarise(lane, directory):
    if lane == "compiler":
        return compiler_failures(read(os.path.join(directory, "lane-compiler.log")))
    if lane == "harness":
        return harness_failures(read(os.path.join(directory, "lane-harness.log")))
    if lane == "conformance":
        return conformance_failures(directory)
    raise SystemExit("unknown lane `%s`: expected compiler, harness or conformance" % lane)


def main(argv):
    parser = argparse.ArgumentParser(description="The sentence a failed lane's own log carries.")
    parser.add_argument("lane", choices=["compiler", "harness", "conformance"])
    parser.add_argument("--dir", default=".", help="where the lane wrote its log and records")
    parser.add_argument("--cap", type=int, default=CAP)
    options = parser.parse_args(argv)
    found = summarise(options.lane, options.dir)
    if not found:
        print("===== %s: the lane left nothing to read (no test name, no gate reason)" % options.lane)
        return 1
    seen = set()
    shown = 0
    for line in found:
        if line in seen:
            continue
        seen.add(line)
        print("===== %s: %s" % (options.lane, line))
        shown += 1
        if shown >= options.cap:
            print("===== %s: (%d more lines in the lane log)" % (options.lane, len(found) - shown))
            break
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
