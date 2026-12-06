#!/usr/bin/env python3
"""Fail on a citation of a document that is neither here nor named as elsewhere.

Nine citations across seven files pointed at documents in the Busting Bro
drive as if they were in this tree: five at the programme plan, one at the
budget report, one at the type-index report and two at the flat-bundle report
— `reports/s3-10x-programme.md`, `reports/i1-type-index.md` and
`reports/m5-flat-bundle.md` among them, all in the Busting Bro drive. A reader who follows
any of them finds nothing, and nothing failed, because the claim ledger checks
numbers and has never checked a path.

The rule is one rule over the whole tree, with no exemption list: every
`plans/` or `reports/` path a tracked file cites either exists in the
repository, or the drive is named within two lines of that citation
(`~/.capy/drive/`, `Busting Bro` or `crew drive` — the three ways the tree
writes it). Proximity is the point: a file that mentions the drive in one
paragraph and cites a ghost in another still fails, which a file-wide marker
would let through. All nine instances this repository carried cited an external
document with the drive named nowhere near it.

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
# How far from a citation the marker may sit: prose wraps at ~100 columns, so a
# paragraph's own marker lands within a couple of lines of its citation.
WINDOW = 2

# A `plans/` or `reports/` path as prose writes it. The lookbehind keeps an
# absolute path (`~/.capy/drive/.../reports/m6-k.md`) out of the match: it
# already says where the document is.
CITATION = re.compile(r"(?<![\w./~-])(plans|reports)/[\w./-]*\.(?:md|json)")


def tracked(root):
    """Every text file under `root` that a commit would carry.

    Tracked files **and** untracked-but-not-ignored ones. The first version read
    `git ls-files` alone, so a file with a ghost citation scanned clean until it
    was committed — which is exactly when it is too late to be useful, and it made
    this script report zero problems on a tree the `test_citations` gate had just
    found nine in. A new file is a candidate before it is tracked.
    """
    try:
        tracked = subprocess.run(["git", "-C", root, "ls-files", "-z"],
                                 capture_output=True, text=True, check=True).stdout
        untracked = subprocess.run(
            ["git", "-C", root, "ls-files", "-o", "--exclude-standard", "-z"],
            capture_output=True, text=True, check=True).stdout
        names = [n for n in (tracked + untracked).split("\0") if n]
        if names:
            return sorted(set(names))
    except (OSError, subprocess.CalledProcessError):
        pass
    names = []
    for base, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d not in (".git", "target", "__pycache__")]
        for name in files:
            names.append(os.path.relpath(os.path.join(base, name), root))
    return names


def names_drive_near(lines, number):
    """Does a drive marker sit within WINDOW lines of this 1-based line?"""
    low = max(1, number - WINDOW)
    high = min(len(lines), number + WINDOW)
    return any(marker in line for line in lines[low - 1:high] for marker in MARKERS)


def scan(root, names=None):
    """Problem rows: (file, line, cited path, why), and how many citations were read."""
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
        for number, line in enumerate(lines, 1):
            for match in CITATION.finditer(line):
                path = match.group(0)
                cited += 1
                if os.path.exists(os.path.join(root, path)):
                    continue
                if names_drive_near(lines, number):
                    continue
                problems.append({"file": rel, "line": number, "path": path,
                                 "why": "not in this repository, and no drive is named "
                                        "within %d lines (expected `~/.capy/drive/`, "
                                        "`Busting Bro` or `crew drive`)" % WINDOW})
    return problems, cited


def main(argv=None):
    ap = argparse.ArgumentParser(prog="check_citations", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", default=ROOT)
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    problems, cited = scan(os.path.abspath(args.root))
    if not cited and not problems:
        problems = [{"file": None, "line": None, "path": None,
                     "why": "no citation was read at all, so nothing was checked"}]
    payload = {"ok": not problems, "citations": cited, "problems": problems}
    if args.text:
        for p in problems:
            where = f"{p['file']}:{p['line']}: cites `{p['path']}` — " if p["file"] else ""
            print(f"{where}{p['why']}")
        print(f"{cited} citations, {len(problems)} unresolved")
    else:
        json.dump(payload, sys.stdout, indent=2)
        sys.stdout.write("\n")
    sys.exit(0 if payload["ok"] else 2)


if __name__ == "__main__":
    main()
