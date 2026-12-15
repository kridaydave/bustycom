#!/usr/bin/env python3
"""Every floor body that calls something another block provides, and whether the
demand rule splices that block when this one is spliced.

A floor body is Rust this build ships, and it is type-checked only when a crate
calls it — but the *demand* for the text it needs is decided before parsing, from
the crate's own words. `Cell::take` is `self.replace(T::default())`, so a crate
that writes `Cell` and `take` needs the scalar `Default` rows even though it never
writes `default`. Two green landings met there and made master red, and the fix
closed the demand set over the floor's own bodies.

Closing the set answers the class for the scalar rows. This lists the whole class:
for each body in each block, the names it calls, the block that declares each name,
and the `Floor` flag that gates that block. A row whose callee lives in a *gated*
block is an instance the closure has to cover; a row whose callee lives in an
always-spliced block is free.

  ./scripts/floor_body_demand_audit.py --text
  ./scripts/floor_body_demand_audit.py --json --check     # exit 1 on an uncovered edge

An edge is covered when the gated block it reaches is `scalar_rows` (the closure
covers it) or the callee's block is always spliced. Anything else is reported as
uncovered: no code path today splices that block because of this body.
"""

import argparse
import json
import re
import sys

PIPELINE = "compiler/crates/busty-driver/src/pipeline.rs"

# The block that needs the scalar rows when a spliced body names one of its keys.
SCALAR_BLOCK = "CORE_SCALAR_ROWS"

# Methods the *checker* answers for a builtin receiver, so a body that calls one
# does not reach a floor row at all: `self.as_str()` on a `String` is the text view,
# not `CORE_STR::as_str`. Every entry is verified against the typeck source by
# `--check`, so an entry that stops being a special case fails the run instead of
# quietly hiding an edge.
CHECKER_ANSWERED = ("as_str",)


def blocks(source):
    """`(name, body, gated_by)` for every floor text const, in file order.

    `gated_by` is the `Floor` field that splices it, read out of `Floor::blocks` —
    the one place the splice order lives — or None for an always-spliced block. The
    walk tracks the `if self.<flag>` it sits under, so a block cannot be reported as
    unconditional by a parser that only reads the push line.
    """
    # The splice order lives in `Floor::blocks` where the demand closure landed, and
    # inline in `core_prelude` before that. Read whichever this tree has: the audit
    # has to run on master as it stands, not only on the tree that carries the fix.
    if "fn blocks(&self) -> Vec<&'static str> {" in source:
        start = source.index("fn blocks(&self) -> Vec<&'static str> {")
        end = source.index("\n    }", start)
    else:
        start = source.index("pub(crate) fn core_prelude(")
        end = source.index("\n}", source.index("text\n}", start))
    order = []
    gate = None
    else_gate = False
    for raw in source[start:end].split("\n"):
        line = raw.strip()
        m = re.match(r"if (?:self|wants)\.([a-z_.]+)", line)
        if m:
            gate = m.group(1)
            else_gate = False
            continue
        if line.startswith("} else {"):
            else_gate = True
            continue
        if line == "}" and gate is not None and "else" not in line:
            gate = None
            else_gate = False
            continue
        push = re.search(r"out\.push\((CORE_[A-Z_]+|ALLOC_[A-Z_]+|ALLOC_VEC_[A-Z_]+|crate::prelude::PROC_MACRO_CRATE)\)", line)
        if not push:
            push = re.search(
                r"push_without_comment_lines\(&mut text, (CORE_[A-Z_]+|ALLOC_[A-Z_]+|ALLOC_VEC_[A-Z_]+|crate::prelude::PROC_MACRO_CRATE)\)",
                line,
            )
        if push:
            block = push.group(1).split("::")[-1]
            order.append((block, (gate + (" (else)" if else_gate else "")) if gate else None))
    out = []
    for block, gated in order:
        m = re.search(r'const %s: &str = r#"(.*?)"#;' % re.escape(block), source, re.S)
        if m:
            out.append((block, m.group(1), gated))
    return out


def provided_by(source):
    """Which block declares each name, preferring a gated one over an unconditional.

    A name can appear in several blocks (every divider block echoes its neighbours'
    doc text); the interesting answer is the block that would *not* be there.
    """
    blocks_ = blocks(source)
    owners = {}
    for name, text, gated in blocks_:
        for decl in declared(text):
            owners.setdefault(decl, []).append((name, gated))
    # A name declared by more than one block is ambiguous by text alone (`new`,
    # `write_str`, `as_str` all live in several), and an edge is only a claim when
    # the text can say which block provides it. Ambiguous names are dropped rather
    # than guessed: this audit under-reports, never over-reports.
    out = {}
    for decl, rows in owners.items():
        if len(rows) > 1:
            continue
        out[decl] = rows[0]
    return out


def fn_bodies(text):
    """`(fn name, body)` for every `fn` in a block, by brace matching."""
    out = []
    for m in re.finditer(r"\bfn\s+([a-z_][A-Za-z0-9_]*)\s*(?:<[^>]*>)?\s*\(", text):
        name = m.group(1)
        open_brace = text.find("{", m.end())
        if open_brace < 0:
            continue
        depth = 0
        for i in range(open_brace, len(text)):
            if text[i] == "{":
                depth += 1
            elif text[i] == "}":
                depth -= 1
                if depth == 0:
                    out.append((name, text[open_brace:i + 1]))
                    break
    return out


def declared(text):
    """Every name a block provides: `pub fn`, `fn`, and the trait of an `impl`."""
    names = set()
    for m in re.finditer(r"\b(?:pub\s+)?fn\s+([a-z_][A-Za-z0-9_]*)", text):
        names.add(m.group(1))
    for m in re.finditer(r"^\s*impl(?:<[^>]*>)?\s+([A-Za-z_][A-Za-z0-9_:]*)", text, re.M):
        names.add(m.group(1).split("::")[-1])
    for m in re.finditer(r"\b(?:pub\s+)?(?:struct|enum|trait|type)\s+([A-Za-z_][A-Za-z0-9_]*)", text):
        names.add(m.group(1))
    return names


def calls(body):
    """The names a body calls, by call shape: `.name(`, `name(`, `Type::name(`."""
    names = set()
    for m in re.finditer(r"\.([a-z_][A-Za-z0-9_]*)\s*\(", body):
        names.add(m.group(1))
    for m in re.finditer(r"(?<![.\w])([a-z_][A-Za-z0-9_]*)\s*\(", body):
        names.add(m.group(1))
    for m in re.finditer(r"([A-Z][A-Za-z0-9_]*)::([a-z_][A-Za-z0-9_]*)", body):
        names.add(m.group(1))
        names.add(m.group(2))
    return names


def audit(source):
    blocks_ = blocks(source)
    blocks_by_name = {name: text for name, text, _ in blocks_}
    owners = provided_by(source)
    rows = []
    seen = set()
    for name, text, gated in blocks_:
        if gated is not None and gated != "scalar_rows":
            continue  # the block itself is optional; its bodies only exist when spliced with it
        for fn, body in fn_bodies(text):
            for callee in sorted(calls(body)):
                owner = owners.get(callee)
                if not owner or owner[0] == name:
                    continue
                other, other_gated = owner
                key = (name, fn, callee, other)
                if key in seen:
                    continue
                seen.add(key)
                # A path call names its receiver: `String::from(..)` inside
                # `impl Clone for MaybeUninit<T>` is `String`'s constructor, not
                # `CORE_PTR`'s `NonNull::from`. Attribute a `Type::name` call only when
                # the type is one the providing block declares — or a type parameter,
                # which is how a body reaches a row through its own generic.
                typed = set(re.findall(r"([A-Za-z_][A-Za-z0-9_]*)::" + re.escape(callee), body))
                if other_gated is not None and typed:
                    declared_here = declared(blocks_by_name[other])
                    type_arg = any(len(t) == 1 and t.isupper() for t in typed)
                    if not (typed & declared_here) and not (type_arg and other == SCALAR_BLOCK):
                        continue
                covered = other_gated is None or other == SCALAR_BLOCK or callee in CHECKER_ANSWERED
                rows.append(
                    {
                        "block": name,
                        "gated_by": gated,
                        "fn": fn,
                        "calls": callee,
                        "provided_by": other,
                        "provided_gated_by": other_gated,
                        "covered": covered,
                    }
                )
    return rows


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--pipeline", default=PIPELINE)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--check", action="store_true", help="exit 1 when an edge is not covered by the demand rule")
    args = ap.parse_args(argv)

    with open(args.pipeline, encoding="utf-8") as f:
        source = f.read()
    rows = audit(source)
    uncovered = [r for r in rows if not r["covered"]]
    result = {
        "tool": "scripts/floor_body_demand_audit.py",
        "edges": len(rows),
        "uncovered": len(uncovered),
        "blocks": len(blocks(source)),
        "rows": rows,
    }
    if args.text:
        print(f"{len(rows)} floor-body calls into another block; {len(uncovered)} uncovered")
        for r in rows:
            mark = "ok   " if r["covered"] else "OPEN "
            print(f"{mark}{r['block']}.{r['fn']} -> {r['calls']} ({r['provided_by']}, gated by {r['provided_gated_by']})")
    if not args.text or args.json:
        print(json.dumps(result, indent=None if args.json else 2, sort_keys=True))
    if args.check:
        with open("compiler/crates/busty-typeck/src/lib.rs", encoding="utf-8") as f:
            typeck = f.read()
        stale = [name for name in CHECKER_ANSWERED if ('"%s"' % name) not in typeck]
        if stale:
            print("a checker-answered name is not in the typeck source: %s" % ", ".join(stale), file=sys.stderr)
            return 1
        if uncovered:
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
