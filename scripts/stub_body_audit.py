#!/usr/bin/env python3
"""Every stub body in the spliced floor, and what answers a call to it.

A `loop {}` body is how this build declares a routine the backend owns: the text is
Rust the front end reads, and a call is lowered to an instruction, a syscall or a
refusal. That holds only where the pipeline knows the name. `classify()` (the
prelude's registrar) registers a def with an `Intrinsic` code, and codegen's
`intrinsic_call` lowers a registered name — its fallback refuses an unlowered leaf
with `BUSTY002` instead of emitting it. Every name it answers starts `__busty_` or
is looked up by the registrar, **for the type or module that owns it**.

A stub under any other name is an ordinary function: the body is emitted like any
other, so the program compiles, runs and spins forever. `File::flush` was exactly
that — the registrar registers `open`, `create`, `read`, `write` and `seek` for
`File` and never `flush`, so nothing refused the call and nothing answered it, and
it hung until a corpus case the tree did not have. The name alone does not settle
it: `Formatter::flush` is a registered `core::fmt` leaf, and a name-only rule would
have passed `File::flush` on `Formatter`'s row. So the owner is part of the key.

The rule, one row per stub body in the spliced text:

  1. the name starts `__busty_`, so `intrinsic_call` either lowers it or refuses it
     with `BUSTY002`;
  2. or the declared return type is `!`, where `loop {}` **is** the divergence the
     type promises (`core::hint::unreachable_unchecked` is the one);
  3. or the registrar has a row for `(owner, name)`, where the owner is the `impl`
     type or `mod` the body is written in.

Both sides of clause 3 are read out of the code: the rows from `classify()`'s
`item(…)` / `res.method(…)` lookups and its `routines` / `not_built` tables in the
driver, plus `Intrinsic::of` in the store for `core::fmt`; the owner from the
block's own `mod`/`impl` headers. Nothing is listed here, so the rule cannot drift
from the registration it guards.

The text comes from the sources rather than a copy: every `r#"…"#` block in
`prelude.rs` (the `FRAGMENTS` the splice writes) and in `pipeline.rs` (the `core`
and `alloc` floor blocks `splice_floor` assembles). A block no demand set splices is
scanned too, because a stub in dead text is a stub a reader will believe.

  ./scripts/stub_body_audit.py --text              # every stub, and which clause answers it
  ./scripts/stub_body_audit.py --list              # what the audit could not scope, and why
  ./scripts/stub_body_audit.py --check             # exit 1 on a stub body nothing answers
  ./scripts/stub_body_audit.py --check --text
"""

import argparse
import json
import re
import sys

PRELUDE = "compiler/crates/busty-driver/src/prelude.rs"
PIPELINE = "compiler/crates/busty-driver/src/pipeline.rs"
STORE = "compiler/crates/busty-store/src/lib.rs"

# A body that answers nothing: an empty loop, and the two macros that say so.
STUB_BODIES = ("loop{}", "todo!()", "unimplemented!()")

IDENT = r"[A-Za-z_][A-Za-z0-9_]*"


def blocks(source):
    """`(block name, line, text)` for every raw Rust string the splice can write.

    Two shapes, because the floor is two: `pipeline.rs` declares each block as
    `const NAME: &str = r#"…"#;`, and `prelude.rs` holds its fragments as rows of
    the one `FRAGMENTS` array (`("fs", r#"…"#)`). The line is the declaration's own,
    so a diagnostic points at the block a reader can find.
    """
    out = []
    for m in re.finditer(r'const\s+(%s)\s*:\s*&str\s*=\s*r#"(.*?)"#;' % IDENT, source, re.S):
        out.append((m.group(1), source[: m.start()].count("\n") + 1, m.group(2)))
    array = source.find("const FRAGMENTS")
    if array >= 0:
        end = source.find("\n];", array)
        region = source[array : end if end > 0 else len(source)]
        for m in re.finditer(r'r#"(.*?)"#', region, re.S):
            out.append(("FRAGMENTS", source[: array + m.start()].count("\n") + 1, m.group(1)))
    return out


def scopes(text):
    """`(start, end, owner)` for every `mod`/`impl` region of a block, by brace depth.

    The owner is the `mod`'s name or the `impl`'s own type — the last name before
    the `{` of the header, which is what a type is called in `impl<T> Trait for
    Type` and in `impl Type`. A region's owner is the innermost header around it,
    so a method inside `mod fs { impl Write for File { … } }` is owned by `File`.
    """
    out = []
    stack = []
    for depth, index in brace_indices(text):
        if text[index] == "{":
            line_start = text.rfind("\n", 0, index) + 1
            header = text[line_start:index]
            owner = header_owner(header)
            stack.append((owner, index))
            if owner:
                out.append([index, None, owner])
        elif text[index] == "}":
            if stack:
                owner, start = stack.pop()
                if owner:
                    for region in reversed(out):
                        if region[0] == start:
                            region[1] = index
                            break
    return [tuple(region) for region in out if region[1] is not None]


def brace_indices(text):
    """`(depth, index)` for every brace, so nesting can be read in one pass."""
    depth = 0
    for index, char in enumerate(text):
        if char == "{":
            yield depth, index
            depth += 1
        elif char == "}":
            depth -= 1
            yield depth, index


def header_owner(header):
    """The type or module a block header owns, or `None` for any other line."""
    header = header.strip()
    if not header:
        return None
    # A header is the whole line before the `{`; a continuation of a longer
    # expression (`_ => {`, `Some(cell) => {`) names no item.
    if re.match(r"(?:pub )?mod\s+(%s)$" % IDENT, header):
        return header.split()[-1]
    if header.startswith("impl"):
        rest = re.sub(r"^impl\s*(<[^>]*>)?\s*", "", header)
        rest = re.sub(r"\bwhere\b.*$", "", rest).strip()
        if " for " in rest:
            rest = rest.rsplit(" for ", 1)[1]
        rest = re.sub(r"<.*$", "", rest).strip()
        return rest.split("::")[-1] if rest else None
    return None


def owner_at(text, regions, offset):
    """The innermost owner covering `offset`, or `None` for a body outside one."""
    best = None
    for start, end, owner in regions:
        if start < offset < end and (best is None or start > best[0]):
            best = (start, owner)
    return best[1] if best else None


def signature_end(text, at):
    """Where a function's signature stops and its body starts, or `None`.

    A declaration without a body (`fn flush(&mut self) -> Result<()>;`) binds a name
    and nothing else: its `;` comes before any `{`, and it is not a stub.
    """
    brace = text.find("{", at)
    if brace < 0:
        return None
    semi = text.find(";", at)
    if 0 <= semi < brace:
        return None
    return brace


def body_end(text, brace):
    """The offset just past the `}` that closes the `{` at `brace`, by counting."""
    depth = 0
    for i in range(brace, len(text)):
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return i + 1
    return None


def stubs(text):
    """Every `fn` in `text` whose body is a stub: `(name, offset, diverges, owner)`.

    `offset` is where the signature starts, so a caller holding the block's own line
    can name the item's line. `diverges` is the `-> !` clause: the body is the
    divergence the signature promises rather than a missing answer.
    """
    out = []
    regions = scopes(text)
    for m in re.finditer(r"(?m)^[ \t]*(?:pub )?(?:unsafe )?fn\s+(%s)" % IDENT, text):
        brace = signature_end(text, m.end())
        if brace is None:
            continue
        end = body_end(text, brace)
        if end is None:
            continue
        body = re.sub(r"//[^\n]*", "", text[brace + 1 : end - 1])
        if "".join(body.split()) not in STUB_BODIES:
            continue
        diverges = text[m.start() : brace].rsplit("->", 1)[-1].strip() == "!"
        out.append((m.group(1), m.start(), diverges, owner_at(text, regions, m.start())))
    return out


def calls(source, name):
    """The argument text of every `name(…)` call, by paren matching."""
    out = []
    at = 0
    while True:
        start = source.find(name, at)
        if start < 0:
            return out
        at = start + len(name)
        depth = 0
        for i in range(at - 1, len(source)):
            if source[i] == "(":
                depth += 1
            elif source[i] == ")":
                depth -= 1
                if depth == 0:
                    out.append(source[start : i + 1])
                    break


def split_arguments(text):
    """The top-level arguments of one call, by comma at paren depth zero."""
    inner = text[text.find("(") + 1 : text.rfind(")")]
    out, depth, current = [], 0, ""
    for char in inner:
        if char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
        if char == "," and depth == 0:
            out.append(current.strip())
            current = ""
            continue
        current += char
    if current.strip():
        out.append(current.strip())
    return out


def tuple_bindings(source):
    """`(left names, right values)` for every `let (…) = (…)` in the source.

    The left side of a tuple binding may wrap a name (`let (Ok(fs), Ok(io)) = …`),
    so it is read by matching the parenthesis rather than by stopping at the first
    `)` — the pattern that would report `fs` as `Ok(fs)` and lose the module.
    """
    out = []
    at = 0
    while True:
        start = source.find("let (", at)
        if start < 0:
            return out
        at = start + 5
        depth = 0
        left_end = None
        for i in range(start + 4, len(source)):
            if source[i] == "(":
                depth += 1
            elif source[i] == ")":
                depth -= 1
                if depth == 0:
                    left_end = i
                    break
        if left_end is None:
            return out
        rest = source[left_end + 1 :]
        opened = rest.find("= (")
        if opened < 0 or rest[:opened].strip() not in ("=", ""):
            continue
        values_open = left_end + 1 + opened + 2
        depth = 0
        for i in range(values_open, len(source)):
            if source[i] == "(":
                depth += 1
            elif source[i] == ")":
                depth -= 1
                if depth == 0:
                    out.append((source[start + 5 : left_end], source[values_open + 1 : i]))
                    at = i
                    break


def variable_maps(prelude):
    """`(module_of, type_of)`: which module or type a registrar variable names.

    `classify()` registers a def by looking it up on a module (`item(fs, "write")`)
    or on a type (`res.method(file, "open")`), and both are local variables bound
    earlier in the same function. Reading those bindings is what makes the owner of
    a registered name available to the audit without a second list to keep in step.
    """
    module_of, type_of = {}, {}
    for name, target in re.findall(r'let\s+(%s)\s*=\s*spliced\("([^"]+)"\)' % IDENT, prelude):
        module_of[name] = target
    # `let (Ok(fs), Ok(io), str_mod, …) = (spliced("fs"), spliced("io"), …) else {`
    # — a tuple binding whose right side names the modules and whose left side may
    # wrap a name in `Ok(…)`, so the two sides are read as they are written rather
    # than by a pattern that would stop at the first inner parenthesis.
    for left, right in tuple_bindings(prelude):
        values = split_arguments("(" + right + ")")
        for var, value in zip([part.strip() for part in left.split(",")], values):
            found = re.search(r'spliced\("([^"]+)"\)', value)
            if found:
                var = re.sub(r"^.*\(", "", var).rstrip(")")
                module_of[var.strip()] = found.group(1)
    # A module reached through a binder: `match thread_mod { Some(module) => (item(Some(module), …`
    # and `cell_mod.map(|cell| item(Some(cell), …`. The binder is the module, and a
    # name it registers is a name of that module.
    for var, binder in re.findall(r"match\s+(%s)\s*\{\s*Some\((%s)\)" % (IDENT, IDENT), prelude):
        if var in module_of:
            module_of[binder] = module_of[var]
    # A module reached through a chain: `let sync_mod = spliced("sync").ok().flatten()
    # .map(|sync| item(Some(sync), …))`, and `let mem_mod = module(0, "core")
    # .and_then(|core| module(core, "mem"))` — the last module either expression names.
    for var, module in re.findall(r'let\s+(%s)\s*=\s*[^;\n]*spliced\("([^"]+)"\)[^;\n]*\.map\(\|' % IDENT, prelude):
        for binder in re.findall(r"\.map\(\|(%s)\|" % IDENT, prelude[prelude.find("let " + var) :][:400]):
            module_of[binder] = module
        module_of[var] = module
    for var, module in re.findall(r'let\s+(%s)\s*=\s*module\([^;\n]*module\([^,]+,\s*"([^"]+)"\)\)' % IDENT, prelude):
        module_of[var] = module
    for var, binder in re.findall(r"(%s)\.map\(\|(%s)\|" % (IDENT, IDENT), prelude):
        if var in module_of:
            module_of[binder] = module_of[var]
        elif var in type_of:
            type_of[binder] = type_of[var]
    # `let file = item(fs, "File", true)` binds a type to its own name.
    for var, owner, name in re.findall(r'let\s+(%s)\s*=\s*item\(\s*(?:Some\()?(%s)\)?\s*,\s*"([^"]+)"' % (IDENT, IDENT), prelude):
        if owner in module_of or owner in ("fs",) or True:
            type_of[var] = name
    return module_of, type_of


def registered_rows(prelude, store):
    """`(rows, unresolved)`: the `(owner, name)` pairs a call can be answered by.

    Rows come from the four shapes the registrar uses, and a row whose owner cannot
    be read from the source goes to `unresolved` instead of being guessed: a guard
    that reports its blind spot is worth more than one that quietly excuses it.
    """
    module_of, type_of = variable_maps(prelude)
    rows, unresolved = set(), []

    def owner_of(expression):
        expression = expression.strip()
        found = re.search(r"(?:Some\()?\s*(%s)\s*\)?$" % IDENT, expression)
        if not found:
            return None
        var = found.group(1)
        if var in type_of:
            return type_of[var]
        if var in module_of:
            return module_of[var]
        return None

    for call in calls(prelude, "item("):
        arguments = split_arguments(call)
        if len(arguments) < 2:
            continue
        owner = owner_of(arguments[0])
        names = re.findall(r'"([^"]+)"', arguments[1])
        if not names:
            continue
        if owner is None:
            unresolved.append((arguments[0], names[-1], "`item` on a module this audit cannot name"))
        else:
            rows.add((owner, names[-1]))

    for call in calls(prelude, "res.method("):
        arguments = split_arguments(call)
        if len(arguments) < 2:
            continue
        owner = owner_of(arguments[0])
        names = re.findall(r'"([^"]+)"', arguments[1])
        if not names:
            continue
        if owner is None:
            unresolved.append((arguments[0], names[-1], "`res.method` on a type this audit cannot name"))
        else:
            rows.add((owner, names[-1]))

    # The `routines` table: `(file, "open", Intrinsic::FileOpen)`, one row per
    # method of a type the prelude declares.
    for var, name in re.findall(r"\(\s*(%s)\s*,\s*\"([^\"]+)\"\s*,\s*Intrinsic::" % IDENT, prelude):
        if var in type_of:
            rows.add((type_of[var], name))
        else:
            unresolved.append((var, name, "a `routines` row on a type this audit cannot name"))

    # The `not_built` tables: `if duration != 0 { for (name, why) in [("checked_add", …)]`.
    # A row refuses the call at the call site, which is the other sound answer.
    for guard, table in re.findall(r"if\s+(%s)\s*!=\s*0\s*\{\s*for\s+\(name, why\)\s+in\s+\[(.*?)\n\s*\]" % IDENT, prelude, re.S):
        owner = type_of.get(guard) or module_of.get(guard)
        for name in re.findall(r'\("([^"]+)"', table):
            if owner is None:
                unresolved.append((guard, name, "a `not_built` row on an owner this audit cannot name"))
            else:
                rows.add((owner, name))

    # `core::fmt`'s leaves: `Intrinsic::of` maps a `Formatter` method's name, and
    # `shipped/fmt.rs` scopes it to `Formatter`'s own methods. The owner is the type
    # because that is what the registration is keyed on, and a same-named method of
    # another type is not answered by it — which is how `File::flush` survived.
    table = re.search(r"pub fn of\(method: &str\) -> Option<Intrinsic> \{(.*?)\n    \}", store, re.S)
    if table:
        for name in re.findall(r'"([^"]+)"\s*=>\s*Intrinsic::', table.group(1)):
            rows.add(("Formatter", name))
    else:
        unresolved.append(("Intrinsic::of", "*", "the `core::fmt` table is not where it was"))
    return rows, unresolved


def audit(prelude, store, pipeline):
    """One row per stub body: what it is, where it is, and which clause answers it."""
    rows, unresolved = registered_rows(prelude, store)
    unanswered_rows = [row for row in rows if row[0] is None]
    stubs_out = []
    for path, source in ((PRELUDE, prelude), (PIPELINE, pipeline)):
        for block, line, text in blocks(source):
            for name, offset, diverges, owner in stubs(text):
                if name.startswith("__busty_"):
                    answered = "the backend's own name: `intrinsic_call` lowers it or refuses `BUSTY002`"
                elif diverges:
                    answered = "`-> !`: the `loop {}` is the divergence the type promises"
                elif (owner, name) in rows:
                    answered = "registered for `%s`, so the call is `Callee::Intrinsic`" % owner
                else:
                    answered = None
                stubs_out.append(
                    {
                        "block": block,
                        "file": path,
                        "line": line + text[:offset].count("\n"),
                        "name": name,
                        "owner": owner,
                        "answered": answered,
                    }
                )
    stubs_out.sort(key=lambda row: (row["file"], row["line"]))
    return stubs_out, rows, unresolved


def blind_spots(prelude, store):
    """The two registrars this audit reads, and whether each one was found."""
    return [
        {"source": STORE + ": Intrinsic::of", "found": "pub fn of(method: &str) -> Option<Intrinsic>" in store},
        {"source": PRELUDE + ": classify()'s lookups", "found": "pub fn classify(" in prelude},
    ]


def report(unanswered, unresolved):
    """The failure, in the shape a reader can act on: item, place, and the fix."""
    names = {name for _, name, _ in unresolved}
    lines = []
    for row in unanswered:
        lines.append(
            "a stub body with nothing behind it: `%s` in `%s` at %s:%d"
            % (row["name"], row["owner"] or row["block"], row["file"], row["line"])
        )
        lines.append(
            "  its body is `loop {}` and no clause answers a call to it: the name does not start\n"
            "  `__busty_`, its return type is not `!`, and the registrar has no row for `%s::%s` —\n"
            "  so the call lowers to that symbol and a program that makes it hangs at run time."
            % (row["owner"] or "?", row["name"])
        )
        if row["name"] in names:
            lines.append(
                "  (a registrar row for `%s` exists but its owner could not be read; see `--list`.)"
                % row["name"]
            )
        lines.append(
            "  fix: give it a real body (rustc's own answer, where the work is already done here),\n"
            "  or name it `__busty_…` so `intrinsic_call` lowers it or refuses it with `BUSTY002`."
        )
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--prelude", default=PRELUDE)
    ap.add_argument("--pipeline", default=PIPELINE)
    ap.add_argument("--store", default=STORE)
    ap.add_argument("--text", action="store_true")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--list", action="store_true", help="print every stub, every registrar row, and every blind spot")
    ap.add_argument("--check", action="store_true", help="exit 1 on a stub body nothing answers")
    args = ap.parse_args(argv)

    with open(args.prelude, encoding="utf-8") as f:
        prelude = f.read()
    with open(args.pipeline, encoding="utf-8") as f:
        pipeline = f.read()
    with open(args.store, encoding="utf-8") as f:
        store = f.read()
    rows, registered, unresolved = audit(prelude, store, pipeline)
    unanswered = [row for row in rows if row["answered"] is None]
    spots = blind_spots(prelude, store)
    result = {
        "tool": "scripts/stub_body_audit.py",
        "stubs": len(rows),
        "unanswered": len(unanswered),
        "registered": len(registered),
        "unresolved": [{"owner": row[0], "name": row[1], "why": row[2]} for row in unresolved],
        "blind_spots": [spot["source"] for spot in spots if not spot["found"]],
        "rows": rows,
    }
    if args.text or args.list:
        print("%d stub bodies in the spliced floor; %d with nothing behind them" % (len(rows), len(unanswered)))
        for row in rows:
            mark = "ok   " if row["answered"] else "OPEN "
            print("%s%-26s %s:%d  %s" % (mark, row["name"], row["file"], row["line"], row["answered"] or "nothing"))
    if args.list:
        print("%d registrar rows; %d it could not place" % (len(registered), len(unresolved)))
        for owner, name, why in sorted(unresolved):
            print("unplaced %s::%s — %s" % (owner, name, why))
        for spot in spots:
            if not spot["found"]:
                print("could not read %s" % spot["source"])
    if args.json or (not args.text and not args.check):
        print(json.dumps(result, indent=None if args.json else 2, sort_keys=True))
    if args.check:
        missing = [spot["source"] for spot in spots if not spot["found"]]
        if missing:
            print("a registrar this audit reads is not where it was: %s" % ", ".join(missing), file=sys.stderr)
            print("the guard cannot answer for a name it cannot see, so it fails rather than passes", file=sys.stderr)
            return 1
        if unanswered:
            print(report(unanswered, unresolved), file=sys.stderr)
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
