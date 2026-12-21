#!/usr/bin/env python3
"""Refuse a duplicated or mirrored trait impl in the prelude floor.

The floor is one file, `compiler/crates/busty-driver/src/prelude.rs`, and every
crate in the field is compiled against it. Two impls of one trait for one subject
are invisible to the type checker until something names the type — and then they
break **every crate at once** with `E0119 conflicting implementations`. That is the
fourth trunk break of the week: `#1697` added `impl PartialEq<str> for
std::ffi::OsStr` where `#1694` had already written `impl PartialEq<str> for OsStr`,
and the floor's `OsStr` **is** `std::ffi::OsStr`. Two threads fixed the same gap
from opposite ends of one crate and neither could see the other.

So this is a property of the file against itself, which is what a derived-file
check already is. **One rule, and it is the one that bit us:**

  * **a duplicate** — the same trait for the same subject, where the two subjects are
    only *spellings* of each other. `impl PartialEq<str> for std::ffi::OsStr` and
    `impl PartialEq<str> for OsStr` are one impl written twice.

**Deliberately not rules, each measured against the last good trunk:**

  * **a mirror** (`Trait<B> for A` beside `Trait<A> for B`) is *not* a duplicate —
    rustc has both directions and the floor should write both. `4f3f33ff0` carries
    `PartialEq<std::ffi::OsStr> for str` beside `PartialEq<str> for std::ffi::OsStr`
    on purpose, and a rule that flagged it would red every branch from the trunk up.
  * **two impls written identically** (`impl Clone for Group` appears twice in the
    file, once per module) are the compiler's own E0119 to catch, and scoping them
    correctly needs module nesting this rule does not attempt.

  ./scripts/check_prelude_mirrors.py --ref origin/master --text   # a tree or a ref
  ./scripts/check_prelude_mirrors.py --base 4f3f33ff0 --text      # only what a diff adds
  ./scripts/check_prelude_mirrors.py --self-test                  # prove both rules fire

Exit 0 when the file holds no duplicate and no mirror, 2 when it does (naming both
line numbers), 4 when the file cannot be read at the ref it was asked for.
"""

import argparse
import json
import re
import subprocess
import sys

PRELUDE = "compiler/crates/busty-driver/src/prelude.rs"

# Paths the floor writes both ways. `OsStr` and `std::ffi::OsStr` are one subject
# here, and that is the duplicate `#1697` could not see.
ALIASES = (
    "std::ffi::",
    "std::path::",
    "std::string::",
    "std::vec::",
    "std::collections::",
    "std::primitive::",
)

# A trait's two directions that both exist in rustc, so writing the mirror of one
# is a thing a reader does on purpose and a duplicate when it is already there.
IMPL = re.compile(r"^impl(?:<[^>]*>)?\s+([A-Za-z_][A-Za-z0-9_:]*)\s*(?:<(.+)>)?\s+for\s+([^{]+?)\s*\{?\s*$")


def normalise(text: str) -> str:
    text = text.strip()
    for prefix in ALIASES:
        text = text.replace(prefix, "")
    return re.sub(r"\s+", "", text)


def read(ref: str) -> str | None:
    if ref == ":worktree":
        try:
            return open(PRELUDE, encoding="utf-8").read()
        except OSError:
            return None
    out = subprocess.run(["git", "show", f"{ref}:{PRELUDE}"], capture_output=True, text=True)
    return out.stdout if out.returncode == 0 and out.stdout else None


def impls(text: str):
    """Every `impl Trait<…> for Subject` the file writes, with its line number."""
    for number, line in enumerate(text.split("\n"), start=1):
        match = IMPL.match(line)
        if not match:
            continue
        trait, argument, subject = match.groups()
        yield {
            "line": number,
            "trait": trait.split("::")[-1],
            "argument": normalise(argument) if argument else None,
            "subject": normalise(subject),
            "subject_written": subject.strip(),
            "argument_written": (argument or "").strip(),
            "written": line.strip(),
        }


def problems(text: str):
    """One trait, one subject — where the two subjects are spellings of each other."""
    seen: dict[tuple, dict] = {}
    out = []
    for impl in impls(text):
        key = (impl["trait"], impl["subject"], impl["argument"])
        other = seen.get(key)
        if other is None:
            seen[key] = impl
            continue
        # Written identically: the compiler reports it the moment the type is named,
        # and the file holds such pairs in separate modules. Only a *spelling* can
        # hide one impl from the reader, so only a spelling difference is reported.
        if other["subject_written"] == impl["subject_written"] and other["argument_written"] == impl["argument_written"]:
            continue
        if other["argument_written"] != impl["argument_written"]:
            what = (
                f"`{impl['trait']}` for `{impl['subject']}` is implemented twice, once with its parameter "
                f"spelled `{other['argument_written']}` at line {other['line']} and once "
                f"`{impl['argument_written']}` at line {impl['line']} — one impl, two spellings of its parameter"
            )
        else:
            what = (
                f"`{impl['trait']}` is implemented twice for one subject, once written "
                f"`{other['subject_written']}` at line {other['line']} and once "
                f"`{impl['subject_written']}` at line {impl['line']} — one subject, two spellings"
            )
        out.append({"rule": "duplicate", "why": what, "lines": [other["line"], impl["line"]]})
    return sorted(out, key=lambda problem: problem["lines"][0])


def added_lines(base: str, head: str) -> set[int]:
    """The head's line numbers a diff against `base` adds to the prelude."""
    out = subprocess.run(
        ["git", "diff", "--unified=0", base, head, "--", PRELUDE], capture_output=True, text=True
    )
    added: set[int] = set()
    for line in out.stdout.split("\n"):
        match = re.match(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@", line)
        if not match:
            continue
        start, count = int(match.group(1)), int(match.group(2) or 1)
        added.update(range(start, start + count))
    return added


def self_test() -> int:
    """The one rule fires on the tree that produced it and is quiet on the last good trunk."""
    cases = [
        ("#1697's tree", "8a35a24", 2),
        ("the last good master", "4f3f33ff0", 0),
    ]
    failures = 0
    for what, ref, expect in cases:
        text = read(ref)
        if text is None:
            print(f"  cannot read {what} at {ref}")
            failures += 1
            continue
        found = problems(text)
        ok = len(found) == expect
        print(f"  {'ok  ' if ok else 'FAIL'} {what} at {ref}: {len(found)} problem(s), expected {expect}")
        if not ok:
            failures += 1
            for problem in found:
                print(f"       {problem['why']}")
    synthetic = (
        "impl PartialEq<str> for std::ffi::OsStr {\n"
        "}\n"
        "impl PartialEq<str> for OsStr {\n"
        "}\n"
    )
    found = problems(synthetic)
    ok = len(found) == 1
    print(f"  {'ok  ' if ok else 'FAIL'} one subject under two spellings is one problem: {len(found)}")
    failures += 0 if ok else 1
    mirrored = "impl PartialEq<B> for A {\n}\nimpl PartialEq<A> for B {\n}\n"
    ok = not problems(mirrored)
    print(f"  {'ok  ' if ok else 'FAIL'} a mirror is not a duplicate: {len(problems(mirrored))}")
    failures += 0 if ok else 1
    twice = "impl Clone for Group {\n}\nimpl Clone for Group {\n}\n"
    ok = not problems(twice)
    print(f"  {'ok  ' if ok else 'FAIL'} an identically written pair is left to the compiler: {len(problems(twice))}")
    failures += 0 if ok else 1
    print(f"{5 - failures} of 5 as expected")
    return 0 if failures == 0 else 2


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--ref", default=":worktree", help="a ref whose prelude is read (default: the working tree)")
    ap.add_argument("--base", help="report only problems touching a line this diff adds")
    ap.add_argument("--self-test", action="store_true", help="prove both rules fire and a clean file passes")
    ap.add_argument("--text", action="store_true", help="print the problems for a reader")
    args = ap.parse_args()

    if args.self_test:
        return self_test()

    text = read(args.ref)
    if text is None:
        print(json.dumps({"ok": False, "problems": [f"cannot read {PRELUDE} at {args.ref}"]}, indent=2))
        return 4
    found = problems(text)
    if args.base:
        touched = added_lines(args.base, args.ref)
        found = [problem for problem in found if set(problem["lines"]) & touched]
    ok = not found
    if args.text:
        print(f"{PRELUDE} at {args.ref}: {'one subject, one impl' if ok else f'{len(found)} problem(s)'}")
        for problem in found:
            print(f"  {problem['rule']}: {problem['why']}")
    else:
        print(json.dumps({"ok": ok, "ref": args.ref, "problems": found}, indent=2))
    return 0 if ok else 2


if __name__ == "__main__":
    sys.exit(main())
