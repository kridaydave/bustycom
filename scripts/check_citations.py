#!/usr/bin/env python3
"""Fail on a citation of a document that is neither here nor named as elsewhere.

Five files in this repository cited `plans/rustc-memory-speed-plan.md` and two
cited `reports/m5-flat-bundle.md` / `reports/s3-10x-programme.md`, and none of
those paths has ever existed here: the programme plan and the reports it rests
on live in the Busting Bro drive. A reader who follows the citation finds
nothing, and nothing failed, because the claim ledger checks numbers and has
never checked a path.

The rule is one rule over the whole file, with no exemption list: every `plans/`
or `reports/` path a tracked file cites either exists in the repository, or that
file names the drive somewhere (`~/.capy/drive/` or `Busting Bro drive`). A file
that cites an external document without ever saying where it is fails, which is
what each of the seven instances did.

  ./scripts/check_citations.py            # the whole tree at this head
  ./scripts/check_citations.py --root DIR # a directory of files, for a test

Exit 0 when every citation resolves, 2 when one does not. One JSON object on
stdout unless `--text`.
"""

import argparse
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

TEXT_SUFFIXES = (".md", ".py", ".rs", ".yml", ".yaml", ".toml", ".json", ".sh")
MARKERS = ("~/.capy/drive/", "Busting Bro", "crew drive")

# A `plans/` or `reports/` path as prose writes it. The lookbehind keeps an
# absolute path (`~/.capy/drive/.../reports/m6-k.md`) out of the match: it
# already says where the document is.
CITATION = re.compile(r"(?<![\w./~-])(plans|reports)/[\w./-]*\.(?:md|json)")


def tracked(root):
    """Every tracked text file under `root`, relative to it."""
    try:
        out = subprocess.run(["git", "-C", root, "ls-files", "-z"],
                             capture_output=True, text=True, check=True).stdout
        names = [n for n in out.split("\0") if n]
        if names:
            return names
    except (OSError, subprocess.CalledProcessError):
        pass
    names = []
    for base, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d not in (".git", "target", "__pycache__")]
        for name in files:
            names.append(os.path.relpath(os.path.join(base, name), root))
    return names


def scan(root, names=None):
    """Problem rows: (file, line, cited path, why)."""
    problems = []
    cited = 0
    for rel in names if names is not None else tracked(root):
        if not rel.endswith(TEXT_SUFFIXES):
            continue
        try:
            with open(os.path.join(root, rel), encoding="utf-8") as f:
                lines = f.read().splitlines()
        except (OSError, UnicodeDecodeError):
            continue
        named = any(marker in line for line in lines for marker in MARKERS)
        for number, line in enumerate(lines, 1):
            for match in CITATION.finditer(line):
                path = match.group(0)
                cited += 1
                if os.path.exists(os.path.join(root, path)):
                    continue
                if named:
                    continue
                problems.append({"file": rel, "line": number, "path": path,
                                 "why": "not in this repository, and the file never names "
                                        "where it is (expected `~/.capy/drive/`, "
                                        "`Busting Bro` or `crew drive`)"})
    return problems, cited


def main(argv=None):
    ap = argparse.ArgumentParser(prog="check_citations", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", default=ROOT)
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    problems, cited = scan(os.path.abspath(args.root))
    payload = {"ok": not problems, "citations": cited, "problems": problems}
    if args.text:
        for p in problems:
            print(f"{p['file']}:{p['line']}: cites `{p['path']}` — {p['why']}")
        print(f"{cited} citations, {len(problems)} unresolved")
    else:
        json.dump(payload, sys.stdout, indent=2)
        sys.stdout.write("\n")
    sys.exit(0 if payload["ok"] else 2)


if __name__ == "__main__":
    main()
