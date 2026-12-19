#!/usr/bin/env python3
"""Fail on a hand-written Rust expression inside a diagnostic message.

BUST-227: a refusal read `a by-value method receiver on a place that is not a
local (`w.n.take()`)`. No program contained `w.n.take()`; it was written by hand
in the message. A message that names an expression the user did not write is
worse than a vague one, because the reader checks their code against a sentence
that describes a different program.

A backticked fragment in a diagnostic literal should hold a placeholder
(`{}`/`{name}`) filled from the program, a type or syntax form naming a
construct (`Box<[T]>`, `#[repr(transparent)]`, `fn main()`), or a suggestion
(`write the type: ...`). This check rejects five expression shapes:

  member-call   `w.n.take()`, `f().take()`, `.rev()`   any call reached through a dot
  field         `s.name`, `self.it`                    any field or path access with a dot
  assign        `s.name = s.other`, `x -= 1`           any assignment
  index         `a[1..3]`, `V[0]`, `make(1)[0]`        any index
  deref         `*w`, `*Box::new(1)`                   any dereference but a type pointer

The rules do not depend on the receiver's shape or spacing: a call reached
through a dot (`w.n.take()`, `f().take()`, `Box::new(1).take()`, `W.take()`,
`.take()`, `w . n . take ( )`), a field access (`s.name`), an assignment of
any operator (`x = Some(1)`, `x -= 1`), an index on any base (`V[0]`,
`make(1)[0]`), and a dereference of anything but a type pointer
(`*Box::new(1)`) are all read the same way. The fragments the tree legitimately
carries — a named method (`.rev()`), a type or syntax form (`&mut [T]`,
`Variant = value`), a suggested spelling — are in `ALLOW`, each with the reason
it is not a quote of a program.

**This is a lexical check, not a proof.** A fragment that is a bare identifier,
a literal, or an expression no rule names is not judged; the guarantee is over
the expression shapes above, and a new shape belongs in `RULES` with a test.

What it reads: `refusal(`, `Diagnostic::error`/`.error`/`.not_built`/`.lint`/
`.warn`, `message:` fields, every `Err(...)` (so `Err("...".to_owned())` returns
and `Err(format!(...))` alike), `.refuse`, plus the `phrase =` header of every
refusal corpus case. Line and block comments are masked before scanning, so a
`refusal` written in prose is never read; IR strings and test fixtures are not
messages and are not read either.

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
    r"(?:\brefusal\b|\bDiagnostic::error\b|\B\.error\b|\B\.not_built\b|"
    r"\B\.lint_with_label\b|\B\.lint\b|\B\.warn\b|\bmessage:|\bErr\b|\B\.refuse\b)\s*"
)

# A backticked fragment that is a concrete expression rather than a placeholder,
# a type/syntax form, or a suggestion. Each rule is the smallest shape that
# cannot be anything but a hand-written expression.
RULES = [
    # `w.n.take()`, `f().take()`, `Box::new(1).take()`, `.rev()`, `w . n . take ( )`
    # — any call reached through a dot, whatever the receiver is or how it is spaced.
    ("member-call", re.compile(r"\.\s*[A-Za-z_]\w*\s*\(")),
    # `s.name`, `self.it` — any field or path access through a dot.
    ("field", re.compile(r"\b[A-Za-z_]\w*\s*\.\s*[A-Za-z_]\w*")),
    # `s.name = s.other`, `x = Some(1)`, `x -= 1` — an assignment of any kind.
    ("assign", re.compile(r"\b[A-Za-z_]\w*\s*(?:[-+*/%&|^]=|<<=|>>=|=(?!=))\s*\S")),
    # `a[1..3]`, `v[0]`, `V[0]`, `make(1)[0]` — an index into any base.
    ("index", re.compile(r"(?:[A-Za-z_]\w*|\]|\))\s*\[")),
    # `*w`, `*h.b`, `*Box::new(1)` — a dereference of anything but a type pointer.
    ("deref", re.compile(r"(?<![&\w*])\*\s*(?!const\b|mut\b)[A-Za-z_]")),
]

# The internal placeholders a `Ty` renders with when nothing tells it a name — the
# words a message must never print, because a reader checking their program against
# `{type parameter}` is looking at a token this compiler invented. `Ty::Param`,
# `Ty::ParamRef` and the unnamed struct/enum/tuple fallbacks are the producers.
#
# This half is lexical for a different reason from the five rules above: a
# placeholder usually arrives through `{}` (the *value* of a `Ty`), which no source
# scan can see. What it can see is a message that hard-codes one — and a refusal
# corpus case's `phrase =` header, which is where a new expected message is written
# down before the case runs. A message that reaches a user with a placeholder in it
# is a defect in the sentence, and the test for that class is in the driver
# (`crates/busty-driver/tests/generic_parameter_is_named.rs`), where the sentence is
# read off the compiler instead of off its source.
#
# Only the placeholders that carry a **space** are listed, and that is the rule's
# guarantee rather than a selection: `format!` takes an identifier as a named
# argument, so a brace group with a space in it can only be a literal this compiler
# prints. `{struct}`, `{tuple}` and `{vec}` are left out for exactly that reason —
# each is also a shape a message *could* fill from a named argument.
PLACEHOLDERS = ("{type parameter}", "{associated type}", "{const parameter}", "{function pointer}")

# Fragments that are a real program's text or a language form that a rule above
# would otherwise flag. A new entry must say why it is not a fabrication.
ALLOW = {
    # A method named, not a call site: the names below are the operations the
    # message is describing, and no program text is quoted.
    ".rev()": "names the method a `rev` on a field would call",
    "try_into().unwrap()": "names the pattern a slice-to-array conversion would be written as",
    "try_into().unwrap_or(..)": "names the pattern an integer conversion would be written as",
    "{}.iter()": "names the method a `for` loop over a sequence calls",
    # Rust syntax a message describes, not a program expression.
    "&mut [T]": "a type pointer and a slice type, not a dereference or an index",
    "Variant = value": "the shape of an explicit enum discriminant, not a program statement",
    "ref y =>": "the shape of a `ref` binding in a match arm",
    "type {} = …": "the shape of an associated type binding",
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


def string_end(src, j):
    """Index just past the string literal whose opening quote is at `j`."""
    j += 1
    while j < len(src) and src[j] != '"':
        if src[j] == "\\":
            j += 1
        j += 1
    return min(len(src), j + 1)


def paren_end(src, j):
    """Index of the `)` matching the `(` at `j`, or None when it never closes."""
    depth = 0
    while j < len(src):
        c = src[j]
        if c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return j
        elif c == '"':
            j = string_end(src, j) - 1
        j += 1
    return None


def body_span(src, i):
    """The (start, end) of the expression a carrier at `i` introduces.

    A carrier is a call (`refusal(`) or a struct field (`message:`). The body is
    the parenthesised call, or the one literal or `format!` value that follows.
    When neither is there — a carrier written in prose, or a bare identifier —
    the span is empty, so it can never sweep the rest of the file.
    """
    j = i
    while j < len(src) and src[j] in " \t\r\n":
        j += 1
    if j >= len(src):
        return j, j
    if src[j] == "(":
        close = paren_end(src, j)
        return j, close if close is not None else j
    for head in ("format!", "format_args!"):
        if src.startswith(head, j):
            k = src.find("(", j)
            if k != -1:
                close = paren_end(src, k)
                return j, close if close is not None else k
            return j, j
    if src[j] == '"':
        return j, string_end(src, j) - 1
    return j, j


def mask_comments(src):
    """`src` with line and block comments blanked, offsets and newlines kept."""
    out = list(src)
    i = 0
    while i < len(src):
        if src[i] == '"':
            i = string_end(src, i)
            continue
        if src.startswith("//", i):
            while i < len(src) and src[i] != "\n":
                out[i] = " "
                i += 1
            continue
        if src.startswith("/*", i):
            depth = 0
            while i < len(src):
                if src.startswith("/*", i):
                    depth += 1
                    out[i] = out[i + 1] = " "
                    i += 2
                    continue
                if src.startswith("*/", i):
                    depth -= 1
                    out[i] = out[i + 1] = " "
                    i += 2
                    if depth == 0:
                        break
                    continue
                if src[i] != "\n":
                    out[i] = " "
                i += 1
            continue
        i += 1
    return "".join(out)


def fragment_problem(fragment):
    """The rule a backticked fragment breaks, or None when it is clean."""
    if any(token in fragment for token in PLACEHOLDERS):
        return "placeholder"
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
    src = mask_comments(src)
    problems = []
    read = 0
    for match in CARRIERS.finditer(src):
        start, end = body_span(src, match.end())
        body = src[start:end + 1]
        first = src[:start].count("\n") + 1
        for offset, literal in string_literals(body):
            for fragment in re.findall(r"`([^`]+)`", literal):
                read += 1
                why = fragment_problem(fragment)
                if why:
                    where = first + body[:offset].count("\n")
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


def placeholder_mutation_caught():
    """Does the scan catch a message that hard-codes an internal placeholder?"""
    with tempfile.TemporaryDirectory() as work:
        crate = os.path.join(work, "compiler", "crates", "probe", "src")
        os.makedirs(crate)
        sample = (
            "fn refusal(_: &mut (), what: &str) { let _ = what; }\n"
            "fn probe(diags: &mut (), shown: &str) {\n"
            "    refusal(diags, &format!(\"a reference (`{shown}`) with no source\"));\n"
            "    refusal(diags, \"a reference (`&{type parameter}`) with no source\");\n"
            "}\n"
        )
        with open(os.path.join(crate, "lib.rs"), "w", encoding="utf-8") as f:
            f.write(sample)
        problems, _ = scan(work)
        return any(p["rule"] == "placeholder" for p in problems)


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
        caught = mutation_caught()
        held = placeholder_mutation_caught()
        mutation = caught and held
        if not caught:
            problems.append({"file": None, "line": None, "rule": "mutation",
                             "fragment": "a fabricated `w.n.take()` in a refusal literal was not caught"})
        if not held:
            problems.append({"file": None, "line": None, "rule": "mutation",
                             "fragment": "a refusal literal carrying `{type parameter}` was not caught"})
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
