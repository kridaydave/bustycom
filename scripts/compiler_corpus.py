#!/usr/bin/env python3
"""The corpus page's program table, rendered from the one row-per-program file.

`compiler/corpus/programs.tsv` is where a program's construct is written down — one
row per program, `merge=union`, so two branches that each add a program append their
own row and a merge keeps both. The table on the corpus page is that file rendered,
and the push job on master (the `derive` workflow (`.github/workflows/derive.yml`)) is the only thing
that renders it: a branch that adds a program writes the file and the row and leaves
the page alone.

WHY THE TABLE MOVED. The page used to hold the rows itself, which meant a branch that
added a program edited prose in the same file — and `.gitattributes` can merge a file
by `union` or as text, not per region. `merge=union` on the page kept two rows from
conflicting, but it would also have merged two branches' edits of the same *sentence*
into both sentences, silently, with nothing to catch it. The rows live in a file where
union is right and the prose lives in a file that merges as text.

  ./scripts/compiler_corpus.py --check          # the region is what the file renders (default)
  ./scripts/compiler_corpus.py --mutate         # ... and every published number has to be gated
  ./scripts/compiler_corpus.py --write --as-writer   # the writer: render it
  ./scripts/compiler_corpus.py --text           # for humans; JSON is the default

Exit 0 when it holds, 2 when it does not, 4 when the table or the page is missing.
"""

import argparse
import json
import os
import re
import sys

try:  # 3.11+
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - the CI image is 3.12
    tomllib = None

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CORPUS = os.path.join(ROOT, "compiler", "corpus")
TABLE = os.path.join(CORPUS, "programs.tsv")
PAGE = os.path.join(CORPUS, "README.md")
BIN = os.path.join(CORPUS, "src", "bin")
MANIFEST = os.path.join(CORPUS, "Cargo.toml")

BEGIN = "<!-- corpus:programs (rendered from compiler/corpus/programs.tsv by scripts/compiler_corpus.py) -->"
END = "<!-- /corpus:programs -->"


class NoSubject(Exception):
    """The table or the page this renders from is missing or empty: fail."""


def label(path, fallback):
    rel = os.path.relpath(path, ROOT)
    return fallback if rel == "." else (path if rel.startswith("..") else rel)


def rows(path=TABLE):
    """`(name, what it pins)` for every row of the table, in the order it states them."""
    what = label(path, "compiler/corpus/programs.tsv")
    try:
        with open(path, encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        raise NoSubject("%s cannot be read: %s" % (what, e))
    out = []
    for number, line in enumerate(text.splitlines(), start=1):
        line = line.rstrip()
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        name, _, pins = line.partition("\t")
        if not name.strip() or not pins.strip():
            raise NoSubject("%s:%d is not `name<TAB>the construct it pins`: %r" % (what, number, line))
        out.append((name.strip(), pins.strip()))
    if not out:
        raise NoSubject("%s holds no row: a table of nothing is not a table" % what)
    return out


def programs(path=BIN):
    """The corpus's programs, the way the corpus test counts them."""
    try:
        names = os.listdir(path)
    except OSError as e:
        raise NoSubject("%s cannot be read: %s" % (label(path, "compiler/corpus/src/bin"), e))
    out = []
    for name in names:
        full = os.path.join(path, name)
        if name.endswith(".rs"):
            out.append(name[:-3])
        elif os.path.isfile(os.path.join(full, "main.rs")):
            out.append(name)
    return sorted(out)


def render(table=None):
    """The block, character for character, from the table alone."""
    table = rows() if table is None else table
    lines = ["| program | the construct it pins |", "|---|---|"]
    lines.extend("| `%s` | %s |" % (name, pins) for name, pins in table)
    return "\n".join(lines)


def page_with(page, block):
    start = page.find(BEGIN)
    if start < 0:
        return None
    start += len(BEGIN)
    end = page.find(END, start)
    if end < 0:
        return None
    return page[:start] + "\n\n" + block + "\n\n" + page[end:]


def block_of(page):
    start = page.find(BEGIN)
    end = page.find(END, start)
    if start < 0 or end < 0:
        raise NoSubject("%s has no `corpus:programs` region" % label(PAGE, "compiler/corpus/README.md"))
    return start + len(BEGIN), end


def manifest_problems(path=None):
    """A `[[bin]]` table in the corpus manifest, and the shape a union merge leaves.

    The manifest carried one block per program and `.gitattributes` merged it by
    `union`. Union merges at line granularity, and both branches adding a program add
    the *same* `[[bin]]` header: the identical header merges once and both `name =`
    keys land under it, so two programs become one block with one binary and the file
    still parses. Two pull requests lost their green to it (#107 twice, #109 once).

    The table is redundant — cargo discovers `src/bin/<name>.rs` and
    `src/bin/<name>/main.rs` as binaries on its own, and `cargo metadata` lists the
    same 53 targets the directory holds — so it was deleted rather than merged, and
    this is the gate that keeps it deleted. It runs in a branch's mode too: the shape
    it rejects is not staleness, it is a lost output.
    """
    path = MANIFEST if path is None else path
    problems = []
    try:
        with open(path, encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        raise NoSubject("%s cannot be read: %s" % (label(path, "compiler/corpus/Cargo.toml"), e))
    tables = 0
    header_line = None
    names = []

    def flush():
        if header_line is None:
            return
        if len(names) > 1:
            problems.append("%s has one `[[bin]]` header at line %d and %d `name =` keys under it: that is two "
                            "programs in one block, so the second binary is not built. It is the shape a "
                            "`merge=union` of two branches' `[[bin]]` blocks leaves — the identical header "
                            "merges once and both keys land under it. Delete the block: cargo discovers every "
                            "program under `src/bin` by itself"
                            % (label(path, "compiler/corpus/Cargo.toml"), header_line, len(names)))

    for number, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if stripped.startswith("["):
            flush()
            header_line, names = (number, []) if stripped == "[[bin]]" else (None, [])
            if stripped == "[[bin]]":
                tables += 1
            continue
        if header_line is not None and re.match(r"name[ \t]*=", stripped):
            names.append(number)
    flush()
    if tables and not problems:
        problems.append("%s carries %d `[[bin]]` table(s) and needs none: cargo discovers every program under "
                        "`src/bin`, and while the table exists a merge of two branches' blocks loses a binary. "
                        "Adding a program is adding a file"
                        % (label(path, "compiler/corpus/Cargo.toml"), tables))
    if tomllib is not None:
        try:
            tomllib.loads(text)
        except tomllib.TOMLDecodeError as e:
            if not problems:
                problems.append("%s does not parse (%s)" % (label(path, "compiler/corpus/Cargo.toml"), e))
    return problems


def check(page_text=None, table=None, tight=True, manifest=None):
    """Every property the page's table claims, against the table and the directory.

    `tight` is the writer's mode: the page's region has to be *this* table rendered,
    because the writer is about to make it so. A branch's table is ahead of the
    rendered page by up to an hour — a branch that adds a program adds its row and
    leaves the page alone, which is the whole point — so on a branch the region is
    compared and reported as `stale`, not failed. The rows themselves are held to
    `src/bin` in both modes: an unrowed program or a row for no program is never
    staleness.
    """
    problems = []
    table = rows() if table is None else table
    names = [name for name, _ in table]
    if len(set(names)) != len(names):
        doubled = sorted({name for name in names if names.count(name) > 1})
        problems.append("%s states %s twice: a row that appears twice is a merge that kept both sides of the "
                        "same edit" % (label(TABLE, "compiler/corpus/programs.tsv"), ", ".join(doubled)))
    on_disk = programs()
    unrowed = [name for name in on_disk if name not in set(names)]
    if unrowed:
        problems.append("%s has no row for %s, so the page does not say what %s"
                        % (label(TABLE, "compiler/corpus/programs.tsv"), ", ".join(unrowed),
                           "it pins" if len(unrowed) == 1 else "they pin"))
    missing = [name for name in names if name not in set(on_disk)]
    if missing:
        problems.append("%s states rows for %s, which %s does not hold"
                        % (label(TABLE, "compiler/corpus/programs.tsv"), ", ".join(missing),
                           label(BIN, "compiler/corpus/src/bin")))
    problems.extend(manifest_problems(manifest))
    if page_text is None:
        try:
            with open(PAGE, encoding="utf-8") as f:
                page_text = f.read()
        except OSError as e:
            raise NoSubject("%s cannot be read: %s" % (label(PAGE, "compiler/corpus/README.md"), e))
    start, end = block_of(page_text)
    published = page_text[start:end].strip()
    rendered = render(table).strip()
    if published != rendered and tight:
        problems.append("%s's `corpus:programs` region is not what %s renders: the writer re-renders it on master, "
                        "and a branch that edits it by hand is editing a rendering"
                        % (label(PAGE, "compiler/corpus/README.md"), label(TABLE, "compiler/corpus/programs.tsv")))
    return problems


def stale(page_text, table):
    """Where the page's region is behind its table: the writer's job, not a branch's."""
    start, end = block_of(page_text)
    published = page_text[start:end].strip()
    rendered = render(table).strip()
    if published == rendered:
        return []
    return ["%s's `corpus:programs` region is the table as it stood at the last writer run, and "
            "compiler/corpus/programs.tsv now states %d row(s): the `derive` workflow (.github/workflows/derive.yml) re-renders the "
            "page on master, and a branch leaves it alone" % (label(PAGE, "compiler/corpus/README.md"), len(table))]


def mutations(page_text, table):
    """Every integer the block publishes, one at a time, moved by one."""
    start, end = block_of(page_text)
    block = page_text[start:end]
    out = []
    for match in re.finditer(r"(?<![\w.])\d+(?![\w.])", block):
        moved = str(int(match.group(0)) + 1)
        out.append((match.group(0), moved,
                    page_text[:start] + block[:match.start()] + moved + block[match.end():] + page_text[end:]))
    return out


def report(ok, problems, text, extra=None):
    if text:
        print("ok" if ok else "not ok")
        for problem in problems:
            print("  " + problem)
        for note in (extra or {}).get("stale") or []:
            print("  stale: " + note)
    else:
        out = dict(extra or {})
        out.update({"ok": ok, "problems": problems})
        print(json.dumps(out, indent=2, sort_keys=True))
    return 0 if ok else 2


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = ap.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="the region is what the table renders (default)")
    mode.add_argument("--mutate", action="store_true", help="check, then require every published number to be gated")
    mode.add_argument("--write", action="store_true", help="the writer: render the region")
    ap.add_argument("--as-writer", action="store_true",
                    help="this process is the writer on master (the `derive` workflow (.github/workflows/derive.yml)); required "
                         "for --write")
    ap.add_argument("--text", action="store_true", help="human output; JSON is the default")
    ap.add_argument("--json", action="store_true", help="one JSON object on stdout; the default")
    args = ap.parse_args(argv)

    try:
        table = rows()
        with open(PAGE, encoding="utf-8") as f:
            page = f.read()
        if args.write:
            if not args.as_writer:
                return report(False, ["`--write` is the scheduled writer's: the `derive` workflow (`.github/workflows/derive.yml`) "
                                      "renders this region from compiler/corpus/programs.tsv on master. A branch "
                                      "adds its row there and leaves the page alone"], args.text)
            rendered = page_with(page, render(table))
            if rendered is None:
                raise NoSubject("%s has no `corpus:programs` region to write into"
                                % label(PAGE, "compiler/corpus/README.md"))
            problems = check(rendered, table, tight=True)
            if problems:
                return report(False, problems, args.text)
            if rendered != page:
                tmp = "%s.tmp-%d" % (PAGE, os.getpid())
                with open(tmp, "w", encoding="utf-8") as f:
                    f.write(rendered)
                os.replace(tmp, PAGE)
                return report(True, [], args.text, {"written": label(PAGE, "compiler/corpus/README.md")})
            return report(True, [], args.text, {"written": None})
        problems = check(page, table, tight=False)
        if problems:
            return report(False, problems, args.text)
        if args.mutate:
            # The page a branch is judged on may be an hour behind its table, so the
            # block the mutations are taken from is the one the writer would publish:
            # otherwise every mutation "fails" only because the whole block is stale,
            # which proves nothing about whether a number in it is gated.
            current = page_with(page, render(table))
            tried = 0
            escaped = []
            for old, new, mutated in mutations(current, table):
                tried += 1
                if not check(mutated, table, tight=True):
                    escaped.append("%s -> %s" % (old, new))
            if escaped:
                return report(False, ["a mutation of the block passed the check: %s" % ", ".join(escaped[:10])],
                              args.text, {"mutations": (tried, tried - len(escaped))})
            if tried == 0:
                return report(False, ["the block publishes no number, so the check proves nothing"], args.text)
            return report(True, [], args.text, {"mutations": (tried, tried)})
        return report(True, [], args.text, {"rows": len(table), "programs": len(programs()),
                                           "stale": stale(page, table)})
    except NoSubject as e:
        return report(False, [str(e)], args.text, {"exit": 4})


if __name__ == "__main__":
    sys.exit(main())
