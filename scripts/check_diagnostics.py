#!/usr/bin/env python3
"""Fail on a refusal or error message that quotes a Rust expression nobody wrote.

BUST-227: a refusal read `a by-value method receiver on a place that is not a
local (`w.n.take()`)`. No program contained `w.n.take()`; it was written by hand
in the message. A message that names an expression the user did not write is
worse than a vague one, because the reader checks their code against a sentence
that describes a different program.

The rule is one rule: a backticked fragment inside a diagnostic message literal
may hold a placeholder (`{}`/`{name}`) filled from the program, a type or syntax
form naming a construct (`Box<[T]>`, `#[repr(transparent)]`, `fn main()`), or a
suggestion (`write the type: ...`). It may **not** hold a concrete expression —
a member call (`w.n.take()`), an assignment (`s.name = s.other`), an index
(`a[1..3]`) or a dereference (`*w`). Those are hand-written, and the honest form
is either the program's own text through a span or a plain description.

The scan reads every diagnostic position in the compiler sources (refusal calls,
`.error`/`.not_built`/`.lint`, `message:` fields, `Err(format!` in the parser and
lexer) and the `phrase =` header of every refusal corpus case. Doc comments,
IR strings and test fixtures are not read: they are not messages.

  ./scripts/check_diagnostics.py               # check the tree at this head
  ./scripts/check_diagnostics.py --text        # human reading
  ./scripts/check_diagnostics.py --mutate      # inject a fabricated expression, expect a failure
  ./scripts/check_diagnostics.py --root DIR    # a directory of sources, for a test

Exit 0 when every message is clean, 2 when one quotes a hand-written expression.
One JSON object on stdout unless `--text`.
"""

import argparse
import glob
import json
import os
import re
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# The positions a diagnostic message is written in. `refusal` is the typeck and
# resolve helper; `.error`/`.not_built`/`.lint` are the `Diags` sink; `message:`
# is the error struct (`PathError`, `Refusal`, `Diagnostic`); `Err(format!` is a
# parse or lex error that becomes a diagnostic one layer up.
CARRIERS = re.compile(
    r"(?:\brefusal|\bDiagnostic::error|\.error|\.not_built|"
    r"\.lint_with_label|\.lint|\.warn|\bmessage:|\bErr\s*\(\s*format!|\.refuse\()\s*"
)

# A backticked fragment that is a concrete expression rather than a placeholder,
# a type/syntax form, or a suggestion. Each rule is the smallest shape that
# cannot be anything but a hand-written expression.
RULES = [
    # `w.n.take()`, `self.it.count(` — a call through at least one member access.
    ("member-call", re.compile(r"\b[a-z_]\w*(?:\.[a-z_]\w*)+\(")),
    # `s.name = s.other`, `*w = v` — an assignment to a lowercase identifier.
    ("assign", re.compile(r"\b[a-z_]\w*(?:\.[a-z_]\w*)*\s*=\s*[a-z0-9\"']")),
    # `a[1..3]`, `v[0]`, `a[i]` — an index into a lowercase identifier.
    ("index", re.compile(r"\b[a-z_]\w*\[\s*(?:[0-9]|[a-z_]\w*\s*[.\]\-])")),
    # `*w`, `*h.b`, `*make()` — a dereference of a lowercase identifier. `*const`
    # and `*mut` are type pointers, not dereferences.
    ("deref", re.compile(r"(?<![&\w*])\*(?!const\b|mut\b)[a-z_]\w*")),
]

# Fragments that are a real program's text or a language form that a rule above
# would otherwise flag. A new entry must say why it is not a fabrication.
ALLOW = {
    # A type pointer, not a dereference: the lookahead already excludes these,
    # but the entry documents the exemption for a reader.
    "&mut [T]",
}


def string_literals(text):
    """Every double-quoted literal in `text`, as (index, value)."""
    out = []
    i = 0
    while i < len(text):
        if text[i] == '"':
            j = i + 1
            value = []
            while j < len(text) and text[j] != '"':
                if text[j] == "\\" and j + 1 < len(text):
                    value.append(text[j + 1])
                    j += 2
                    continue
                value.append(text[j])
                j += 1
            out.append((i, "".join(value)))
            i = j + 1
            continue
        i += 1
    return out


def call_end(src, i):
    """Index of the `)` closing the call whose `(` is at or after `i`."""
    while i < len(src) and src[i] not in "(\n":
        i += 1
    if i >= len(src) or src[i] != "(":
        return min(len(src), i + 400)
    depth = 0
    while i < len(src):
        c = src[i]
        if c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return i
        elif c == '"':
            i += 1
            while i < len(src) and src[i] != '"':
                if src[i] == "\\":
                    i += 1
                i += 1
        i += 1
    return min(len(src), i + 400)


def fragment_problem(fragment):
    """The rule a backticked fragment breaks, or None when it is clean."""
    if fragment in ALLOW:
        return None
    # A command-line flag (`--emit=obj -o ...`) is not Rust source.
    if fragment.lstrip().startswith("-"):
        return None
    # A placeholder is filled from the program; drop it before looking for a
    # hand-written expression in what is left.
    literal = re.sub(r"\{[^{}]*\}", "", fragment)
    for name, rule in RULES:
        if rule.search(literal):
            return name
    return None


def scan_source(rel, src):
    """Problem rows and how many code fragments this file's messages held."""
    problems = []
    read = 0
    for match in CARRIERS.finditer(src):
        end = call_end(src, match.end())
        body = src[match.start():end]
        line = src[:match.start()].count("\n") + 1
        for offset, literal in string_literals(body):
            for fragment in re.findall(r"`([^`]+)`", literal):
                read += 1
                why = fragment_problem(fragment)
                if why:
                    where = line + src[match.start():match.start() + offset].count("\n")
                    problems.append({"file": rel, "line": where, "rule": why,
                                     "fragment": fragment})
    return problems, read


def source_files(root):
    pattern = os.path.join(root, "compiler", "crates", "*", "src", "**", "*.rs")
    return sorted(glob.glob(pattern, recursive=True))


def phrase_cases(root):
    pattern = os.path.join(root, "conformance", "corpus", "**", "*.rs")
    return sorted(glob.glob(pattern, recursive=True))


def scan(root):
    problems = []
    read = 0
    for path in source_files(root):
        rel = os.path.relpath(path, root)
        try:
            with open(path, encoding="utf-8") as f:
                src = f.read()
        except (OSError, UnicodeDecodeError):
            continue
        found, count = scan_source(rel, src)
        problems.extend(found)
        read += count
    for path in phrase_cases(root):
        rel = os.path.relpath(path, root)
        try:
            with open(path, encoding="utf-8") as f:
                text = f.read()
        except (OSError, UnicodeDecodeError):
            continue
        header = re.search(r'^// phrase = "(.*)"$', text, re.MULTILINE)
        if not header:
            continue
        number = text[:header.start()].count("\n") + 1
        for fragment in re.findall(r"`([^`]+)`", header.group(1)):
            read += 1
            why = fragment_problem(fragment)
            if why:
                problems.append({"file": rel, "line": number, "rule": why,
                                 "fragment": fragment})
    return problems, read


def mutation_caught():
    """Does the scan catch a fabricated expression in a message? True when it does."""
    with tempfile.TemporaryDirectory() as work:
        crate = os.path.join(work, "compiler", "crates", "probe", "src")
        os.makedirs(crate)
        sample = (
            "fn refusal(_: &mut (), _: u8, what: &str) { let _ = what; }\n"
            "fn probe(diags: &mut ()) {\n"
            "    refusal(diags, 0, \"a place that is not a local (`w.n.take()`)\");\n"
            "}\n"
        )
        with open(os.path.join(crate, "lib.rs"), "w", encoding="utf-8") as f:
            f.write(sample)
        problems, _ = scan(work)
        return any(p["fragment"] == "w.n.take()" for p in problems)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="check_diagnostics", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", default=ROOT)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--json", action="store_true", help="JSON is the default; accepted for symmetry")
    ap.add_argument("--mutate", action="store_true",
                    help="also inject a fabricated expression and require the scan to catch it")
    args = ap.parse_args(argv)

    problems, read = scan(os.path.abspath(args.root))
    if read == 0:
        problems = [{"file": None, "line": None, "rule": "none",
                     "fragment": "no message fragment was read at all, so nothing was checked"}]
    mutation = None
    if args.mutate:
        mutation = mutation_caught()
        if not mutation:
            problems.append({"file": None, "line": None, "rule": "mutation",
                             "fragment": "a fabricated `w.n.take()` in a refusal literal was not caught"})
    payload = {"ok": not problems, "fragments": read, "mutation": mutation, "problems": problems}
    if args.text:
        for p in problems:
            where = f"{p['file']}:{p['line']}: " if p["file"] else ""
            print(f"{where}[{p['rule']}] `{p['fragment']}`")
        print(f"{read} code fragments, {len(problems)} hand-written expressions")
    else:
        json.dump(payload, sys.stdout, indent=2)
        sys.stdout.write("\n")
    sys.exit(0 if payload["ok"] else 2)


if __name__ == "__main__":
    main()
