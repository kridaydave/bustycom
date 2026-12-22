#!/usr/bin/env python3
"""The differential conformance rig: busty against rustc, on a corpus that grows.

Every slice of the compiler past the first one needs the same question answered —
does busty produce the same observable behaviour as rustc on the same source? This
script is that question as an instrument. For each case it builds one crate twice,
once with the system `rustc` and once with `bustc` through `RUSTC=`, runs both
executables, and compares stdout and the exit code byte for byte.

A case is one file. Its header is a handful of `// key = value` lines, then a
`// ---` line, then the crate source:

    // kind = "pass"
    // stdout = "hello\\n"
    // exit = 0
    // ---
    fn main() { println!("hello"); }

`kind` is what conformance demands:

  pass    busty must reproduce rustc's observable behaviour.
  refuse  busty must refuse with the coded diagnostic in `code` — the surface is
          not implemented, and a refusal is a result rather than a failure.
  error   the program is invalid and rustc rejects it with `code`; busty must
          reject it with the same code. `rustc_codes` records the whole ordered
          list where rustc refuses twice, and a list that does not open with
          `code` is a recorded divergence rather than a silent pass.

Three verdicts, and only three. `passed` means the two compilers agreed: the same
stdout bytes and the same exit code, or — for an `error` case, whose whole demand
is that the program be rejected — the diagnostic code the case pins, with a
`divergence` record on the row where rustc names codes beyond it. `refused` means busty
stopped with `BUSTY002`, the code for a surface this build does not implement,
having emitted nothing, so there is nothing to compare and nothing was claimed.
`failed` means something is wrong: a miscompile, a crash, a refusal with no code, a
coded refusal a build system cannot classify, or a refusal under any other code —
`BUSTY001` is an internal invariant, and an `E####` code is a diagnostic a build
system reads as an error rather than as busty declining a case.

A refusal is never counted as a pass of a program that must run, and the artifact
keeps the two kinds of pass apart (`passed_behaviour`, `passed_diagnostic`) so the
published sentence cannot blur them. Neither is an empty corpus counted as a pass.

  ./scripts/conformance.py --run              # run the corpus, JSON on stdout
  ./scripts/conformance.py --check            # page re-derives from the artifact (default)
  ./scripts/conformance.py --mutate           # ... and require every published number to be gated
  ./scripts/conformance.py --gate             # run, then hold master's floor and record
  ./scripts/conformance.py --text             # for humans; JSON is the default

  ./scripts/conformance.py --gate --shard 0/3            # run a third of the corpus
  ./scripts/conformance.py --gate --union a.json b.json c.json   # decide on the three as one
  ./scripts/conformance.py --run --shard 1/2             # a split whose verdict is another script's
  ./scripts/conformance.py --run --merge a.json b.json   # ... made whole again, still no floor

`--shard K/N` is a work split and nothing else: it runs the cases of one shard and
reports that slice, and it holds them to master's rows one case at a time — a case
master passes may not fail here. What it does not do is read a floor. `--union`
is where the floor is decided: it merges the shard records, refuses a union that
is not the corpus it claims (a case missing from every shard, a case measured
twice, shards that measured different compilers or different corpora), and then
applies the same gate a single unsharded run gets. **The floor is a property of
the union, never of a shard** — a shard that reads a rung would be reading one
third of a corpus against a minimum the whole corpus set.

`--merge` is the same union for a split whose verdict is not a floor: the LLVM
backend's arms in `.github/workflows/busty.yml` are decided by
`scripts/llvm_arm_verdicts.py` on the merged rows, not by `conformance/floor.json`, so
`--run --merge` prints the whole record and reads no rung. It refuses exactly what
`--union` refuses — a case in no shard, a case in two, records of different splits,
compilers or corpora — because those make the total not the corpus whoever decides it.

`--write` is the scheduled writer's and needs `--as-writer`: it runs the corpus,
writes `conformance/scoreboard.json`, raises `conformance/floor.json`'s rungs to
what it measured and re-renders the block, all in one commit
(the `derive` workflow (`.github/workflows/derive.yml`)). A branch adds a case and states no count.
The two rungs are minima, so growing the corpus never edits the floor, and the
slack a minimum allows is published by both the artifact and the block.

`--gate` on a branch reads the floor and the scoreboard out of master rather than out
of its own tree, and holds this head to what that record claims, row by row: a case
master passes must still pass, a case master refuses must still be refused, no case
may vanish, and the totals may not fall below master's rungs. Which master is
`judged_master_ref`'s: the base a pull request's merge ref was built on (`HEAD^1`),
or `origin/master` when this checkout is not a merge ref. `--master-ref` names the
revision outright. A branch therefore never needs those files current — which
is what makes a branch independent of the master it was forked from, and why a landing
no longer invalidates every open branch.

Two of those rules are about the record rather than about a row, and they are what
make the rest mean anything. The record must *be* the corpus: a corpus holding a case
master's scoreboard has no row for fails the gate with both counts named, because a
row-based comparison cannot see a case no row names and a minimum cannot see a corpus
that grew. That gap is a failure on a pull request read as master and on every trunk
run that is not a `push`; a `push` reports the count (`unrecorded`) instead, because
no change set in that lane can add the row and a trunk red within minutes of every
landing made the required check mean nothing. What a landing *can* produce still
fails there — a recorded case the corpus no longer holds, a case that failed, and a
floor under the record's own census. And the compiler that ran must be the compiler
the record names: the reference rustc is compared rather than printed, so a host
whose rustc differs from the record's fails with both versions and the rows it
reaches. Neither rule names a
repair: the writer records the corpus and raises the rungs, and re-recording under a
new reference or pinning the recorded one is a decision somebody makes.

Exit 0 when the check (and the gate, with `--gate`) passes, 2 on any disagreement or
an unmet floor, 4 when the committed scoreboard is missing or empty — so a caller can
tell "regenerate the artifact" from "the gate failed".

It builds and links every case twice, once per compiler: what it never measures is
speed or memory, because the observable behaviour of a program is deterministic and
that is what makes a run comparable across machines. The artifact is a record of one
run — `run_s` and `host` say how long the host took and on which machine, and neither
is compared by the gate.
"""

import argparse
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
import tempfile
import textwrap
import time
import tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)

from harness.core import identity as shared_identity  # noqa: E402
PAGE = os.path.join(ROOT, "README.md")
CORPUS = os.path.join(ROOT, "conformance", "corpus")
ARTIFACT = os.path.join(ROOT, "conformance", "scoreboard.json")
FLOOR = os.path.join(ROOT, "conformance", "floor.json")
BUSTC = os.path.join(ROOT, "compiler", "target", "debug", "bustc")

BEGIN = "<!-- conformance:scoreboard (rendered from conformance/scoreboard.json by scripts/conformance.py) -->"
END = "<!-- /conformance:scoreboard -->"

KINDS = ("pass", "refuse", "error")
# A case is one file, or a directory of files for a crate with modules. The
# directory's root source — the one the header lives in — is this name, and every
# other `.rs` file in it has to be reachable from the root through `mod name;`, a
# `#[path]` on one, or an item-level `include!`.
CASE_ROOT = "main.rs"
# A case that ships its own `Cargo.toml` at its root declares its own layout: cargo
# reads that file instead of the one this rig generates, and every file the case
# ships is staged at the path it holds, so a crate whose root is `[[bin]] path =
# "other/main.rs"` — and a decoy beside the package root that the crate must not
# read — is a shape a case can state. A case that ships neither keeps the generated
# manifest and the `src/` staging exactly.
CASE_MANIFEST = "Cargo.toml"
# A `mod` declaration as the reachability scan reads it, with an optional visibility.
MOD_DECL = re.compile(r"\bmod\s+([A-Za-z_][A-Za-z0-9_]*)\s*([;{])")
# A `mod name;` whose file the `#[path = "..."]` beside it names, with any other
# attributes between the two and any visibility in front of the module. The value is
# matched with escapes so a `\'` or `\\` does not end it early.
PATH_MOD = re.compile(
    r'#\[path\s*=\s*"((?:[^"\\]|\\.)*)"\]'
    r'(?:\s*#\[[^\[\]]*\])*'
    r'\s*(?:pub(?:\s*\([^()]*\))?\s+)?'
    r'mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;'
)
# The same name after `mod`, for the scanner below.
MOD_AHEAD = re.compile(r"\bmod\s+([A-Za-z_][A-Za-z0-9_]*)")
# An `include!`, `include_str!` or `include_bytes!` with the two arguments a case
# directory can satisfy: one string literal, or a `concat!` of them. The family is
# one pattern because all three read a file at a path resolved against the file that
# writes the invocation, which is the relationship the staging scan follows; only
# `include!` splices source rather than a value, and that difference is the
# compiler's, not the walk's.
INCLUDE = re.compile(r'\binclude(?:_str|_bytes)?!\s*\(\s*(?:"((?:[^"\\]|\\.)*)"|concat!\(([^()]*)\))\s*\)')
CASE_KEYS = ("kind", "stdout", "exit", "code", "rustc_code", "rustc_codes", "phrase", "notes")
# The `rustc_code` an `error` case writes when rustc refuses the program with no
# diagnostic code at all: `include_str!` of a file that is not valid UTF-8 is
# `error: \`f\` wasn't a utf-8 file` and carries no `E0xxx` to compare. The busty
# side still names a code, so parity is "both refused, and rustc had none".
NO_RUSTC_CODE = "none"
VERDICTS = ("passed", "refused", "failed")
# A diagnostic a build system can classify: rustc's `E0xxx`, or one of ours.
CODED = re.compile(r"^(?:BUSTY\d{3}|E\d{4})$")
# The one refusal code that means "this surface is not implemented yet". A `pass`
# case busty stops on is a refusal — a case not asked — only under this code; every
# other code is a failure of a program that must compile, and counting an internal
# invariant (`BUSTY001`) as a result would let a compiler bug read as coverage.
SURFACE_CODE = "BUSTY002"
# A case that exceeds these lands in `REFERENCE_FAILURES`, which blocks `--write` — so
# a slow case has to be able to raise its own limit rather than being unrecordable. A
# limit that does not parse is an error with a message, not a traceback at import:
# `5m` and an empty export are the two shapes an operator actually types.
#
# A build that exceeds the limit is attempted again, once, before it is called a
# timeout. The box this runs on is shared with whatever else the crew is building, so
# a single attempt converts contention into a red case, and a red case blocks the gate
# for every branch at once — which is exactly what happened when one case's build
# crossed 180 s while four other jobs held the cores. A retry is chosen over a budget
# that reads the host load because a load average is a snapshot of the minute before
# the build starts and says nothing about the 180 s it will spend running: the retry
# observes the failure it is reacting to, costs nothing when the host is quiet, and
# keeps one deterministic limit so a case's verdict does not depend on when it began.
BUILD_ATTEMPTS = 2
def _seconds(name, default):
    raw = os.environ.get(name)
    if raw is None:
        return default
    try:
        value = int(raw)
    except ValueError:
        raise NoSubject("%s=%r is not a number of seconds" % (name, raw))
    if value < 1:
        raise NoSubject("%s=%r is not a positive number of seconds" % (name, raw))
    return value


def _count(name, default):
    raw = os.environ.get(name)
    if raw is None:
        return default
    try:
        value = int(raw)
    except ValueError:
        raise NoSubject("%s=%r is not a whole number of attempts" % (name, raw))
    if value < 1:
        raise NoSubject("%s=%r is not at least one attempt" % (name, raw))
    return value


class NoSubject(Exception):
    """The artifact or corpus a verdict is drawn from is missing or empty: fail."""


class NoArtifact(NoSubject):
    """The committed scoreboard is missing or empty: exit 4, so a caller can tell
    `regenerate the artifact` from `the gate failed`."""


class CaseError(Exception):
    """A case file that does not declare what conformance demands of it."""


# Read at use rather than at import, so a bad value reaches the CLI's `NoSubject`
# handler as exit 2 with a message instead of an import traceback.


# --- the corpus -------------------------------------------------------------


def parse_value(key, raw):
    """A header value, typed by its key.

    Every key but `exit` is a quoted JSON string, because the header is the whole
    contract and a bare token would be a second, looser syntax nobody documents.
    `rustc_codes` is the one ordered list in a header, and it is a JSON array of
    those same strings — an order is what it is for, so it cannot ride on `phrase`'s
    string kind. A quoted string also has to be UTF-8-encodable: the escape for
    U+D800 is legal JSON and not a byte any program can print.
    """
    if key == "rustc_codes" and raw.startswith("["):
        try:
            codes = json.loads(raw)
        except ValueError as e:
            raise CaseError("`rustc_codes` is not a JSON array of codes: %r (%s)" % (raw, e))
        if not isinstance(codes, list) or not all(isinstance(code, str) for code in codes):
            raise CaseError("`rustc_codes` must be a JSON array of quoted codes, not %r" % (codes,))
        return codes
    if not raw.startswith('"'):
        if key == "exit" and re.fullmatch(r"-?\d+", raw):
            return int(raw)
        if key == "exit":
            raise CaseError("`exit` is a bare integer, not %r" % (raw,))
        raise CaseError("`%s` must be a quoted JSON string, not %r" % (key, raw))
    try:
        value = json.loads(raw)
    except ValueError as e:
        raise CaseError("a quoted header value is not a JSON string: %r (%s)" % (raw, e))
    if not isinstance(value, str):
        raise CaseError("`%s` must be a JSON string, not %r" % (key, value))
    try:
        value.encode("utf-8")
    except UnicodeEncodeError:
        raise CaseError("`%s` is not UTF-8-encodable: %r is legal JSON and not a string any program can print"
                        % (key, value))
    return value


def _is_utf8(raw):
    try:
        raw.decode("utf-8")
    except UnicodeDecodeError:
        return False
    return True


def repo_path(path):
    """A path as the repository reads it, or absolute when it is outside."""
    rel = os.path.relpath(path, ROOT)
    return path if rel.startswith("..") else rel


def strip_comments(text):
    """A source with its comments removed, for a scan that reads declarations.

    `mod name;` inside a comment is not a declaration, and counting it would let a
    file the crate never loads pass the reachability check.
    """
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def module_files(text):
    """Every `mod name;` in a source that loads a file, with the inline modules it
    sits inside and any `#[path]` that moves it: `mod inner { pub mod leaf; }` is
    `(("inner",), "leaf", None)`, and `#[path = "b.rs"] mod a;` is
    `((), "a", "b.rs")`.

    A single pass over the text: a string or char literal's braces are skipped, an
    inline `mod name {` pushes a directory level and its closing brace pops it.
    Good enough for a corpus check that only has to refuse a file nothing declares.
    """
    found = []
    stack = []  # one entry per open brace: the inline module's name, or None
    i = 0
    while i < len(text):
        match = PATH_MOD.match(text, i)
        if match:
            inherited = tuple(level for level in stack if level)
            found.append((inherited, match.group(2), match.group(1)))
            i = match.end(0)
            continue
        char = text[i]
        if char == "\"":
            # A string literal: skip to its end, escapes included.
            i += 1
            while i < len(text) and text[i] != "\"":
                i += 2 if text[i] == "\\" else 1
            i += 1
            continue
        if char == "'":
            # A char literal or a lifetime: `'}'` is a literal whose brace must not
            # open a module, and `'static` is a lifetime whose next quote is far
            # away. A literal closes within a few characters and on the same line.
            close = i + 1
            while close < len(text) and close - i <= 8 and text[close] != "\n" and text[close] != "'":
                close += 2 if text[close] == "\\" else 1
            if close < len(text) and text[close] == "'" and close - i <= 8:
                i = close + 1
                continue
            i += 1
            continue
        if char == "{":
            # A brace opens an inline module only when `mod name` is the token just
            # before it — the last one written before this brace; anything else
            # opens a plain block.
            nearest = None
            for candidate in MOD_AHEAD.finditer(text, max(0, i - 64), i):
                nearest = candidate
            opened = None
            if nearest and text[nearest.end():i].strip() == "":
                opened = nearest.group(1)
            stack.append(opened)
            i += 1
            continue
        if char == "}":
            if stack:
                stack.pop()
            i += 1
            continue
        match = MOD_DECL.match(text, i)
        if match and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            name, terminator = match.group(1), match.group(2)
            if terminator == ";":
                found.append((tuple(level for level in stack if level), name, None))
                i = match.end(0)
            else:
                # Stop just before the brace: the `{` branch opens the level, so the
                # name is pushed once and its closing brace pops it.
                i = match.end(0) - 1
            continue
        i += 1
    return found


def included_files(text):
    """Every path an `include!`, `include_str!` or `include_bytes!` in a source names,
    as written.

    A case directory stages a file at its own path under `src/`, so a written path
    is resolved against the directory of the file that writes it — the rule rustc
    reads it by. Both arguments a case can satisfy are folded: one string literal,
    or a `concat!` whose segments are all literals. An argument this reader cannot
    fold is skipped — `env!("OUT_DIR")` is a path no staged crate has, since the
    rig writes no build script — and the file it names is then unreachable, which is
    the rig's existing error and the right one for a file nothing would compile.
    """
    out = []
    text = strip_comments(text)
    i = 0
    while i < len(text):
        if text[i] == "\"":
            # A string literal is skipped whole: `"include!(\"gone.rs\")"` is text a
            # program prints, not an invocation, and reading it as one would stage a
            # file the crate never includes.
            i += 1
            while i < len(text) and text[i] != "\"":
                i += 2 if text[i] == "\\" else 1
            i += 1
            continue
        match = INCLUDE.match(text, i)
        if match:
            literal, concat = match.group(1), match.group(2)
            i = match.end()
            if literal:
                out.append(literal.encode().decode("unicode_escape"))
                continue
            segments = re.findall(r'"((?:[^"\\]|\\.)*)"', concat)
            if segments:
                # Each segment unescaped the way the literal form is, so a `concat!`
                # and the one literal it equals name the same file.
                out.append("".join(segment.encode().decode("unicode_escape") for segment in segments))
            continue
        i += 1
    return out


def crate_root(directory, found):
    """The path a case's crate root is at, relative to the case directory.

    Without a manifest this rig owns the layout, and the root is `main.rs`. A case
    that ships one has nominated its own bin path, and that is the file the header
    lives in and the `mod` and `include!` paths resolve from. A manifest that names
    no single path, or a path the case does not ship, is an error: a case is staged
    from what it holds, so a root nobody wrote is a case no compiler would build.
    """
    where = os.path.relpath(directory, ROOT)
    if CASE_MANIFEST not in found:
        if CASE_ROOT not in found:
            raise CaseError("%s: a case directory's root source is `%s`" % (where, CASE_ROOT))
        return CASE_ROOT
    try:
        data = tomllib.loads(found[CASE_MANIFEST])
    except tomllib.TOMLDecodeError as e:
        raise CaseError("%s/%s is not TOML: %s" % (where, CASE_MANIFEST, e))
    bins = data.get("bin") or []
    paths = [binary.get("path") for binary in bins
             if isinstance(binary, dict) and isinstance(binary.get("path"), str)]
    if len(paths) != 1:
        raise CaseError("%s/%s names %d `[[bin]] path`s: a case is one binary, and that path is the root its header "
                        "and its module scan are read from" % (where, CASE_MANIFEST, len(paths)))
    root = os.path.normpath(paths[0])
    if root not in found:
        raise CaseError("%s/%s names %r as the crate root and the case does not ship that file"
                        % (where, CASE_MANIFEST, paths[0]))
    return root


def named_crates(manifest):
    """The crate directories one manifest declares, as paths relative to it.

    The four shapes a case can use offline: a `path` in any dependency table (a
    top-level one or one under `[target.<cfg>]`), a `[patch]` entry, and a
    `[workspace]` member. A `[workspace] members` glob is refused rather than
    expanded: a pattern is a crate the case does not name, and the rule this reader
    serves is that a crate is staged only where the case says it is.
    """
    try:
        data = tomllib.loads(manifest)
    except tomllib.TOMLDecodeError as e:
        raise CaseError("a `%s` a case's own manifests reach is not TOML: %s" % (CASE_MANIFEST, e))
    named = []
    tables = [data] + [entry for entry in (data.get("target") or {}).values() if isinstance(entry, dict)]
    for table in tables:
        for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
            for spec in (table.get(kind) or {}).values():
                if isinstance(spec, dict) and isinstance(spec.get("path"), str):
                    named.append(spec["path"])
    for registry in (data.get("patch") or {}).values():
        if not isinstance(registry, dict):
            continue
        for spec in registry.values():
            if isinstance(spec, dict) and isinstance(spec.get("path"), str):
                named.append(spec["path"])
    for member in (data.get("workspace") or {}).get("members") or []:
        if not isinstance(member, str):
            continue
        if "*" in member or "?" in member or "[" in member:
            raise CaseError("a `[workspace] members` glob (%r) is not a crate the rig can stage: name the member"
                            % member)
        named.append(member)
    return named


def declared_crates(directory, found):
    """The crate directories a case declares, relative to the case directory.

    Followed from the root manifest through the manifests the case ships, transitively:
    a crate the root declares is a crate the case builds, and so is one that crate
    declares. A declared path that leaves the case directory is not followed — the case
    stages nothing there, and cargo reads it wherever it points, which is what the page
    says about the manifest — and a `Cargo.toml` the case holds that no declared crate
    names is not a crate this rig knows about. That is the rule the walk enforces: a
    second manifest is staged where the case says it is, not wherever one is found.
    """
    declared = set()
    pending = [""]
    seen = set()
    while pending:
        at = pending.pop()
        if at in seen:
            continue
        seen.add(at)
        manifest = found.get(os.path.join(at, CASE_MANIFEST) if at else CASE_MANIFEST)
        if manifest is None:
            continue
        for named in named_crates(manifest):
            where = os.path.normpath(os.path.join(at, named)) if at else os.path.normpath(named)
            if os.path.isabs(where) or where == ".." or where.startswith(".." + os.sep):
                continue
            if where not in declared:
                declared.add(where)
                pending.append(where)
    return declared


def case_files(directory):
    """Every file under a case directory except the root, the root's path, and the
    manifest the case ships if it ships one.

    Returns `(root, manifest, [(path relative to the case directory, text)],
    [(path, bytes)])`. The second list is the case's fixtures: files that are not
    UTF-8 text, shipped for `include_bytes!` to fold — or for an `include_str!` that
    must refuse them — and staged byte for byte.

    A case without a manifest is the generated layout, and a `.rs` file neither a `mod`
    declaration nor an `include!` reaches is an error there: neither compiler would
    see it, so the case would count a file it never compiled. A case that ships a
    manifest owns its layout, so a file nothing reaches is then a decoy the case
    exists to distinguish — `b.rs` beside a package root whose `other/main.rs`
    declares `mod b;` is the shape, and only one of those two files is the module
    rustc reads.

    A file that is neither a `.rs` nor a declared crate's manifest is a fixture only
    when a reached file names it in `include!`, `include_str!` or `include_bytes!`. A
    directory that could also hold an unreferenced `.txt` or `.bin` could not tell its
    fixtures from its litter, and a fixture nothing reads is a file neither compiler
    sees either way.

    A manifest below the case root is a second crate, and it is a source only when the
    case's own manifests reach it — the root's dependency tables, a `[patch]` entry, a
    `[workspace]` member, and the same in a crate already reached from there. The walk
    below resolves that relationship rather than the file's name, so a `Cargo.toml`
    nothing declares is refused like any other file the case does not build.
    """
    text = {}
    blobs = {}
    for root, dirs, names in os.walk(directory, onerror=_walk_error):
        dirs.sort()
        if not names and not dirs:
            raise CaseError("%s is an empty directory in a case: a case directory holds `.rs` files and the "
                            "directories its modules live in" % (os.path.relpath(root, ROOT)))
        for name in names:
            path = os.path.join(root, name)
            relative = os.path.relpath(path, directory)
            try:
                with open(path, "rb") as f:
                    raw = f.read()
            except OSError as e:
                raise CaseError("%s cannot be read: %s" % (os.path.relpath(path, ROOT), e))
            try:
                text[relative] = raw.decode("utf-8")
            except UnicodeDecodeError as e:
                # A source is text by definition, so a `.rs` or a manifest that does
                # not decode is a broken case and not a fixture: `include_bytes!` is
                # how a case ships bytes, and a file rustc reads as a source has to
                # survive the decode rustc gives it. `replace` would measure a source
                # the author did not write, and the failure would then read as the
                # case's expectation being wrong.
                if name.endswith(".rs") or name == CASE_MANIFEST:
                    raise CaseError("%s cannot be read as UTF-8 source: %s" % (os.path.relpath(path, ROOT), e))
                blobs[relative] = raw
    root = crate_root(directory, text)
    # What the case builds, by the relationship its manifests state: the root, and
    # every crate a reached manifest names. A file that is neither a source nor the
    # manifest of one of those is refused below — after the walk, because only a
    # reached file can name a fixture, so a `Cargo.toml` nothing declares is an error
    # rather than a crate staged on the strength of its name.
    declared = {""} | declared_crates(directory, text)
    # What the crate loads: the root, then every `mod name;` in a file already
    # reached, resolved as `name.rs` or `name/mod.rs` in the declaring module's
    # directory — where the declaring place of an inline module is a directory named
    # after it, because rustc follows the module's own path — and every path an
    # item-level `include!`/`include_str!`/`include_bytes!` in a reached file names,
    # resolved from that file's own directory and not from a module's. One pass
    # reaches a fixpoint because a file can only declare or include something once it
    # is read.
    #
    # `reached` carries each file's module directory, because rustc derives it from
    # the declaration and not from the file's name: a `mod name;` puts the module in
    # `<declaring dir>/<name>/`, while a `#[path = "..."]` module sits in the
    # directory that file is in, whatever its stem is (`#[path = "x/impl.rs"] mod x;`
    # has its `mod y;` at `x/y.rs`, not `x/impl/y.rs`). A `#[path]` is itself read
    # against the directory of the file that carries it — the rule the compiler
    # implements, and the one `a.rs`'s `#[path = "b.rs"] mod inner;` turns on.
    reached = {root: os.path.dirname(root)}
    frontier = [root]
    while frontier:
        current = frontier.pop()
        if current in blobs:
            # A fixture that is not text holds bytes rather than tokens: it declares
            # nothing and includes nothing, so the scan stops here.
            continue
        text_here = text[current]
        source = strip_comments(text_here)
        module_dir = reached[current]
        for prefix, name, attribute in module_files(source):
            where = os.path.join(module_dir, *prefix) if prefix else module_dir
            if attribute is not None:
                # Outside an inline block a `#[path]` roots at the declaring file's
                # own directory; inside one, at the module directory, which is where
                # a by-name `mod` would search.
                declaring = os.path.dirname(current) if not prefix else where
                candidate = os.path.normpath(os.path.join(declaring, attribute))
                if candidate in text and candidate not in reached:
                    reached[candidate] = os.path.dirname(candidate)
                    frontier.append(candidate)
                continue
            for candidate in (os.path.join(where, name + ".rs"), os.path.join(where, name, "mod.rs")):
                if candidate in text and candidate not in reached:
                    reached[candidate] = os.path.join(where, name)
                    frontier.append(candidate)
        for rel in included_files(text_here):
            candidate = os.path.normpath(os.path.join(os.path.dirname(current), rel))
            if (candidate in text or candidate in blobs) and candidate not in reached:
                reached[candidate] = os.path.dirname(candidate)
                frontier.append(candidate)
    # Every file is the root, a module a reached file declares, a fixture a reached
    # file names, or a declared crate's manifest. Anything else is refused: a case
    # directory is the crate it builds and nothing else, so an unreferenced note or
    # blob is a file that would be staged without either compiler reading it.
    for relative in sorted(set(text) | set(blobs)):
        name = os.path.basename(relative)
        if name.endswith(".rs") or relative in reached:
            continue
        if name == CASE_MANIFEST and os.path.dirname(relative) in declared:
            continue
        raise CaseError("%s is in a case directory and is not a source: a case directory holds `%s`, the `.rs` "
                        "files its `mod` declarations reach, the `%s` of a crate its manifests declare, and a "
                        "fixture only when a reached file names it in `include!`, `include_str!` or "
                        "`include_bytes!`"
                        % (os.path.relpath(os.path.join(directory, relative), ROOT), CASE_ROOT, CASE_MANIFEST))
    invisible = sorted(set(text) - set(reached) - {CASE_MANIFEST})
    if invisible and CASE_MANIFEST not in text:
        raise CaseError("%s: %s is not reachable from `%s` through a `mod` declaration or an `include!`, so "
                        "neither compiler would compile it"
                        % (os.path.relpath(directory, ROOT), ", ".join(invisible), CASE_ROOT))
    return (root, text.get(CASE_MANIFEST),
            [(name, text[name]) for name in sorted(text) if name not in (root, CASE_MANIFEST)],
            [(name, blobs[name]) for name in sorted(blobs)])


def header_prose(content):
    """Whether a header comment line is prose rather than a `key = value` declaration.

    A header comment may quote the shape a case is about — `// let mut v = Vec::new();`,
    `// type A2 = Foo<u8>` — and the reader used to take the text before any `=` for a
    key, so a quoted assignment refused the whole run with `` `let mut v` is not a case
    key``. Three cases in one evening died on that.

    The predicate is the key table's own shape, and it fails closed in the direction that
    matters:

    - **a candidate with whitespace inside it is prose.** Every key in `CASE_KEYS` is an
      identifier-shaped token, so a key with a space in it is a sentence. The tests hold
      that premise instead of assuming it: a key added to `CASE_KEYS` with whitespace in
      it fails them, because a header could then never declare it.
    - **everything else is a declaration**, and goes to the `CASE_KEYS` allow-list, which
      still refuses `stdot` and `exits` as unknown keys rather than reading them as
      comments. Ignoring prose loses no typo to silence.
    """
    key, separator, _ = content.partition("=")
    if not separator:
        return True
    return any(character.isspace() for character in key.strip())


def parse_case(path):
    """One case: its header, the source below the `// ---` line, and for a case
    directory the files the root's `mod` declarations and `include!`s reach.

    A case is one file (`corpus/<category>/<name>.rs`), or a directory whose root
    source is `main.rs` — or, when the case ships its own `Cargo.toml`, the bin path
    that manifest names: the modules beside it are the crate's other files, and a
    file the root does not reach is refused here rather than compiled by neither
    compiler and counted anyway (unless the case owns its layout, where that file is
    a decoy).
    """
    extra = []
    blobs = []
    manifest = None
    root = path
    if os.path.isdir(path):
        relative, manifest, extra, blobs = case_files(path)
        root = os.path.join(path, relative)
    try:
        with open(root, "rb") as f:
            raw = f.read()
    except OSError as e:
        # A filename a glob can see and a reader cannot is a corpus problem with a
        # message, not a traceback: `--check`, `--gate` and CI all exit 2 on it.
        raise CaseError("%s cannot be read: %s" % (os.path.relpath(root, ROOT), e))
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as e:
        # `replace` would measure a source the author did not write, and the failure
        # would then read as the case's expectation being wrong.
        raise CaseError("%s is not valid UTF-8 (%s): a case is a UTF-8 source" % (os.path.relpath(root, ROOT), e))
    # A leading byte-order mark is what an editor wrote, not what the author wrote:
    # read through it rather than failing the header at line 1 and blaming a
    # separator three lines below.
    if text.startswith("\ufeff"):
        text = text[1:]
    lines = text.splitlines()
    header = {}
    body_start = None
    blank_ended_header = 0
    for i, line in enumerate(lines):
        stripped = line.strip()
        if stripped == "// ---":
            body_start = i + 1
            break
        if not stripped.startswith("//"):
            # A blank line ends the header as surely as an uncommented one, and
            # saying which line it was keeps the author from hunting for a
            # separator that may be present a few lines further down.
            if not stripped:
                blank_ended_header = i + 1
            break
        content = stripped[2:].strip()
        if header_prose(content):
            continue
        key, _, value = content.partition("=")
        key = key.strip()
        # A header is the whole contract, so a key it does not know or states
        # twice is an error rather than the last one winning silently.
        if key in header:
            raise CaseError("%s line %d: `%s` is declared twice" % (os.path.relpath(root, ROOT), i + 1, key))
        if key not in CASE_KEYS:
            raise CaseError("%s line %d: `%s` is not a case key (%s)"
                            % (os.path.relpath(root, ROOT), i + 1, key, ", ".join(CASE_KEYS)))
        try:
            header[key] = parse_value(key, value.strip())
        except CaseError as e:
            raise CaseError("%s line %d: %s" % (os.path.relpath(root, ROOT), i + 1, e))
    if body_start is None:
        why = " (a blank line at line %d ends the header)" % blank_ended_header if blank_ended_header else ""
        raise CaseError("%s: no `// ---` line separating the header from the source%s"
                        % (os.path.relpath(root, ROOT), why))
    source = "\n".join(lines[body_start:]).strip("\n") + "\n"
    if not source.strip():
        raise CaseError("%s: the case has no source" % os.path.relpath(root, ROOT))

    kind = header.get("kind")
    if kind not in KINDS:
        raise CaseError("%s: `kind` must be one of %s, not %r" % (os.path.relpath(root, ROOT), KINDS, kind))
    if kind in ("pass", "refuse"):
        for field in ("stdout", "exit"):
            if field not in header:
                raise CaseError("%s: a `%s` case must declare `%s`, the behaviour rustc produces" % (
                    os.path.relpath(root, ROOT), kind, field))
        if not isinstance(header["exit"], int):
            raise CaseError("%s: `exit` must be an integer" % os.path.relpath(root, ROOT))
        if not isinstance(header["stdout"], str):
            raise CaseError("%s: `stdout` must be a quoted string" % os.path.relpath(root, ROOT))
    if kind in ("refuse", "error"):
        code = header.get("code")
        if not isinstance(code, str) or not CODED.match(code):
            raise CaseError("%s: a `%s` case must declare `code`, the diagnostic code expected (e.g. %r)" % (
                os.path.relpath(root, ROOT), kind, "BUSTY002"))
        # A `refuse` case is a surface the compiler does not implement yet, so the
        # code it names is the surface code. Naming `BUSTY001` would make an internal
        # invariant a result the floor counts, which is the hole `classify()` closed.
        if kind == "refuse" and code != SURFACE_CODE:
            raise CaseError("%s: a `refuse` case declares %r; only %r means the surface is not implemented, "
                            "and an `error` case is how another code is demanded"
                            % (os.path.relpath(root, ROOT), code, SURFACE_CODE))
    rustc_code = header.get("rustc_code", header.get("code"))
    if kind == "error" and rustc_code != NO_RUSTC_CODE and (not isinstance(rustc_code, str) or not CODED.match(rustc_code)):
        raise CaseError("%s: `rustc_code` must be the code rustc emits, e.g. %r, or %r when rustc refuses the "
                        "program with no code at all" % (os.path.relpath(root, ROOT), "E0277", NO_RUSTC_CODE))
    # `rustc_codes` is the whole ordered list rustc emits, for a program it refuses
    # more than once. The header is where the record lives because prose cannot be
    # checked: a sentence saying "rustc's second code is E0206" goes stale in
    # silence, and a list that moved fails the row.
    rustc_codes = header.get("rustc_codes")
    if rustc_codes is not None:
        if kind != "error":
            raise CaseError("%s: `rustc_codes` belongs to an `error` case, and this one is %r"
                            % (os.path.relpath(root, ROOT), kind))
        if not rustc_codes:
            raise CaseError("%s: `rustc_codes` is the list rustc emits, and an empty list says it emitted nothing"
                            % os.path.relpath(root, ROOT))
        # rustc emits `E####` and never a `BUSTY` code, so a list carrying one is a
        # header that has mixed rustc's record with this build's refusals.
        if not all(isinstance(code, str) and re.fullmatch(r"E\d{4}", code) for code in rustc_codes):
            raise CaseError("%s: `rustc_codes` must be the `E####` codes rustc emits, not %r"
                            % (os.path.relpath(root, ROOT), rustc_codes))
        if "rustc_code" in header:
            raise CaseError("%s: a case declares the codes rustc emits in `rustc_codes` or the one in "
                            "`rustc_code`, never both" % os.path.relpath(root, ROOT))
    # A key that cannot mean anything for this kind is an error: it is a case that
    # says one thing in its header and another in its kind, and a header is the
    # whole contract.
    if kind != "error" and "rustc_code" in header:
        raise CaseError("%s: `rustc_code` belongs to an `error` case, and this one is %r"
                        % (os.path.relpath(root, ROOT), kind))
    if kind == "error" and ("stdout" in header or "exit" in header):
        raise CaseError("%s: an `error` case is rejected and never runs, so `stdout` and `exit` have nothing to "
                        "say here" % os.path.relpath(root, ROOT))
    if kind == "pass" and "code" in header:
        raise CaseError("%s: `code` belongs to a `refuse` or `error` case, and a `pass` case is compared on "
                        "stdout and exit" % os.path.relpath(root, ROOT))
    # A refusal's sentence is part of its contract: the code says which class of the
    # compiler declined the program, and the phrase says which construct it named.
    # An `error` case is compared on rustc's code, and a `pass` case never refuses,
    # so the key means nothing there.
    if "phrase" in header:
        if kind != "refuse":
            raise CaseError("%s: `phrase` pins a refusal's sentence, and this case is %r"
                            % (os.path.relpath(root, ROOT), kind))
        if not isinstance(header["phrase"], str) or not header["phrase"].strip():
            raise CaseError("%s: `phrase` must be a non-empty quoted string" % os.path.relpath(root, ROOT))
    # The header is part of the contract too: a case whose declared code moved is a
    # changed case, even when the source under it did not. A case directory's digest
    # covers every file, named, so moving a line between two files changes it.
    digest = hashlib.sha256()
    # The root's own path, so moving the crate root is a changed case; the generated
    # layout's root is `main.rs`, which is what this always hashed.
    label = os.path.relpath(root, path) if os.path.isdir(path) else CASE_ROOT
    digest.update(label.encode("utf-8") + b"\0" + raw + b"\0")
    if manifest is not None:
        digest.update(CASE_MANIFEST.encode("utf-8") + b"\0" + manifest.encode("utf-8") + b"\0")
    for name, text in sorted(extra):
        digest.update(name.encode("utf-8") + b"\0" + text.encode("utf-8") + b"\0")
    # A fixture is its bytes, not a rendering of them: the digest takes them raw, and
    # the marker keeps a fixture apart from a text file that happens to spell the same
    # bytes, so a case whose blob moved is a changed case and the gate sees it.
    for name, body in sorted(blobs):
        digest.update(name.encode("utf-8") + b"\0" + b"fixture\0" + body + b"\0")
    return {
        "path": repo_path(path),
        "category": os.path.basename(os.path.dirname(path)),
        "name": os.path.splitext(os.path.basename(path))[0],
        "kind": kind,
        "expect_code": header.get("code"),
        # What bustc must emit is `code`, one code, on every `error` case; the list is
        # rustc's record and the two need not agree (see `classify`'s divergence).
        "rustc_codes": header.get("rustc_codes"),
        "expect_phrase": header.get("phrase"),
        "rustc_code": rustc_code if kind == "error" else header.get("code"),
        "expect_stdout": header.get("stdout"),
        "expect_exit": header.get("exit"),
        "notes": header.get("notes", ""),
        "source": source,
        # The modules beside the root, relative to the case directory, verbatim.
        "files": extra,
        # The fixtures: files that are not text, staged byte for byte.
        "blobs": blobs,
        # Where the crate root sits in the case directory, and the manifest the case
        # ships instead of the generated one (`None` when it ships none).
        "root": label,
        "manifest": manifest,
        "file_sha256": digest.hexdigest(),
    }


def _walk_error(error):
    raise CaseError("%s cannot be read: %s" % (os.path.relpath(error.filename or ".", ROOT), error))


def load_corpus(corpus=CORPUS):
    """Every case, sorted, with a digest over the set — so a deleted case shows.

    A case is `corpus/<category>/<name>.rs`, or `corpus/<category>/<name>/` for a
    crate with modules. Anything else under the corpus is an error: adding a file
    is the documented way to grow the corpus, so a misplaced one has to fail rather
    than not run.
    """
    if not os.path.isdir(corpus):
        raise NoSubject("%s is not a directory: a corpus is a directory of `corpus/<category>/<name>.rs`"
                        % repo_path(corpus))
    paths = []
    for entry in sorted(os.listdir(corpus)):
        path = os.path.join(corpus, entry)
        if entry.startswith("."):
            # A directory listing sees a dot name that a glob would not, at either
            # level: a case under `.hidden/` is one no reader would find.
            raise CaseError("%s is a case the corpus does not load: a name beginning with `.` is skipped, so "
                            "rename it to `corpus/<category>/<name>.rs`" % os.path.relpath(path, ROOT))
        if not os.path.isdir(path):
            if entry == "README.md":
                continue
            raise CaseError("%s: a case is `corpus/<category>/<name>.rs` or `corpus/<category>/<name>/`, and this "
                            "is at the corpus root" % os.path.relpath(path, ROOT))
        for inner in sorted(os.listdir(path)):
            case_path = os.path.join(path, inner)
            if inner.startswith("."):
                # A directory listing sees a dot name that a glob would not: a case
                # saved as `.name.rs` is one no reader would find, so it is an error
                # rather than a case.
                raise CaseError("%s is a case the corpus does not load: a name beginning with `.` is skipped, so "
                                "rename it to `corpus/<category>/<name>.rs`" % os.path.relpath(case_path, ROOT))
            if os.path.isdir(case_path):
                if inner.endswith(".rs"):
                    raise CaseError("%s is a directory whose name ends in `.rs`: a case is `corpus/<category>/"
                                    "<name>.rs` or a directory `corpus/<category>/<name>/`"
                                    % os.path.relpath(case_path, ROOT))
                paths.append(case_path)
            elif inner.endswith(".rs"):
                paths.append(case_path)
            elif inner == "README.md":
                continue
            else:
                raise CaseError("%s is in the corpus and is not a case: a case is `corpus/<category>/<name>.rs` or "
                                "`corpus/<category>/<name>/`" % os.path.relpath(case_path, ROOT))
    cases = [parse_case(path) for path in paths]
    # Two cases may not share a name: `x.rs` and `x/` are two paths for one name, and
    # every row, gate entry and staged directory is keyed by it — so the second would
    # inherit the first's build directory and one of them would never be compared.
    seen = {}
    for case in cases:
        key = (case["category"], case["name"])
        if key in seen:
            raise CaseError("%s and %s are two cases with one name: `x.rs` and `x/` are one case, so rename one"
                            % (seen[key], case["path"]))
        seen[key] = case["path"]
    # Everything the loader did not take is a file nobody compiles: a case saved as
    # `case.rs.bak`, a stray note, a source beside a case that is not in its
    # directory. A corpus whose contents are only partly visible reports a fraction
    # and calls it the whole.
    case_dirs = {os.path.abspath(path) for path in paths}
    for root, dirs, names in os.walk(corpus, onerror=_walk_error):
        root_abs = os.path.abspath(root)
        # A category is a directory in the corpus, and a case directory is one in a
        # category; a directory inside a case (`foo/mod.rs`) is that case's module,
        # which `case_files` checks. Anything else is a directory nobody loads.
        in_category = os.path.dirname(root_abs) == os.path.abspath(corpus)
        for name in dirs:
            path = os.path.join(root, name)
            if root_abs == os.path.abspath(corpus) or in_category:
                continue
            if any(root_abs == case or root_abs.startswith(case + os.sep) for case in case_dirs):
                continue
            raise CaseError("%s is a directory in the corpus that is not a case: a case is "
                            "`corpus/<category>/<name>.rs` or `corpus/<category>/<name>/`"
                            % os.path.relpath(path, ROOT))
        for name in names:
            path = os.path.join(root, name)
            if name == "README.md":
                continue
            absolute = os.path.abspath(path)
            # A case file, or a file inside a case directory (which `case_files`
            # checks against the `mod` declarations that reach it).
            if absolute in case_dirs or any(absolute.startswith(case + os.sep) for case in case_dirs):
                continue
            raise CaseError("%s is in the corpus and is not a case: a case is `corpus/<category>/<name>.rs` or "
                            "`corpus/<category>/<name>/`" % os.path.relpath(path, ROOT))
    digest = hashlib.sha256()
    for case in sorted(cases, key=lambda c: c["path"]):
        digest.update(case["path"].encode("utf-8") + b"\0" + case["file_sha256"].encode("ascii") + b"\n")
    return cases, digest.hexdigest()


def corpus_fixtures(corpus=CORPUS):
    """Every fixture the corpus ships, as a path relative to the corpus directory.

    A fixture is the one non-source a case directory may hold: a file that is not
    UTF-8 text and that a reached file names in `include!`, `include_str!` or
    `include_bytes!` (`case_files` is the rule). The set exists for `check_derived`,
    which refuses a changed path with no text in it because such a path cannot be
    compared against a generated file — a fixture is the exception that proves the
    rule, because the corpus compares its bytes rather than its lines.
    """
    cases, _ = load_corpus(corpus)
    top = os.path.abspath(corpus)
    out = set()
    for case in cases:
        where = case["path"] if os.path.isabs(case["path"]) else os.path.join(ROOT, case["path"])
        for name, _ in case.get("blobs") or []:
            out.add(os.path.relpath(os.path.join(os.path.abspath(where), name), top))
    return out


def crate_name(case):
    stem = "%s_%s" % (case["category"], case["name"])
    return re.sub(r"[^a-z0-9_]", "_", stem.lower())


# --- building and running ---------------------------------------------------


def base_env(target_dir):
    env = {k: v for k, v in os.environ.items() if k not in ("RUSTC", "RUSTC_WRAPPER", "RUSTFLAGS", "RUSTC_BOOTSTRAP")}
    env.update({
        "CARGO_TARGET_DIR": target_dir,
        "CARGO_NET_OFFLINE": "true",
        "CARGO_TERM_COLOR": "never",
        "LC_ALL": "C",
    })
    return env


# Every case is built as edition 2024, in the dev profile, with no other flags; that
# is part of the contract a case's recorded stdout and exit were taken under, and
# conformance/README.md says so.
MANIFEST = """[package]
name = "%(name)s"
version = "0.0.0"
edition = "2024"

[[bin]]
name = "%(name)s"
path = "src/main.rs"

[workspace]
"""


def build(crate_dir, name, rustc=None, timeout=None):
    """`cargo build` one staged crate, with rustc or with bustc behind RUSTC=.

    The diagnostics are read from `--message-format=json` and never from the human
    text cargo writes to stderr: cargo classifies on `code.code`, and so must we.
    """
    if timeout is None:
        timeout = _seconds("CONFORMANCE_BUILD_TIMEOUT_S", 180)
    attempts = _count("CONFORMANCE_BUILD_ATTEMPTS", BUILD_ATTEMPTS)
    env = base_env(os.path.join(crate_dir, "target-" + ("busty" if rustc else "rustc")))
    if rustc:
        env["RUSTC"] = rustc
    for attempt in range(1, attempts + 1):
        try:
            proc = subprocess.run(
                ["cargo", "build", "--message-format=json", "--offline",
                 "--manifest-path", os.path.join(crate_dir, "Cargo.toml")],
                cwd=crate_dir, env=env, capture_output=True, text=True, timeout=timeout)
            break
        except subprocess.TimeoutExpired:
            continue
        except OSError as e:
            return {"status": "unavailable", "code": None, "executable": None, "detail": str(e)}
    else:
        return {"status": "timeout", "code": None, "executable": None,
                "detail": "cargo build did not finish in %ds on %d attempt(s)" % (timeout, attempts)}

    codes, first_line, executable = [], "", None
    for line in proc.stdout.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            record = json.loads(line)
        except ValueError:
            continue
        if record.get("reason") == "compiler-artifact" and record.get("executable"):
            executable = record["executable"]
            continue
        if record.get("reason") != "compiler-message":
            continue
        message = record.get("message") or {}
        if message.get("level") != "error":
            continue
        code = (message.get("code") or {}).get("code")
        if code:
            codes.append(code)
        if not first_line:
            first_line = (message.get("message") or "").strip().splitlines()[:1]
            first_line = first_line[0] if first_line else ""

    if executable:
        return {"status": "built", "code": None, "codes": [], "executable": executable, "detail": ""}
    if codes:
        return {"status": "refused", "code": codes[0], "codes": codes, "executable": None, "detail": "",
                "message": first_line or ""}
    # No code is not a refusal: a build system classifies on `code.code`, and an
    # uncoded failure (a panic, a missing linker) is one it cannot read.
    return {
        "status": "nocode",
        "code": None,
        "executable": None,
        "detail": "the build failed with no coded diagnostic (cargo exit %d): %s"
                  % (proc.returncode, first_line or "the compiler emitted no error message"),
    }


def run_executable(path, cwd, timeout=None):
    """Run the built binary: its stdout bytes and its exit code, nothing else."""
    if timeout is None:
        timeout = _seconds("CONFORMANCE_RUN_TIMEOUT_S", 20)
    try:
        proc = subprocess.run([path], cwd=cwd, stdin=subprocess.DEVNULL,
                              capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "stdout_bytes": None, "exit": None, "detail": "the program did not finish"}
    except OSError as e:
        return {"status": "unrunnable", "stdout_bytes": None, "exit": None, "detail": str(e)}
    return {"status": "ran", "stdout_bytes": proc.stdout, "exit": proc.returncode, "detail": ""}


def observe(crate_dir, name, instead_of_rustc):
    """Build one side and run what it produced.

    `instead_of_rustc=None` means the system rustc; anything else names the
    compiler that replaces it through `RUSTC=`. The name is the whole instrument:
    both sides built with `bustc` would compare the compiler to itself and every
    verdict would still read right.
    """
    build_obs = build(crate_dir, name, rustc=instead_of_rustc)
    if build_obs["status"] != "built":
        return build_obs
    ran = run_executable(build_obs["executable"], crate_dir)
    return {
        "status": "ran" if ran["status"] == "ran" else ran["status"],
        "code": None,
        # The bytes are what is compared and what the hash is taken of; `stdout` is
        # the same bytes decoded for a reader, and decoding is not injective, so it
        # is a rendering and never the comparison.
        "stdout_bytes": ran["stdout_bytes"],
        "stdout": ran["stdout_bytes"].decode("utf-8", "backslashreplace") if ran["stdout_bytes"] is not None else None,
        "stdout_sha256": hashlib.sha256(ran["stdout_bytes"]).hexdigest() if ran["stdout_bytes"] is not None else None,
        "exit": ran["exit"],
        "detail": ran["detail"],
        "executable": build_obs["executable"],
    }


def same_output(one, other):
    """Byte-for-byte equality of two runs' stdout, plus their exit codes."""
    return one.get("stdout_bytes") == other.get("stdout_bytes") and one.get("exit") == other.get("exit")


def stage(case, root):
    crate_dir = os.path.join(root, "__".join([case["category"], case["name"]]))
    if case.get("manifest") is not None:
        # The case owns its layout: cargo reads the manifest the case wrote, and
        # every file lands at the path the case holds it at — so the root can be
        # outside `src/` and a decoy can sit beside the package root.
        for where, text in [(CASE_MANIFEST, case["manifest"]), (case["root"], case["source"])] + case["files"]:
            target = os.path.join(crate_dir, where)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "w", encoding="utf-8") as f:
                f.write(text)
        for where, body in case.get("blobs", []):
            target = os.path.join(crate_dir, where)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "wb") as f:
                f.write(body)
        return crate_dir
    os.makedirs(os.path.join(crate_dir, "src"), exist_ok=True)
    name = crate_name(case)
    with open(os.path.join(crate_dir, "Cargo.toml"), "w", encoding="utf-8") as f:
        f.write(MANIFEST % {"name": name})
    with open(os.path.join(crate_dir, "src", "main.rs"), "w", encoding="utf-8") as f:
        f.write(case["source"])
    # A case directory's modules, at the paths the root names them by.
    for name, text in case.get("files", []):
        target = os.path.join(crate_dir, "src", name)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        with open(target, "w", encoding="utf-8") as f:
            f.write(text)
    # And its fixtures, at the same paths and as the bytes the case holds.
    for name, body in case.get("blobs", []):
        target = os.path.join(crate_dir, "src", name)
        os.makedirs(os.path.dirname(target), exist_ok=True)
        with open(target, "wb") as f:
            f.write(body)
    return crate_dir


# --- the verdict ------------------------------------------------------------


def classify(kind, expect_code, expect_stdout, expect_exit, rustc_obs, busty_obs, rustc_code=None,
             expect_phrase=None, rustc_codes=None):
    """What conformance says about one case, from the two observations alone.

    Pure and total: every path returns one of the three verdicts with a reason, so
    the rules can be tested against synthetic observations without a compiler.
    """
    if kind in ("pass", "refuse"):
        # The corpus's own ground truth is checked first: a case that rustc no
        # longer accepts is a stale case, not a busty defect. A reference that was
        # never run — no cargo, a timeout, an unrunnable binary — is not a stale case
        # and not a busty defect either; blaming the corpus is how `--write` on a
        # broken host rebases the whole scoreboard onto that host.
        if rustc_obs["status"] != "ran":
            if rustc_obs["status"] == "refused":
                return "failed", {"reason": "corpus-invalid",
                                  "detail": "rustc did not build and run a program this case expects it to accept (%s)"
                                            % (rustc_obs.get("code") or rustc_obs["status"])}
            return "failed", {"reason": rustc_obs["status"],
                              "detail": "the reference rustc %s: %s"
                                        % (rustc_obs["status"], rustc_obs.get("detail") or "no detail")}
        if rustc_obs.get("stdout_bytes") != expect_stdout.encode() or rustc_obs["exit"] != expect_exit:
            # A program that writes bytes no string can hold cannot be declared: the
            # format has no `stdout` that is not UTF-8. Saying so is the difference
            # between a case the format cannot express and a case that is wrong.
            printed = rustc_obs.get("stdout_bytes") or b""
            detail = ("rustc printed %r and exited %r; the case declares %r and %r"
                      % (rustc_obs["stdout"], rustc_obs["exit"], expect_stdout, expect_exit))
            if not _is_utf8(printed):
                detail += (" — and rustc's output is not valid UTF-8 (%r), which this format cannot declare: "
                           "a case that writes raw bytes has no `stdout` a header can hold yet"
                           % printed)
            return "failed", {"reason": "corpus-invalid", "detail": detail}
    else:
        # An `error` case declares the reference rustc's refusal. `rustc_code = "none"`
        # declares a refusal with no diagnostic code at all — `include_str!` of a file
        # that is not valid UTF-8 is one — which `build` reports as `nocode`, so that
        # is the status the reference arm has to land in rather than `refused`.
        expected_rustc_code = None if rustc_code == NO_RUSTC_CODE else (rustc_code or expect_code)
        expected_rustc_status = "nocode" if rustc_code == NO_RUSTC_CODE else "refused"
        expected_rustc_codes = list(rustc_codes) if rustc_codes else None
        if rustc_obs["status"] != expected_rustc_status:
            if rustc_obs["status"] == "ran":
                return "failed", {"reason": "corpus-invalid",
                                  "detail": "rustc built a program this case declares invalid"}
            if expected_rustc_status == "nocode" and rustc_obs["status"] == "refused":
                return "failed", {"reason": "corpus-invalid",
                                  "detail": "rustc refused with %r; the case declares that rustc's diagnostic "
                                            "carries no code, so the declaration is stale"
                                            % rustc_obs.get("code")}
            return "failed", {"reason": rustc_obs["status"],
                              "detail": "the reference rustc %s: %s"
                                        % (rustc_obs["status"], rustc_obs.get("detail") or "no detail")}
        if expected_rustc_codes is not None:
            # The whole list, in order: a program rustc refuses twice is two facts
            # about rustc, and a record that names only the first cannot notice the
            # second moving.
            seen = rustc_obs.get("codes") or ([rustc_obs.get("code")] if rustc_obs.get("code") else [])
            if seen != expected_rustc_codes:
                return "failed", {"reason": "corpus-invalid",
                                  "detail": "rustc rejected with %r; the case declares %r"
                                            % (seen, expected_rustc_codes)}
        elif rustc_obs.get("code") != expected_rustc_code:
            return "failed", {"reason": "corpus-invalid",
                              "detail": "rustc rejected with %r; the case declares %r"
                                        % (rustc_obs.get("code"), expected_rustc_code)}

    if kind == "pass":
        if busty_obs["status"] == "ran":
            if same_output(busty_obs, rustc_obs):
                return "passed", {}
            return "failed", {"reason": "mismatch",
                              "detail": "busty printed %r and exited %r; rustc printed %r and exited %r"
                                        % (busty_obs["stdout"], busty_obs["exit"], rustc_obs["stdout"], rustc_obs["exit"])}
        if busty_obs["status"] == "refused":
            code = busty_obs.get("code") or ""
            if not CODED.match(code):
                return "failed", {"reason": "no-code", "detail": "busty refused with no diagnostic code"}
            if code != SURFACE_CODE:
                return "failed", {"reason": "wrong-code",
                                  "detail": "busty refused a program it must compile with %r; only %r means "
                                            "the surface is not implemented, so this is a compiler defect"
                                            % (code, SURFACE_CODE)}
            return "refused", {"code": code, "message": busty_obs.get("message") or ""}
        return "failed", {"reason": busty_obs["status"], "detail": busty_obs.get("detail", "")}

    if kind == "refuse":
        if busty_obs["status"] == "refused":
            if busty_obs.get("code") != expect_code:
                return "failed", {"reason": "wrong-code",
                                  "detail": "busty refused with %r; the corpus expects %r"
                                            % (busty_obs.get("code"), expect_code)}
            # A case that names the sentence it refuses with is a case no rewording
            # can pass: the code says a surface is unimplemented, the phrase says
            # which construct the compiler met, and a build that renamed the
            # diagnostic while keeping the code would otherwise read as coverage.
            message = busty_obs.get("message") or ""
            if expect_phrase and expect_phrase not in message:
                return "failed", {"reason": "wrong-phrase",
                                  "detail": "busty refused with a sentence that does not carry %r: %r"
                                            % (expect_phrase, message), "message": message}
            return "refused", {"code": busty_obs["code"], "message": message}
        if busty_obs["status"] == "ran":
            # A refusal the compiler has outgrown. Not a pass — the corpus is stale
            # and the case wants promoting — but not a failure either.
            if same_output(busty_obs, rustc_obs):
                return "passed", {"promote": True}
            return "failed", {"reason": "mismatch",
                              "detail": "busty now compiles this case and prints %r; rustc prints %r"
                                        % (busty_obs["stdout"], rustc_obs["stdout"])}
        return "failed", {"reason": busty_obs["status"], "detail": busty_obs.get("detail", "")}

    # kind == "error": rustc rejected it with a code, and busty must agree.
    if busty_obs["status"] == "refused":
        if busty_obs.get("code") != expect_code:
            return "failed", {"reason": "wrong-code",
                              "detail": "busty refused with %r; this case expects %r"
                                        % (busty_obs.get("code"), expect_code)}
        # Both compilers refused the program. Where the case records that rustc's
        # code differs, that divergence is the finding: a build that switches
        # compilers still gets refused, so it is not a miscompile, but the codes
        # are not yet conformant and the exemption that carries it must be retired
        # once they are.
        # A case that names rustc's whole list may name a list that does not open
        # with the code it demands of busty: that is rustc's second code not being
        # emitted yet, which is a record rather than a pass nobody can see. It rides
        # on the row (`divergence`) and on `--text`, and it is checked on both sides —
        # rustc must still emit the list and busty must still emit `code` — so
        # closing the gap fails the case until the record is updated. A differing
        # code with no list is still the finding it always was.
        if expected_rustc_codes is not None and expected_rustc_codes[0] != expect_code:
            return "passed", {"divergence": {"rustc": expected_rustc_codes, "busty": [expect_code]}}
        if expected_rustc_code is not None and expected_rustc_code != expect_code:
            return "failed", {"reason": "code-divergence",
                              "detail": "busty refuses with %r and rustc refuses with %r; both reject the "
                                        "program and neither compiles it, but the codes differ"
                                        % (expect_code, rustc_code)}
        return "passed", {}
    if busty_obs["status"] == "ran":
        return "failed", {"reason": "silent-accept",
                          "detail": "busty compiled and ran a program rustc rejects with %r" % expect_code}
    return "failed", {"reason": busty_obs["status"], "detail": busty_obs.get("detail", "")}


def run_case(case, work, bustc):
    crate_dir = stage(case, work)
    rustc_obs = observe(crate_dir, crate_name(case), None)
    busty_obs = observe(crate_dir, crate_name(case), bustc)
    verdict, extra = classify(case["kind"], case["expect_code"], case["expect_stdout"],
                              case["expect_exit"], rustc_obs, busty_obs, case["rustc_code"],
                              case["expect_phrase"], case["rustc_codes"])
    row = {
        "case": case["path"],
        "category": case["category"],
        "kind": case["kind"],
        "verdict": verdict,
        "rustc": {"status": rustc_obs["status"], "code": rustc_obs.get("code"),
                  "codes": rustc_obs.get("codes") or [],
                  "stdout": rustc_obs.get("stdout"), "stdout_sha256": rustc_obs.get("stdout_sha256"),
                  "exit": rustc_obs.get("exit")},
        "busty": {"status": busty_obs["status"], "code": busty_obs.get("code"),
                  "codes": busty_obs.get("codes") or [],
                  "stdout": busty_obs.get("stdout"), "stdout_sha256": busty_obs.get("stdout_sha256"),
                  "exit": busty_obs.get("exit")},
    }
    if extra.get("reason"):
        row["reason"] = extra["reason"]
        row["detail"] = extra.get("detail", "")
    if extra.get("promote"):
        row["promote"] = True
    if extra.get("divergence"):
        row["divergence"] = extra["divergence"]
    if extra.get("code"):
        row["refusal"] = extra["code"]
    if extra.get("message"):
        row["refusal_message"] = extra["message"]
    return row


# --- the artifact -----------------------------------------------------------


def version(cmd):
    try:
        out = subprocess.run(cmd, capture_output=True, text=True)
    except OSError:
        return "absent"
    lines = (out.stdout or out.stderr).strip().splitlines()
    return lines[0].strip() if lines else "absent"


def digest_of(path):
    try:
        with open(path, "rb") as f:
            return hashlib.sha256(f.read()).hexdigest()
    except OSError:
        return None


# Where a compiler's sources live, and the record that says which binary produced a
# verdict. One definition, in `harness/core/identity.py`, shared with
# `scripts/head_to_head.py` and `scripts/check_bar.py`: `cargo` decides what to rebuild
# from mtimes and fingerprints, so an artifact survives a tree it no longer matches, and
# every instrument that answers "which compiler was this?" has to give the same answer.
# The keys and the path spelling are unchanged by the move (`path` is relative to the
# repository when the binary is inside it), so this file's record is byte-identical.
SOURCE_ROOTS = shared_identity.SOURCE_ROOTS


def source_mtimes():
    """Every `.rs` file and manifest under the compiler, with its mtime."""
    return shared_identity.source_mtimes(ROOT)


def binary_identity(bustc):
    """What a verdict was computed by: the binary's path, its md5, when it was
    written, and whether the tree holds a source newer than it.

    The record lives in `harness/core/identity.py`; this is the name this file's callers
    use. Every artifact carries this block and `binary_problems` fails a run whose binary
    is older than its tree — a field only `--text` printed meant the mode CI runs
    (`--gate --shard … --json`) published a verdict about a binary nothing in the record
    named. It is outside `MEASUREMENT`, so a re-run on the same tree does not restamp the
    committed record.
    """
    return shared_identity.binary_identity(bustc, ROOT)


def binary_problems(artifact):
    """The compiler this run was measured by, and whether the tree is newer than it.

    A run that cannot say which binary it used is not a run about a tree, and one whose
    binary is older than a source describes a tree nobody built — the shape a build that
    printed `Finished` leaves behind when cargo restored an artifact instead of producing
    one. `build_manifest.py` refuses that at the producer in CI; this refuses it here, so
    a gate run by hand against a stale target is red rather than green.
    """
    binary = artifact.get("binary")
    if not isinstance(binary, dict) or not binary.get("md5") or not binary.get("written"):
        return ["this run records no `binary` with a path, an md5 and a write time: a verdict is a claim "
                "about a tree, and nothing in the artifact says which compiler measured it"]
    if not binary.get("stale"):
        return []
    return ["%s (md5 %s) was written %s, and %s in this tree is newer: a build that printed `Finished` can "
            "leave a binary older than the sources, and a verdict from it describes a tree nobody built. "
            "Rebuild it (`cd compiler && cargo build -p busty-driver --bin bustc`) and re-run"
            % (binary.get("path"), binary.get("md5"), binary.get("written"),
               binary.get("newest_source"))]


def gate_of(floor, totals, rows=(), floor_path=FLOOR, tight=False):
    """The floor, applied to one run's totals and to the rows behind them.

    `min_cases` and `min_passed` are minima. A branch that adds a case or fixes one
    therefore edits no line here, which is the point: two branches that each grow
    the corpus used to write the same two lines of this file and conflict by
    construction. The rungs rise in the scheduled writer, which measures master and
    writes both files in one commit, and `tight` is that writer asserting it left no
    slack behind rather than that a minimum happened to be met.

    `failed_exempt` names a case *and the reason it fails for*, so the exemption
    covers the defect it was written for and nothing else: a miscompile, a crash or
    a stale case that lands on the same file still fails the gate. An exemption
    whose case stops failing — or starts failing for another reason — fails the gate
    too, so the bug budget can only be paid down. A `refuse` case the compiler has
    outgrown is the same kind of debt: it passes now, so the corpus must promote it
    and the floor must rise.

    `refused_exempt` does the same for a case the corpus declares `pass` and this
    build refuses: such a row lands in the refused tally, which no floor reads, so a
    case written against a surface that does not exist yet would be born dead and
    the gate would stay green. Each entry names the case and the surface it waits
    on, and an entry whose case starts passing is stale and fails the gate.
    """
    reasons = []
    what = _label(floor_path, "conformance/floor.json")
    min_cases, min_passed = floor.get("min_cases"), floor.get("min_passed")
    # A floor that does not state its rungs is not a floor: it would pass whatever
    # ran, including nothing.
    if not isinstance(min_cases, int):
        reasons.append("%s declares no integer `min_cases`, so a shrunken corpus would pass" % what)
    elif totals["cases"] < min_cases:
        reasons.append("the corpus holds %d cases and the floor is %d: it shrank" % (totals["cases"], min_cases))
    if not isinstance(min_passed, int):
        reasons.append("%s declares no integer `min_passed`, so a regression would pass" % what)
    elif totals["passed"] < min_passed:
        reasons.append("%d cases pass and the floor is %d" % (totals["passed"], min_passed))
    # Both rungs are minima, so a branch that adds a case edits no line here and two
    # such branches touch nothing in common. The slack a minimum allows is not
    # silent: it is published in the block and in the artifact, and the scheduled
    # writer -- the only raiser -- leaves none behind. `tight` is the writer's own
    # assertion that it did, and it is the only mode that still demands an exact
    # count, because only the writer is able to make one true.
    if tight:
        if isinstance(min_cases, int) and totals["cases"] > min_cases:
            reasons.append("the corpus holds %d cases and the floor is %d: the writer raises `min_cases` to %d in "
                           "the same write" % (totals["cases"], min_cases, totals["cases"]))
        if isinstance(min_passed, int) and totals["passed"] > min_passed:
            reasons.append("%d cases pass and the floor is %d: the writer raises `min_passed` to %d in the same "
                           "write" % (totals["passed"], min_passed, totals["passed"]))

    normalized = []
    for row in rows or []:
        if not isinstance(row, dict):
            row = {"case": row, "verdict": "failed", "reason": None}
        elif "verdict" not in row:
            row = dict(row, verdict="failed")
        normalized.append(row)
    rows = normalized
    exempt = {}
    for entry in floor.get("failed_exempt") or []:
        if isinstance(entry, dict):
            exempt[entry["case"]] = entry.get("reason")
        else:
            exempt[entry] = False
    failed = {row["case"]: row.get("reason") for row in rows if row.get("verdict") == "failed"}
    for case in sorted(failed):
        if case not in exempt:
            reasons.append("%s fails (%s) and the floor exempts no failure of that case" % (case, failed[case]))
        elif not exempt[case]:
            reasons.append("%s is exempted with no reason, so the exemption covers every failure of it: name the "
                           "reason it may fail for" % case)
        elif failed[case] != exempt[case]:
            reasons.append("%s fails as %r and the exemption covers only %r" % (case, failed[case], exempt[case]))
    for case in sorted(set(exempt) - set(failed)):
        reasons.append("the exemption for %s is stale: it does not fail as %r now, so remove the entry and "
                       "either raise `min_passed` or fix the record" % (case, exempt[case]))
    for row in rows:
        if row.get("promote"):
            reasons.append(promotion_reason(row["case"]))

    allowed = {}
    for entry in floor.get("refused_exempt") or []:
        if isinstance(entry, dict):
            allowed[entry["case"]] = (entry.get("code"), entry.get("phrase"), entry.get("reason"))
        else:
            allowed[entry] = (None, None, None)
    born_dead = {row["case"]: (row.get("refusal") or "no code", row.get("refusal_message") or "")
                 for row in rows if row.get("kind") == "pass" and row.get("verdict") == "refused"}
    for case in sorted(born_dead):
        code_seen, message = born_dead[case]
        if case not in allowed:
            reasons.append("%s declares `pass` and this build refuses it (%s): a case written against a surface "
                           "that does not exist yet can never fail, so name it in `refused_exempt` with the "
                           "surface it waits on or make it a `refuse` case" % (case, code_seen))
            continue
        code, phrase, why = allowed[case]
        if not why or not code or not phrase:
            reasons.append("%s is refused-exempted without a code, a phrase and a surface, so the exemption "
                           "covers every refusal of it: name what it waits on" % case)
        elif code != code_seen:
            reasons.append("%s refuses as %r and its exemption covers only %r: a different refusal of the same "
                           "case is a different defect" % (case, code_seen, code))
        elif phrase not in message:
            reasons.append("%s refuses with %r and its exemption names %r: the case is failing for something "
                           "other than the surface the exemption covers" % (case, message, phrase))
    for case in sorted(set(allowed) - set(born_dead)):
        reasons.append("the refusal exemption for %s is stale: it is no longer a `pass` case this build refuses, "
                       "so remove the entry and raise `min_passed`" % case)
    slack = {"cases": (totals["cases"] - min_cases) if isinstance(min_cases, int) else None,
             "passed": (totals["passed"] - min_passed) if isinstance(min_passed, int) else None}
    return {"min_cases": min_cases, "min_passed": min_passed, "slack": slack, "tight": bool(tight),
            "failed_exempt": sorted(exempt), "refused_exempt": sorted(allowed),
            "ok": not reasons, "reasons": reasons}


def require_artifact(artifact, artifact_path=ARTIFACT):
    """The committed scoreboard has to hold rows before anything reads them."""
    label = _label(artifact_path, "conformance/scoreboard.json")
    totals = artifact.get("totals")
    if not isinstance(totals, dict) or not isinstance(totals.get("cases"), int) or totals["cases"] < 1:
        raise NoArtifact("%s records no case: a scoreboard of nothing is not a result" % label)
    for field in ("cases", "passed", "refused", "failed", "passed_behaviour", "passed_diagnostic",
                  "passed_promoted"):
        if not isinstance(totals.get(field), int) or totals[field] < 0:
            raise NoArtifact("%s's totals carry no integer `%s`: %r" % (label, field, totals.get(field)))
    gate = artifact.get("gate")
    if not isinstance(gate, dict) or not isinstance(gate.get("min_cases"), int) \
            or not isinstance(gate.get("min_passed"), int) or not isinstance(gate.get("ok"), bool) \
            or not isinstance(gate.get("failed_exempt"), list) \
            or not all(isinstance(case, str) and case for case in gate.get("failed_exempt")):
        raise NoArtifact("%s carries no `gate` block with two integer rungs, an `ok` "
                         "and an exemption list: %r" % (label, gate))
    if not isinstance(artifact.get("cases"), list) or not artifact["cases"]:
        raise NoArtifact("%s carries no case row: a scoreboard of nothing is not a result" % label)
    subject, compilers, categories = artifact.get("subject"), artifact.get("compilers"), artifact.get("categories")
    if not isinstance(subject, dict) or not isinstance(subject.get("cases"), int) \
            or not isinstance(subject.get("sha256"), str) or not isinstance(subject.get("corpus"), str) \
            or not subject.get("corpus"):
        raise NoArtifact("%s carries no `subject` with a corpus path, a case count and a "
                         "digest: %r" % (label, subject))
    if not isinstance(compilers, dict) or not isinstance(compilers.get("rustc"), str) \
            or not isinstance(compilers.get("bustc"), str):
        raise NoArtifact("%s carries no `compilers` block naming rustc and bustc: %r"
                         % (label, compilers))
    if not isinstance(categories, list) or not categories:
        raise NoArtifact("%s carries no `categories` table: %r" % (label, categories))
    for row in categories:
        if not isinstance(row, dict) or not isinstance(row.get("category"), str) \
                or not all(isinstance(row.get(field), int) for field in ("cases",) + VERDICTS):
            raise NoArtifact("%s carries a category row that is not one: %r" % (label, row))
    for row in artifact["cases"]:
        if not isinstance(row, dict) or not all(isinstance(row.get(key), str) and row.get(key)
                                                for key in ("case", "verdict", "kind", "category")):
            raise NoArtifact("%s carries a row that is not a case row: %r" % (label, row))
        if row["verdict"] not in VERDICTS:
            raise NoArtifact("%s carries a row with verdict %r" % (label, row["verdict"]))
        if row["kind"] not in KINDS:
            raise NoArtifact("%s carries a row with kind %r" % (label, row["kind"]))
        for side in ("rustc", "busty"):
            if not isinstance(row.get(side), dict) or not isinstance((row.get(side) or {}).get("status"), str):
                raise NoArtifact("%s carries a row whose `%s` is not an observation: %r"
                                 % (label, side, row.get(side)))
    return artifact


def failing_cases(artifact):
    return [row for row in artifact.get("cases") or [] if row["verdict"] == "failed"]


def derive_totals(rows):
    """The totals a set of rows implies, including the two kinds of pass."""
    totals = {"cases": len(rows)}
    for verdict in VERDICTS:
        totals[verdict] = sum(1 for row in rows if row["verdict"] == verdict)
    totals["passed_behaviour"] = sum(1 for row in rows
                                     if row["verdict"] == "passed" and row["kind"] == "pass")
    totals["passed_diagnostic"] = sum(1 for row in rows
                                      if row["verdict"] == "passed" and row["kind"] == "error")
    totals["passed_promoted"] = sum(1 for row in rows
                                    if row["verdict"] == "passed" and row["kind"] == "refuse")
    return totals


def derive_categories(rows):
    categories = []
    for category in sorted({row["category"] for row in rows}):
        members = [row for row in rows if row["category"] == category]
        categories.append({"category": category, "cases": len(members), **{
            verdict: sum(1 for row in members if row["verdict"] == verdict) for verdict in VERDICTS}})
    return categories


def subject_path(bustc):
    """The compiler under test: an absolute path to a file that is there.

    `cargo` is run inside each staged crate, so the path reaches the build through
    `RUSTC=` from a directory that is not the caller's. A relative path names
    nothing there, the build fails with no diagnostic code, and every case reads
    `nocode` — a broken invocation wearing the shape of a broken compiler, which is
    how two jobs of one campaign measured nothing and stayed green. So a relative
    path is refused by name instead of resolved against a directory the compiler
    never runs in.
    """
    if not os.path.isabs(bustc):
        raise NoSubject("%r is a relative path: the rig runs `cargo` inside each staged crate, so a relative "
                        "`--bustc` names no file there and every case would read `nocode`. Pass an absolute path, "
                        "e.g. %s" % (bustc, os.path.join(ROOT, "compiler", "target", "debug", "bustc")))
    if not os.path.exists(bustc):
        raise NoSubject("no bustc at %s: build it with `cargo build --manifest-path compiler/Cargo.toml "
                        "-p busty-driver --bin bustc` — a gate that skips is not a gate"
                        % _label(bustc, "compiler/target/debug/bustc"))
    ensure_proc_macro_host(bustc)
    return bustc


def ensure_proc_macro_host(bustc):
    """The host the compiler spawns to expand a proc macro, built beside it.

    A `--crate-type proc-macro` build is compiled by `bustc` and then *expanded*
    through `busty-macro-host`, a second binary the compiler looks for beside its own
    (and one directory above). The gate's build step produces only `bustc`, so a case
    whose dependency is `proc-macro = true` would read as a compiler refusal — the
    right refusal, `the proc-macro host binary is not where the compiler looked` — on
    a machine where nothing was wrong with the compiler. That is a missing build
    product wearing the shape of a broken tree, so it is built here, once, into the
    target directory that compiler lives in, in the profile it was built in. This is
    the `cargo build` the host's own tests already run on demand.
    """
    beside = os.path.dirname(os.path.abspath(bustc))
    for directory in (beside, os.path.dirname(beside)):
        if os.path.isfile(os.path.join(directory, "busty-macro-host")):
            return
    workspace = os.path.join(ROOT, "compiler")
    release = os.path.basename(beside) == "release"
    command = ["cargo", "build", "--quiet", "-p", "busty-macro-host",
               "--target-dir", os.path.dirname(beside)]
    if release:
        command.insert(3, "--release")
    build = subprocess.run(command, cwd=workspace, capture_output=True, text=True)
    if build.returncode != 0 or not os.path.isfile(os.path.join(beside, "busty-macro-host")):
        raise NoSubject(
            "the proc-macro host was missing beside %s and building it failed (%s in %s): a case whose "
            "dependency is `proc-macro = true` is expanded through that binary, and a gate that cannot "
            "build it would report the compiler refusing a surface it implements.\n%s"
            % (_label(bustc, "compiler/target/debug/bustc"), " ".join(command), repo_path(workspace),
               (build.stdout + build.stderr).strip()))


def parse_shard(text):
    """`K/N` as `(K, N)`, or a refusal naming the shape the caller wrote."""
    try:
        index, count = (int(part) for part in str(text).split("/"))
    except ValueError:
        raise NoSubject("`--shard %s` is not a shard of a run: it is `K/N`, two integers" % text)
    if count < 1 or not 0 <= index < count:
        raise NoSubject("`--shard %s` names no shard: the index is 0..%d for %d shards"
                        % (text, count - 1, count))
    return index, count


def shard_of(cases, index, count):
    """One shard's cases, and the categories it holds.

    Whole categories go to a shard, largest first into the emptiest shard, so a
    slice's own category table is the set of categories it declares rather than a
    fraction of each one, and the shards' case counts stay within one category of
    each other. The rule is deterministic in the corpus alone: two processes given
    the same corpus and the same `N` agree on every shard, which is what lets the
    union refuse a gap instead of guessing one.
    """
    sizes = {}
    for case in cases:
        sizes[case["category"]] = sizes.get(case["category"], 0) + 1
    holdings = [[] for _ in range(count)]
    totals = [0] * count
    for category in sorted(sizes, key=lambda name: (-sizes[name], name)):
        at = totals.index(min(totals))
        holdings[at].append(category)
        totals[at] += sizes[category]
    mine = set(holdings[index])
    return [case for case in cases if case["category"] in mine], sorted(mine)


def measure(corpus=CORPUS, bustc=BUSTC, shard=None):
    # Both limits are read before anything is staged, so a typo in one costs nothing
    # rather than 62 cargo invocations before the message arrives.
    _seconds("CONFORMANCE_BUILD_TIMEOUT_S", 180)
    _count("CONFORMANCE_BUILD_ATTEMPTS", BUILD_ATTEMPTS)
    _seconds("CONFORMANCE_RUN_TIMEOUT_S", 20)
    # The corpus is read before the compiler is looked for: an empty corpus is the
    # failure the rules name first, and it must be reported as that even on a
    # machine where nothing has been built yet.
    cases, corpus_digest = load_corpus(corpus)
    if not cases:
        raise NoSubject("%s holds no case: an empty corpus is not a corpus that passed"
                        % repo_path(corpus))
    shard_block = None
    if shard is not None:
        cases, categories = shard_of(cases, shard[0], shard[1])
        if not cases:
            raise NoSubject("shard %d of %d holds no case: the corpus is smaller than the split"
                            % shard)
        shard_block = {"index": shard[0], "count": shard[1], "cases": len(cases),
                       "categories": categories}
    bustc = subject_path(bustc)
    with tempfile.TemporaryDirectory(prefix="conformance-") as work:
        started = time.time()
        rows = [run_case(case, work, bustc) for case in cases]
        elapsed = time.time() - started

    # Two ways to pass, and the prose has to say which: a `pass` case agrees on the
    # bytes its binary writes, an `error` case agrees on refusing the program with
    # rustc's own code. Only the first is a program that runs.
    rows = sorted(rows, key=lambda row: row["case"])
    totals = derive_totals(rows)
    categories = derive_categories(rows)
    probe = version([bustc, "-vV"]).splitlines()
    artifact = {
        "tool": "scripts/conformance.py",
        "interface": "cargo build with RUSTC naming bustc, then run both binaries",
        "subject": {
            "corpus": repo_path(corpus),
            "cases": len(cases),
            "sha256": corpus_digest,
        },
        "compilers": {
            "rustc": version(["rustc", "--version"]),
            "cargo": version(["cargo", "--version"]),
            "bustc": probe[0] if probe else "absent",
            "bustc_sha256": (digest_of(bustc) or "absent")[:16],
        },
        "host": platform.node(),
        "binary": binary_identity(bustc),
        "measured_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "run_s": round(elapsed, 1),
        "totals": totals,
        "categories": categories,
        "cases": rows,
        "notes": NOTES,
    }
    if shard_block is not None:
        # Which shard this record is, and what a union owes it: the split it was
        # taken under, the categories it holds, and no verdict about a floor.
        artifact["shard"] = shard_block
    return artifact


# The artifact's own sentence about how to read it. A published field, so `check()`
# compares it to this rather than trusting whatever the file carries.
NOTES = (
    "stdout is compared byte for byte and rendered here with backslash escapes; `exit` is the status the "
    "program's binary reports — an exit code, or the negative number a run reports for a signal, `-6` for "
    "`SIGABRT`. `refused` means busty stopped with `BUSTY002` (the surface is not implemented) and emitted nothing, "
    "so nothing was claimed about its behaviour; for a `pass` case a refusal under any other code is `failed`, "
    "while an `error` case's whole demand is that the program be refused. `failed` is a bug in one of the two "
    "compilers or a stale case — `reason` says which, and `corpus-invalid` is a defect in this corpus rather "
    "than in busty.")


# --- the page ---------------------------------------------------------------


def _plural(count, singular, plural=None):
    """`n singular` or `n plural`, so a count of one does not read `1 cases`."""
    return singular if count == 1 else (plural or singular + "s")


def _passes_sentence(totals):
    """The passes, split, and the arithmetic that has to add up.

    A promoted refusal is a pass the gate refuses to accept, so it is neither of the
    two kinds that count; saying "the passes are of two kinds" and then printing two
    numbers that do not add to the total was what a promoted row rendered.
    """
    counted = totals["passed_behaviour"] + totals["passed_diagnostic"]
    promoted = totals.get("passed_promoted") or 0
    if not promoted:
        return ("The %d passes are of two kinds: %d are programs that wrote the bytes rustc's binary wrote, "
                "and %d are invalid programs both compilers refused with the same code — a refusal is never "
                "counted as a pass of a program that must run."
                % (totals["passed"], totals["passed_behaviour"], totals["passed_diagnostic"]))
    if promoted == 1:
        tail = ("and 1 is a refusal the compiler has outgrown, which counts as a pass and fails the gate until "
                "it is promoted.")
    else:
        tail = ("and %d are refusals the compiler has outgrown, which count as passes and fail the gate until "
                "they are promoted." % promoted)
    return ("Of the %d passes, %d are of the two kinds that count — %d programs that wrote the bytes rustc's "
            "binary wrote and %d invalid programs both compilers refused with the same code — %s"
            % (totals["passed"], counted, totals["passed_behaviour"], totals["passed_diagnostic"], tail))


def render(artifact):
    """The block, character for character, from the artifact alone."""
    totals = artifact["totals"]
    subject = artifact["subject"]
    lines = []
    lines.append("### Conformance: does busty produce the program rustc does?")
    lines.append("")
    lines.extend(textwrap.wrap(
        "Each case is one crate, built twice — once with the system rustc and once with `bustc` behind "
        "`RUSTC=` — and the two executables are run and compared byte for byte on stdout and on the status "
        "each exits or is killed with. "
        "A case that busty refuses under `BUSTY002`, the code for a surface not implemented yet, is counted "
        "`refused`: a result, not a failure. A `pass` case that busty compiles into a different program, "
        "crashes on, or refuses under any other code — `BUSTY001` and a compiler error code included — is "
        "`failed`, a bug; an `error` case is the one place a refusal is a pass, because rejection is what it "
        "asks for. "
        "Of %d %s, %d %s, %d %s and %d %s. %s The floor is a minimum of %d %s passing of %d %s in the "
        "corpus, and this run sits %d %s and %d %s above those rungs; the corpus cannot shrink, and the "
        "scheduled writer raises the rungs to what master measures, so a branch that adds a case states no "
        "count and edits no line of the floor."
        % (totals["cases"], _plural(totals["cases"], "case"),
           totals["passed"], _plural(totals["passed"], "passes", "pass"),
           totals["refused"], "is a refusal" if totals["refused"] == 1 else "are refusals",
           totals["failed"], _plural(totals["failed"], "fails", "fail"),
           _passes_sentence(totals),
           artifact["gate"]["min_passed"], _plural(artifact["gate"]["min_passed"], "case"),
           artifact["gate"]["min_cases"], _plural(artifact["gate"]["min_cases"], "case"),
           (artifact["gate"].get("slack") or {}).get("passed") or 0,
           _plural((artifact["gate"].get("slack") or {}).get("passed") or 0, "passes", "pass"),
           (artifact["gate"].get("slack") or {}).get("cases") or 0,
           _plural((artifact["gate"].get("slack") or {}).get("cases") or 0, "case")),
        width=100))
    lines.append("")
    lines.append("| category | cases | passed | refused | failed |")
    lines.append("|---|---:|---:|---:|---:|")
    for row in artifact["categories"]:
        lines.append("| %s | %d | %d | %d | %d |" % (
            row["category"], row["cases"], row["passed"], row["refused"], row["failed"]))
    lines.append("| **total** | **%d** | **%d** | **%d** | **%d** |" % (
        totals["cases"], totals["passed"], totals["refused"], totals["failed"]))
    lines.append("")
    exempt = artifact["gate"].get("failed_exempt") or []
    if exempt:
        one = len(exempt) == 1
        lines.extend(textwrap.wrap(
            "The floor exempts %d named failure%s, and only while %s %s *for the reason named with %s*: %s. "
            "Every other failure fails the gate, and so does an exemption whose case stops failing or starts "
            "failing another way."
            % (len(exempt), "" if one else "s", "it" if one else "they", "fails" if one else "fail",
               "it" if one else "them",
               ", ".join("`%s`" % case for case in exempt)), width=100))
        lines.append("")
    lines.extend(textwrap.wrap(
        "The corpus is `%s` at sha256 `%s`, %d cases — one file each, or a directory of files for a crate with "
        "modules: a header naming the behaviour the case demands, then the source. This scoreboard was written "
        "with `bustc` (which answers `%s`) against `%s`; "
        "the gate re-derives every case against whichever rustc it runs on and names a different reference in "
        "its own output rather than trusting the one recorded here. Re-derived by "
        "`./scripts/conformance.py` from `conformance/scoreboard.json` — which a run writes and `--check` re-derives "
        "every figure above from, so no figure here is typed."
        % (subject["corpus"], subject["sha256"][:16], subject["cases"],
           artifact["compilers"]["bustc"], artifact["compilers"]["rustc"]), width=100))
    return "\n".join(lines)


# What an artifact records *about the corpus and the compiler*, as opposed to about
# the run: two runs on two quiet hosts that measured the same thing agree on exactly
# these and differ on the rest (`host`, `measured_at`, `run_s`, `notes`, the `gate`
# block and this module's own `changed` key, which the writer adds and the committed
# file may not have).
MEASUREMENT = ("tool", "interface", "subject", "compilers", "totals", "categories", "cases")


def same_measurement(left, right):
    """Two artifacts that measured the same thing.

    The writer runs hourly and measures the same corpus, so without this it would
    restamp the file every hour and commit a change nobody asked for, twenty-four
    times a day. `changed` in the writer's output is this comparison, and the job
    reverts the files when it is false. The fields are named rather than the volatile
    ones excluded: an allowlist cannot accidentally swallow a field somebody adds to
    the artifact later, which is how the first version of this never returned true.
    """
    if not isinstance(left, dict) or not isinstance(right, dict):
        return False

    def pick(document):
        taken = {key: document.get(key) for key in MEASUREMENT}
        # `detail` is diagnostic prose and can name the scratch path a case built in,
        # which is a property of the run: a case that reports one must not make the
        # writer commit every hour on its account.
        rows = taken.get("cases")
        if isinstance(rows, list):
            taken["cases"] = [{key: value for key, value in row.items() if key != "detail"}
                              if isinstance(row, dict) else row for row in rows]
        return taken

    return pick(left) == pick(right)


def raise_floor(floor, totals):
    """The floor with its rungs raised to what this run measured, and never lowered.

    Raising is the writer's act and the writer is the only process that runs it, so
    a branch that grows the corpus never touches `conformance/floor.json` and two
    such branches touch nothing in common. Lowering is left alone here: a corpus
    that genuinely shrank is a decision with a diff of its own, and the floor falls
    only in the commit that says so.
    """
    raised = dict(floor)
    raised["min_cases"] = max(int(floor["min_cases"]), int(totals["cases"]))
    raised["min_passed"] = max(int(floor["min_passed"]), int(totals["passed"]))
    return raised


def retire_dead_exemptions(floor, rows):
    """The floor with every exemption this run proved dead removed, and the list of them.

    `gate_of` refuses a stale exemption — a `failed_exempt` whose case no longer fails,
    a `refused_exempt` whose case this build no longer refuses — and asks for the entry
    to be removed beside the `min_passed` raise. The writer is the only actor that can
    do either, and it is the process holding the evidence: it measured the rows the
    entry has become a false statement about. Asked of the gate alone that is a loop,
    because the landing which makes an exempted case pass reddens the write that would
    raise the rung over it — `derive` run 49845400007 measured master for twelve
    minutes and exited 2 with this as its only reason, and every later run would
    refuse the same entry.

    Only this run's own rows can kill an entry, and only in the direction the gate
    already names as stale: a case this run measured and no longer refuses (or fails).
    An entry whose case this run did not measure at all is left alone — an absent case
    is a corpus decision for a person, not something a measurement retired — and an
    entry whose case still refuses, or refuses differently, stays for `gate_of` to
    refuse as before. Retirement only ever tightens the floor: the case has to pass
    now, and the write raises `min_passed` over it in the same commit.
    """
    measured = {row["case"] for row in rows if isinstance(row, dict) and row.get("case")}
    alive = {"refused_exempt": {row["case"] for row in rows
                                if isinstance(row, dict) and row.get("kind") == "pass"
                                and row.get("verdict") == "refused"},
             "failed_exempt": {row["case"] for row in rows
                               if isinstance(row, dict) and row.get("verdict") == "failed"}}
    out = dict(floor)
    retired = []
    for key, still in sorted(alive.items()):
        kept, dead = [], []
        for entry in floor.get(key) or []:
            case = entry.get("case") if isinstance(entry, dict) else entry
            if case in measured and case not in still:
                dead.append(case)
            else:
                kept.append(entry)
        if dead:
            out[key] = kept
            retired.extend("%s: %s" % (key, case) for case in dead)
    return out, retired


def write_floor(floor, path):
    """Write the floor beside its target and move it into place."""
    tmp = "%s.tmp-%d" % (path, os.getpid())
    try:
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(floor, f, indent=2)
            f.write("\n")
        os.replace(tmp, path)
    except OSError as e:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        return ["cannot write %s: %s" % (_label(path, "conformance/floor.json"), e)]
    return None


def rewrite_promoted_case(path, stdout, exit_code):
    """Flip a case's header from the `refuse` row it is to the `pass` row it now is.

    Only the keys that describe the demand move: `kind` becomes `pass`, `code` and
    `phrase` go (a pass row has neither), and `stdout`/`exit` become what `rustc`
    actually printed and returned in this run. Everything else -- the prose above
    the header and the source below `// ---` -- is left byte for byte, because a
    promotion is a statement about the compiler and not a licence to rewrite the
    case.
    """
    with open(path, encoding="utf-8") as f:
        text = f.read()
    lines = text.splitlines(keepends=True)
    end = next((i for i, line in enumerate(lines) if line.strip() == "// ---"), None)
    if end is None:
        raise CaseError("%s: no `// ---` line, so there is no header to promote" % path)
    wanted = {"kind": 'kind = "pass"', "stdout": "stdout = " + json.dumps(stdout),
              "exit": "exit = %d" % exit_code}
    seen = set()
    out = []
    for line in lines[:end]:
        stripped = line.strip()
        content = stripped[2:].strip() if stripped.startswith("//") else ""
        key = content.partition("=")[0].strip() if "=" in content else ""
        # `phrase` pins a refusal's sentence and a `pass` case may not carry one, so
        # a promoted row that had one would fail to parse: the demand keys go with
        # the kind that demanded them.
        if key in ("code", "phrase"):
            continue
        if key in wanted:
            seen.add(key)
            out.append("// %s\n" % wanted[key])
            continue
        out.append(line)
    for key in ("kind", "stdout", "exit"):
        if key not in seen:
            raise CaseError("%s has no `%s` line to promote: a `refuse` row states one" % (path, key))
    out.extend(lines[end:])
    rewritten = "".join(out)
    with open(path, "w", encoding="utf-8") as f:
        f.write(rewritten)
    return rewritten


def promote_outgrown(artifact, root=ROOT, corpus=None):
    """Promote every `refuse` row this run found compiling and matching rustc.

    A `refuse` row the compiler outgrew is debt, not a result: the corpus says the surface
    is missing and the run says it is there, byte for byte. `--write` used to refuse the
    whole artifact over it, which meant that on a master whose compiler had just outgrown
    a row nothing but a person could leave that state -- three times in one morning. The
    writer is the process that found the row, holds the observation, and is the only one
    that raises `min_passed` in the same commit, so it performs the promotion here and the
    case file joins the change set.

    A row that stopped *matching* rustc is not promoted: `verdict()` only marks `promote`
    when the two arms agree, and everything else stays a failure for a person to resolve.

    A promotion rewrites a case file, so the corpus is no longer the one `measure()` read,
    and the writer's own freshness check then refused the write over the digest it had
    just changed -- a standing loop, because the only act that repairs the record is the
    write that refuses (derive run 50038217178: disk 2fcd8f3c, artifact df4454be, 2273
    cases). `corpus` is the writer's answer to that and nothing more: the artifact's
    subject is re-read after the promotions and published as the corpus the commit
    carries, and a path that changed for any reason other than this run's promotions -- a
    landing that moved the corpus underneath the measurement -- is refused by name rather
    than published under a digest that would hide it.
    """
    wanted = [row for row in artifact.get("cases") or [] if row.get("promote")]
    if not wanted:
        return []
    before = {}
    if corpus is not None:
        before = {case["path"]: case["file_sha256"] for case in load_corpus(corpus)[0]}
    promoted = []
    wrote = {}
    for row in wanted:
        observation = row.get("rustc") or {}
        if observation.get("status") != "ran":
            continue
        path = os.path.join(root, row["case"])
        wrote[row["case"]] = rewrite_promoted_case(path, observation.get("stdout") or "",
                                                  observation.get("exit") or 0)
        row["kind"] = "pass"
        row.pop("promote", None)
        promoted.append(row["case"])
    if promoted:
        record_promotions(root, promoted)
        artifact["promoted"] = promoted
        artifact["totals"] = derive_totals(artifact["cases"])
        artifact["categories"] = derive_categories(artifact["cases"])
        if corpus is not None:
            cases, digest = load_corpus(corpus)
            after = {case["path"]: case["file_sha256"] for case in cases}
            touched = {path for path in set(before) | set(after) if before.get(path) != after.get(path)}
            strays = sorted(touched - set(promoted))
            for case, text in wrote.items():
                with open(os.path.join(root, case), encoding="utf-8") as f:
                    if f.read() != text:
                        strays.append(case)
            if strays:
                raise CaseError("%s %s changed under this write and this run did not promote %s: the corpus "
                                "on disk is not the one this run measured, so the record it would publish "
                                "describes another tree -- re-run when master is still"
                                % (_plural(len(strays), "case"), "has" if len(strays) == 1 else "have",
                                   "it" if len(strays) == 1 else "them"))
            artifact["subject"] = dict(artifact["subject"], cases=len(cases), sha256=digest)
    return promoted


PROMOTIONS = os.path.join("compiler", "corpus", "promotions.tsv")


def record_promotions(root, promoted):
    """Append this run's promotions to the corpus record, once each.

    The record is the writer's because a branch that appends to it conflicts with every
    other branch that did: GitHub computes a pull request's mergeability without running a
    custom merge driver, so `merge=union` cannot save a shared line. A branch promotes a
    case by flipping its header and says why in its commit; the row -- and the
    `min_passed` raise over it -- is written here, on master.
    """
    path = os.path.join(root, PROMOTIONS)
    try:
        with open(path, encoding="utf-8") as f:
            text = f.read()
    except OSError:
        text = ""
    recorded = {line.split("\t")[0].strip() for line in text.splitlines()
                if line.strip() and not line.strip().startswith("#")}
    missing = [case for case in promoted if case not in recorded]
    if not missing:
        return
    if text and not text.endswith("\n"):
        text += "\n"
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text + "".join("%s\tnow_passes\n" % case for case in missing))


def persist(artifact, page_path, artifact_path, corpus=CORPUS, floor=None):
    """Write the artifact and the block, and only once the page is proved to re-derive.

    Both files are replaced together or neither is: a page the check would reject
    must not cost the committed scoreboard its rows, which is the state a `--write`
    over a moved renderer used to leave behind.
    """
    try:
        with open(page_path, encoding="utf-8") as f:
            page = f.read()
    except OSError as e:
        return ["%s cannot be read: %s" % (_label(page_path, "README.md"), e)]
    rendered = page_with(page, render(artifact))
    if rendered is None:
        return ["%s has no conformance block to write into" % _label(page_path, "README.md")]
    problems = check(rendered, artifact, corpus, floor, page_path)
    if problems:
        return problems
    os.makedirs(os.path.dirname(artifact_path) or ".", exist_ok=True)
    # Both files are written beside their targets and moved into place together, so
    # a page that cannot be replaced cannot leave the artifact describing a block the
    # page does not show.
    page_tmp = "%s.tmp-%d" % (page_path, os.getpid())
    artifact_tmp = "%s.tmp-%d" % (artifact_path, os.getpid())
    restored = ""
    try:
        with open(page_tmp, "w", encoding="utf-8") as f:
            f.write(rendered)
        write_artifact(artifact, artifact_tmp)
        # The page moves first: if the artifact's rename then fails, the page is put
        # back from the text that was in hand, so the pair is the old pair rather than
        # a run's artifact beside a stale page.
        os.replace(page_tmp, page_path)
        try:
            os.replace(artifact_tmp, artifact_path)
        except OSError:
            try:
                with open(page_tmp, "w", encoding="utf-8") as f:
                    f.write(page)
                os.replace(page_tmp, page_path)
                restored = " and %s was put back" % _label(page_path, "README.md")
            except OSError:
                restored = " and %s could not be put back" % _label(page_path, "README.md")
            raise
    except OSError as e:
        for leftover in (page_tmp, artifact_tmp):
            try:
                os.unlink(leftover)
            except OSError:
                pass
        return ["cannot write %s and %s as a pair%s: %s" % (_label(page_path, "README.md"),
                                                            _label(artifact_path, "conformance/scoreboard.json"),
                                                            restored, e)]
    return None


def page_with(page, block):
    start = page.find(BEGIN)
    if start < 0:
        return None
    start += len(BEGIN)
    end = page.find(END, start)
    if end < 0:
        return None
    return page[:start] + "\n\n" + block + "\n\n" + page[end:]


def block_of(page_text, page_path=PAGE):
    start = page_text.find(BEGIN)
    end = page_text.find(END, start)
    if start < 0 or end < 0:
        raise NoSubject("%s has no conformance block" % _label(page_path, "README.md"))
    return start + len(BEGIN), end


def freshness(artifact, corpus=CORPUS):
    """Where the committed record and the corpus on disk disagree.

    Freshness, not truth: a branch that adds a case makes every one of these true
    until the writer measures master, and that is the point of the writer. They are
    compared here so one function produces them, and `check` calls it in the writer's
    mode (`tight`) only.
    """
    problems = []
    names = [row.get("case") for row in artifact.get("cases") or []]
    try:
        cases, digest = load_corpus(corpus)
    except CaseError as e:
        raise NoSubject(str(e))
    if not cases:
        raise NoSubject("the corpus on disk holds no case")
    on_disk = {case["path"] for case in cases}
    in_artifact = set(names)
    for missing in sorted(on_disk - in_artifact):
        problems.append("the corpus holds %s and the artifact has no row for it: re-run `--write`" % missing)
    for extra in sorted(in_artifact - on_disk):
        problems.append("the artifact has a row for %s, which the corpus does not hold: re-run `--write`" % extra)
    published = artifact.get("subject") or {}
    if published.get("corpus") != _label(corpus, "conformance/corpus"):
        problems.append("the artifact names its corpus %r and this check read %r"
                        % (published.get("corpus"), _label(corpus, "conformance/corpus")))
    if published.get("sha256") != digest:
        problems.append("the corpus on disk is sha256 %s and the artifact describes %s: a case was added, "
                        "edited or removed without `--write`" % (digest[:16], str(published.get("sha256"))[:16]))
    if published.get("cases") != len(cases):
        problems.append("the corpus on disk holds %d cases and the artifact describes %s"
                        % (len(cases), published.get("cases")))
    by_case = {case["path"]: case for case in cases}
    for row in artifact.get("cases") or []:
        case = by_case.get(row.get("case"))
        if case is not None and row.get("kind") != case["kind"]:
            problems.append("%s reads `%s` and its case file declares `%s`"
                            % (row.get("case"), row.get("kind"), case["kind"]))
    return problems


def check(page_text, artifact, corpus=CORPUS, floor=None, page_path=PAGE, floor_path=FLOOR, tight=True):
    """Every property the published block claims, against the artifact and the disk.

    `tight` is the writer's mode, as in `compiler_corpus.py`: the committed record has
    to be *this* corpus, because the writer is about to make it so. On a branch the
    record is a measurement of master, at most an hour old, so the corpus-versus-record
    comparisons come back as `stale` rather than as failures — otherwise a branch that
    adds a case has no state that is green, which is the whole class this change
    exists to remove. Everything about the artifact itself is checked in both modes:
    its totals must be its own rows, and the block must be what it renders.
    """
    problems = []
    require_artifact(artifact)
    floor = floor if floor is not None else load_floor()
    # `--corpus` is the caller's argument in both modes. Staleness is the writer's
    # business, so a branch is not held to the record — but a path that names nothing
    # is bad input wherever it is passed, and a mode that skipped the load would answer
    # `--check --corpus /nowhere` with exit 0 and the committed totals.
    try:
        load_corpus(corpus)
    except CaseError as e:
        raise NoSubject(str(e))
    totals = artifact.get("totals") or {}
    if totals.get("cases") != sum(1 for _ in artifact.get("cases") or []):
        problems.append("the artifact's totals say %s cases and it carries %d rows"
                        % (totals.get("cases"), len(artifact.get("cases") or [])))
    names = [row.get("case") for row in artifact.get("cases") or []]
    if len(set(names)) != len(names):
        problems.append("the artifact carries %d rows but only %d distinct cases: a case name is the key every "
                        "gate entry and page row is written under" % (len(names), len(set(names))))
    derived = derive_totals(artifact["cases"])
    for field in ("cases", "passed", "refused", "failed", "passed_behaviour", "passed_diagnostic",
                  "passed_promoted"):
        if totals.get(field) != derived[field]:
            problems.append("the artifact's totals say %s %s and its rows say %d"
                            % (totals.get(field), field, derived[field]))
    if totals.get("passed") != (derived["passed_behaviour"] + derived["passed_diagnostic"]
                                + derived["passed_promoted"]):
        problems.append("the artifact's %s passes are not its %d behaviour + %d diagnostic + %d promoted"
                        % (totals.get("passed"), derived["passed_behaviour"], derived["passed_diagnostic"],
                           derived["passed_promoted"]))
    derived_categories = derive_categories(artifact["cases"])
    if artifact.get("categories") != derived_categories:
        problems.append("the artifact's category table does not re-derive from its rows")
    # The corpus on disk must be the corpus the scoreboard describes, or a case
    # could be deleted and the published fraction would survive it. In the writer's
    # mode that is a failure; on a branch it is staleness, and `main` reports it.
    if artifact.get("notes") != NOTES:
        problems.append("the artifact's `notes` is not the sentence this script publishes: re-run `--write`")
    if tight:
        problems.extend(freshness(artifact, corpus))
    if page_text.count(BEGIN) != 1 or page_text.count(END) != 1:
        problems.append("%s carries %d conformance blocks and %d ends: the block is re-derived once, and a "
                        "second copy is a stale copy that nothing checks"
                        % (_label(page_path, "README.md"), page_text.count(BEGIN), page_text.count(END)))
    block_start, block_end = block_of(page_text, page_path)
    rendered = render(artifact)
    if page_text[block_start:block_end].strip("\n") != rendered:
        problems.append("the conformance block does not re-derive from conformance/scoreboard.json")
    # The floor the block publishes is the floor conformance/floor.json holds: the
    # artifact's own copy of it is compared, not trusted, or a page could print a
    # rung the repository does not have.
    published_gate = artifact.get("gate") or {}
    expected_gate = gate_of(floor, totals, artifact["cases"], floor_path)
    for field in ("min_cases", "min_passed"):
        if published_gate.get(field) != floor.get(field):
            problems.append("the artifact publishes `%s` = %r and %s says %r"
                            % (field, published_gate.get(field), _label(floor_path, "conformance/floor.json"),
                               floor.get(field)))
    if sorted(published_gate.get("failed_exempt") or []) != expected_gate["failed_exempt"]:
        problems.append("the artifact publishes the exemptions %r and %s holds %r"
                        % (sorted(published_gate.get("failed_exempt") or []),
                           _label(floor_path, "conformance/floor.json"), expected_gate["failed_exempt"]))
    if sorted(published_gate.get("refused_exempt") or []) != expected_gate["refused_exempt"]:
        problems.append("the artifact publishes the refusal exemptions %r and %s holds %r"
                        % (sorted(published_gate.get("refused_exempt") or []),
                           _label(floor_path, "conformance/floor.json"), expected_gate["refused_exempt"]))
    if published_gate.get("ok") != expected_gate["ok"]:
        problems.append("the artifact says the floor is %s and re-deriving it from the rows says %s"
                        % ("met" if published_gate.get("ok") else "unmet",
                           "met" if expected_gate["ok"] else "unmet"))
    return problems


def mutations(page_text):
    """Every integer the block publishes, one at a time, moved by one."""
    block_start, block_end = block_of(page_text)
    block = page_text[block_start:block_end]
    out = []
    for match in re.finditer(r"(?<![\w.])\d+(?![\w.])", block):
        moved = str(int(match.group(0)) + 1)
        mutated = page_text[:block_start] + block[:match.start()] + moved + block[match.end():] + page_text[block_end:]
        out.append((match.group(0), moved, mutated))
    return out


# --- the gate ---------------------------------------------------------------


def stale_records(artifact, committed):
    """Where the committed scoreboard is not this run: the writer's own comparison.

    Row by row, not totals: two cases can swap verdicts with the totals unmoved, and a
    row that says the binary printed something it did not is exactly the record a
    reviewer is told to trust over the code.
    """
    problems = []
    if artifact["subject"]["sha256"] != committed.get("subject", {}).get("sha256"):
        problems.append("the corpus is sha256 %s and the committed scoreboard describes %s: re-run `--write`"
                        % (artifact["subject"]["sha256"][:16],
                           str(committed.get("subject", {}).get("sha256"))[:16]))
    live = {row["case"]: row for row in artifact["cases"]}
    recorded = {row["case"]: row for row in committed.get("cases") or []}
    for case in sorted(set(live) | set(recorded)):
        if case not in recorded:
            problems.append("%s is not in the committed scoreboard: re-run `--write`" % case)
        elif case not in live:
            problems.append("%s is in the committed scoreboard and not in the corpus: re-run `--write`" % case)
        elif _row_fingerprint(live[case]) != _row_fingerprint(recorded[case]):
            # Naming the fields, because two 17-field tuples are not a diagnosis, and
            # naming the next step per field, because a row that differs on the
            # reference side is a corpus decision and never a `--write`.
            fields = _row_differences(live[case], recorded[case])
            names = ", ".join("`%s`" % name for name, _, _ in fields)
            if any(name.startswith("rustc.") for name, _, _ in fields):
                problems.append("%s differs from the committed scoreboard on %s: the reference compiler decides "
                                "this case differently here, so the case needs a corpus decision — this is not a "
                                "`--write` decision" % (case, names))
            elif live[case].get("promote"):
                problems.append("%s differs from the committed scoreboard on %s: the compiler compiles this case "
                                "now, so promote it to `pass` and raise `min_passed` in the same commit — "
                                "`--write` cannot clear this" % (case, names))
            else:
                problems.append("%s differs from the committed scoreboard on %s: re-run `--write`" % (case, names))
    # What the block publishes and nothing else re-derives: the corpus digest, its
    # case count, and the two compilers. A committed scoreboard may not claim a
    # compiler the run did not use.
    if artifact["subject"].get("cases") != (committed.get("subject") or {}).get("cases"):
        problems.append("this run's subject is %s cases and the committed scoreboard's is %s: re-run `--write`"
                        % (artifact["subject"].get("cases"), (committed.get("subject") or {}).get("cases")))
    # The compiler under test is built from this commit, so its identity must agree:
    # `RUSTC_COMPAT` and the package version, which move when the compiler does. The
    # binary's sha256 is recorded in `compilers.bustc_sha256` and deliberately not
    # compared — a rebuild on another host is different bytes for the same commit, so
    # comparing it would fail every gate on a runner and demand a `--write` per host,
    # which is the defect the reference rustc string had before round 5.
    # The reference rustc is a record, not a condition: every case's rustc-side
    # expectation is re-derived on every run, and a case where the local rustc no
    # longer does what the corpus says is `corpus-invalid`. A runner whose rustc
    # differs is named in the gate's `reference` output instead of failing here,
    # because the scoreboard is written on one machine and gated on another.
    if (artifact["compilers"] or {}).get("bustc") != (committed.get("compilers") or {}).get("bustc"):
        problems.append("this run used bustc %r and the committed scoreboard records %r: re-run `--write`"
                        % ((artifact["compilers"] or {}).get("bustc"),
                           (committed.get("compilers") or {}).get("bustc")))
    live_gate, recorded_gate = artifact.get("gate") or {}, committed.get("gate") or {}
    # `tight` is which mode produced the block, not what the run did: `gate_of` sets it
    # from `--write --as-writer`, so a written record carries True and a gating run
    # carries False by construction. Comparing it made every writer pass read as a
    # stale row and sent the reader to the floor, when the two blocks agreed on
    # everything a run can observe. Every other key is compared.
    rungs = ("min_cases", "min_passed", "failed_exempt", "refused_exempt")
    differing = sorted(key for key in set(live_gate) | set(recorded_gate) if key != "tight"
                       and live_gate.get(key) != recorded_gate.get(key))
    if differing:
        if any(key in rungs for key in differing):
            problems.append("this run's floor is %r/%r with %d exemption(s) and the committed scoreboard's is "
                            "%r/%r with %d: re-run `--write` after the floor moved"
                            % (live_gate.get("min_passed"), live_gate.get("min_cases"),
                               len(live_gate.get("failed_exempt") or []),
                               recorded_gate.get("min_passed"), recorded_gate.get("min_cases"),
                               len(recorded_gate.get("failed_exempt") or [])))
        elif "ok" in differing and live_gate.get("ok") is False and recorded_gate.get("ok") is True:
            problems.append("this run's `gate` block says ok=%r and the committed scoreboard's says ok=%r for "
                            "the same rungs, so the run stopped meeting `floor.json` rather than the floor "
                            "moving: `--write` records that and does not fix it"
                            % (live_gate.get("ok"), recorded_gate.get("ok")))
        else:
            # Naming the fields, because a reader cannot act on "the gate block differs":
            # `slack` follows the totals, `reasons` follows `ok`, and anything else is a
            # field this run wrote differently from the record.
            problems.append("this run's `gate` block differs from the committed scoreboard's on %s, with the "
                            "rungs and exemptions agreeing: re-run `--write`"
                            % ", ".join("`%s`" % key for key in differing))
    for verdict in ("cases", "passed", "refused", "failed", "passed_behaviour", "passed_diagnostic",
                    "passed_promoted"):
        if artifact["totals"].get(verdict) != (committed.get("totals") or {}).get(verdict):
            problems.append("this run has %s %s and the committed scoreboard says %s: re-run `--write`"
                            % (artifact["totals"].get(verdict), verdict,
                               (committed.get("totals") or {}).get(verdict)))
    if artifact["categories"] != (committed.get("categories") or []):
        problems.append("the committed scoreboard's category table does not match this run: re-run `--write`")
    return problems


def committed_pair_problems(committed, page_text, page_path=PAGE):
    """The published pair on its own: the committed scoreboard against its block.

    This is the one comparison a branch *can* be held to without a corpus run. The
    writer's `fresh` mode asks whether the committed scoreboard is this run, which a
    branch that changes one verdict always fails; this asks only whether the block
    the README publishes is the block the committed artifact renders, and whether
    that artifact's own totals are its own rows. Neither depends on the branch's
    corpus, so neither turns a case into a conflict — and a fabricated scoreboard has
    to be rendered into the block as well, which is a change to the renderer.
    """
    problems = []
    block_start, block_end = block_of(page_text, page_path)
    published = page_text[block_start:block_end].strip()
    rendered = render(committed).strip()
    if published != rendered:
        problems.append("%s publishes a conformance block that %s does not render: the two are written in one "
                        "commit by the writer" % (_label(page_path, "README.md"),
                                                  _label(ARTIFACT, "conformance/scoreboard.json")))
    rows = committed.get("cases") or []
    derived = derive_totals(rows)
    for field in ("cases", "passed", "refused", "failed", "passed_behaviour", "passed_diagnostic",
                  "passed_promoted"):
        if (committed.get("totals") or {}).get(field) != derived[field]:
            problems.append("the committed scoreboard's totals say %s %s and its %d rows say %d"
                            % ((committed.get("totals") or {}).get(field), field, len(rows), derived[field]))
    if committed.get("categories") != derive_categories(rows):
        problems.append("the committed scoreboard's category table is not the one its %d rows derive" % len(rows))
    if (committed.get("subject") or {}).get("cases") != len(rows):
        problems.append("the committed scoreboard's subject is %s cases and it carries %d rows"
                        % ((committed.get("subject") or {}).get("cases"), len(rows)))
    return problems


def unrecorded_cases(artifact, committed):
    """The cases this head measured that the record does not name: the writer's queue.

    A row exists only for a case somebody recorded, so a case with no row is measured
    and then judged by nothing: `regressions()` iterates the record's rows, and
    `gate_of` reads minima the new case can only meet. Naming them is what stops that
    being silent, and *where* they are named is the rule: on master they are a failure
    (`record_covers_corpus` says so), and on a branch they are this list, because a
    branch cannot write the record and the row it owes arrives with the writer.
    """
    recorded = {row.get("case") for row in committed.get("cases") or []}
    return sorted(row.get("case") for row in artifact.get("cases") or [] if row.get("case") not in recorded)


def lost_cases(artifact, committed):
    """The recorded cases this head's corpus does not hold: the anti-shrink direction."""
    live = {row.get("case") for row in artifact.get("cases") or []}
    return sorted(row.get("case") for row in committed.get("cases") or [] if row.get("case") not in live)


def record_covers_corpus(artifact, committed, corpus=CORPUS, ref="origin/master", record=ARTIFACT,
                         on_master=False, writer=None, lag_fails=True):
    """The one rule stated over the *set* of cases rather than over a row.

    Every other rule here is stated over a row: `regressions()` iterates the record's
    rows, and `gate_of` reads two minima with whatever slack the corpus has grown
    into. So a corpus that has outgrown its record is measured, counted and then
    judged by nothing — at the audit of 2026-12-15, 1767 cases against 833 rows, where
    900 new cases could all fail and the gate read `ok`. The holes are one hole: the
    record and the corpus are not the same set. It is deliberately not `min_cases`: a
    minimum is what the writer raises after it records, and this is the comparison
    that makes a writer which never runs visible instead of silent.

    The two directions are not the same rule and are not decided the same way. A case
    **removed** is a decision recorded on master, so every head fails for it —
    shrinking the corpus is what the floor's whole purpose is against. A case
    **added** is a person's work that the writer has not recorded yet, and only a
    branch can be ahead of the record and be right about it: `#1044` failed on nothing
    else once master's record reached exact parity, because a branch may not write
    `conformance/scoreboard.json` and may not raise a rung, so every case-adding pull
    request trailed the record by exactly one and read red. So the excess is
    `on_master`'s failure and nobody else's — master is where the writer raises the
    record, so a record behind master's corpus there is a writer that has not run,
    and on a branch the same cases are named in `unrecorded` as the row the writer
    owes. `on_masters_history` decides which head this is, and it is not a scoping of
    the `--writer` exemption: that exemption admits `capy/derive`'s own pull request,
    which is a branch and is judged like one.

    `lag_fails` is the same split one lane further in: on a `push` to the trunk the
    excess is *reported* rather than failed for, because that lane is not the writer's
    and nothing in it can close the gap — the trunk reddened within minutes of every
    landing, and a red `selftest` on master stopped meaning anything. The direction a
    change set *can* produce keeps failing there: a recorded case the corpus no longer
    holds, a case that failed, and a floor under the record's own census. A pull
    request and an operator's local run keep `lag_fails=True`, which is the behaviour
    a branch already had (the excess is `unrecorded`, which no rule fails).
    """
    problems = []
    name = _label(record, "conformance/scoreboard.json")
    cases = len(artifact.get("cases") or [])
    rows = len(committed.get("cases") or [])
    cases_said = "%d %s" % (cases, "case" if cases == 1 else "cases")
    rows_said = "%d %s" % (rows, "row" if rows == 1 else "rows")
    lost = lost_cases(artifact, committed)
    if lost:
        one = len(lost) == 1
        problems.append("the corpus at %s holds %s and %s on %s records %s: the record names %d %s the corpus does "
                        "not hold (%s), so a case was deleted while the record that counts it stayed — a case is "
                        "deleted by a decision recorded on master, and the writer re-records the corpus after it"
                        % (repo_path(corpus), cases_said, name, ref, rows_said, len(lost),
                           "case" if one else "cases", ", ".join(lost[:6]) + (", …" if len(lost) > 6 else "")))
    missing = unrecorded_cases(artifact, committed)
    if missing and on_master and lag_fails:
        one = len(missing) == 1
        # Whose red this is, in the message rather than in a reader's head. The trunk
        # went red on the six cases this names for six hours on 18 Dec and three
        # threads went looking for the defect in their own diffs, because nothing here
        # said that a change set cannot produce this red and only the writer clears it.
        # `writer` is the pull request that carries the repair, when one is open.
        whose = (" This is the record's red and not this change set's: a branch holding the same %s "
                 "reads them as `unrecorded`, which no rule here fails." % ("case" if one else "cases"))
        if writer:
            whose += (" The writer's record pull request is open at %s — merging it clears this, and "
                      "nothing in a change set can." % writer)
        elif writer is None:
            # Not "none is open": this lane never got an answer. Saying "none" here is the
            # one thing the sentence may not do, because it is what sends a thread to
            # re-derive a record that already has a repair open.
            whose += (" This lane could not ask GitHub whether a record pull request is open (the token it "
                      "runs with cannot read pull requests), so the repair may already be waiting on "
                      "`capy/derive` and this sentence cannot name it: check "
                      "`gh pr list --head capy/derive --state open` before reading this red as unowned.")
        else:
            whose += (" No record pull request is open: the next writer cut opens one on `capy/derive` "
                      "(`gh pr list --head capy/derive --state open`).")
        problems.append("the corpus at %s holds %s and %s on %s records %s: the %d %s the record does not name %s "
                        "measured and no rule holds %s, and this head is the revision the writer records, so a "
                        "record behind the corpus here is a writer that has not run — it adds the row and raises "
                        "the rungs in one commit (`./scripts/conformance.py --write --as-writer`): %s. On a "
                        "branch the same %s %s in `unrecorded`, which no rule here fails.%s"
                        % (repo_path(corpus), cases_said, name, ref, rows_said, len(missing),
                           "case" if one else "cases", "is" if one else "are", "it" if one else "them",
                           ", ".join(missing[:6]) + (", …" if len(missing) > 6 else ""),
                           "case" if one else "cases", "is" if one else "are", whose))
    return problems


def promotion_reason(case):
    """Why a `refuse` row that passes now has to be promoted, in the gate's own words.

    Pure and here rather than inline in `gate`, because it is a rule the writer has to
    recognise: `--write` promotes an outgrown refusal (`promote_outgrown`), so a
    `selftest` that went red for exactly this is the writer's own input, and
    `scripts/derive_admit.py` admits it by matching this sentence's tail. The harness
    test builds the message from this function, so a reword here fails there instead of
    turning into a silent refusal at the writer.
    """
    return ("%s now compiles and matches rustc: a refusal the compiler outgrew must be promoted "
            "to `pass` and `min_passed` raised in the same commit" % case)


def reference_problems(artifact, committed, ref="origin/master", record=ARTIFACT):
    """The compiler that ran must be the compiler the record names.

    Every row of the record carries a reference side — what rustc printed, and the
    code it refused with — and this gate re-derives both against the rustc on this
    host. When the two compilers differ, those re-derivations are comparisons against
    a compiler the record does not describe: the audit found ten headers that match
    the host and disagree with the recorded compiler, and one case
    (`items/core_arch_glob_intrinsic_absent`) whose observable output is not stable
    across versions at all, so no header can be right on both hosts. `rustc`'s
    version used to be printed beside the verdict and read by nothing; a gate that
    compares against a different compiler than it names is not a gate, so the
    mismatch is a failure that names both versions and how many recorded rows it
    reaches, and it does not name a fix — re-recording the corpus on this host and
    pinning the reference the record names are both legitimate and they are a
    decision, not a repair.
    """
    live = (artifact.get("compilers") or {}).get("rustc")
    recorded = (committed.get("compilers") or {}).get("rustc")
    if live == recorded:
        return []
    rows = sum(1 for row in committed.get("cases") or [] if (row.get("rustc") or {}).get("status"))
    name = _label(record, "conformance/scoreboard.json")
    return ["the reference compiler here is %s and %s on %s records %s: this gate re-derives the reference side "
            "of %d recorded %s against a compiler other than the one the record names, so agreement here is "
            "agreement with a compiler the record does not describe. Re-record the corpus on this host's rustc, "
            "or pin the toolchain the record names: until one of the two has happened, a row this gate passes "
            "is not a claim about the compiler the corpus was written against"
            % ("absent" if live is None else repr(live), name, ref,
               "no reference rustc" if recorded is None else repr(recorded), rows,
               "rows" if rows != 1 else "row")]


def regressions(artifact, reference, floor, floor_path=FLOOR, ref="origin/master", totals=True, missing=True):
    """What master's record claims and this head does not.

    The merge gate of a branch, and the reason a branch no longer needs the artifacts
    in its own tree: `reference` is master's committed scoreboard and `floor` is
    master's floor, both read with `git show`, so a branch that is behind master is
    judged on the same guarantees as one that is not. Row by row, because totals hide
    a swap: a case master passes must still pass, a case master refuses must still be
    refused, and a case master counts may not vanish — a branch that deletes a case is
    shrinking the corpus, which is the floor's whole purpose.

    `totals=False` and `missing=False` are a shard's reading of the same rule: a
    shard holds a slice, so a case master records outside that slice is not a case
    this head lost, and a rung is the union's to meet. What a shard can still say —
    and must — is that every case it did measure still agrees with master's row.
    """
    problems = []
    live = {row.get("case"): row for row in artifact.get("cases") or []}
    for row in reference.get("cases") or []:
        case = row.get("case")
        recorded = row.get("verdict")
        mine = live.get(case)
        if mine is None:
            if missing:
                problems.append("%s is in %s's scoreboard and not in this head's corpus: a case is removed by a "
                                "decision recorded on master, never by a branch falling behind" % (case, ref))
            continue
        verdict = mine.get("verdict")
        if recorded == "passed" and verdict != "passed":
            problems.append("%s passes on %s and is %s here: %s"
                            % (case, ref, verdict, mine.get("reason") or mine.get("detail") or "no detail"))
        elif recorded == "refused" and verdict == "failed":
            problems.append("%s is refused on %s and fails here: %s"
                            % (case, ref, mine.get("reason") or mine.get("detail") or "no detail"))
    totals_block = artifact.get("totals") or {}
    for field in ("min_cases", "min_passed"):
        if not totals:
            continue
        if isinstance(floor.get(field), int) and totals_block.get(field.replace("min_", ""), 0) < floor[field]:
            problems.append("%s holds `%s` = %d and this head counts %d: %s"
                            % (_label(floor_path, "conformance/floor.json"), field, floor[field],
                               totals_block.get(field.replace("min_", ""), 0),
                               "the corpus shrank" if field == "min_cases" else "a case that passed on master no "
                               "longer does"))
    return problems


def union_of(paths, corpus=CORPUS):
    """Merge shard records into the one record their caller decides on.

    A shard is a work split, so the union is where the corpus becomes whole again
    and where every whole-corpus rule belongs. What this refuses is a union that is
    not the corpus it claims — a case missing from every shard, a case measured
    twice, a record that is not a shard at all, shards from different splits, and
    shards that measured different compilers or different corpora. Those are
    refusals rather than a merged total, because a total over a set nobody
    collected is the failure mode a floor exists to catch.

    A build is the bytes in it, so a shard's `binary` block is read for the `md5`
    and for nothing else: `written` and `newest_source` say when that copy landed on
    its host and what was newest in its checkout, which is provenance and differs per
    machine by seconds. A union that required them would refuse the sharded run of one
    binary for the order its copies were made.
    """
    records = []
    for path in paths:
        record = load_json(path, _label(path, "a shard record"), missing=NoSubject)
        if not isinstance(record.get("shard"), dict):
            raise NoSubject("%s is not a shard record: `--union` and `--merge` merge the records `--shard K/N` "
                            "wrote, and this one carries no `shard` block. A whole run is `--run` or `--gate` "
                            "without either" % _label(path, "a shard record"))
        records.append((path, record))
    problems = []
    counts = {record["shard"].get("count") for _, record in records}
    if len(counts) != 1:
        raise NoSubject("these records are shards of different splits (%s): a union needs one N"
                        % ", ".join(str(count) for count in sorted(counts)))
    count = counts.pop()
    indices = sorted(record["shard"].get("index") for _, record in records)
    if indices != list(range(count)):
        problems.append("these records cover shards %s of %d: every shard must report for the union to be the "
                        "corpus" % (indices, count))
    digests = {record["subject"].get("sha256") for _, record in records}
    if len(digests) != 1:
        problems.append("these records measured different corpora (%s)"
                        % ", ".join(str(digest) for digest in sorted(digests)))
    compilers = {json.dumps(record.get("compilers"), sort_keys=True) for _, record in records}
    if len(compilers) != 1:
        problems.append("these records measured different compilers: a union of two builds is not one run")
    # What makes two shards one build is the bytes, and the `md5` is them: the
    # `compilers` block above already pins `bustc_sha256` to the same thing. `written`
    # and `newest_source` are provenance — when that copy landed on its host and what
    # was newest in its checkout — and two machines staging one binary a minute apart,
    # or checking out the same tree a second apart, differ in exactly those and in
    # nothing else, so comparing the whole block refused a union of one run.
    # `binary_problems` below still holds every shard to its own copy being fresh.
    md5s = [record["binary"].get("md5") if isinstance(record.get("binary"), dict) else None
            for _, record in records]
    if len(set(md5s)) != 1 or md5s[0] is None:
        problems.append("these records were measured by different binaries (%s): a union of two builds is not "
                        "one run" % ", ".join(str(md5) for md5 in md5s))
    for path, record in records:
        for problem in binary_problems(record):
            problems.append("%s: %s" % (_label(path, "a shard record"), problem))
    rows, seen = [], {}
    for path, record in records:
        declared = set(record["shard"].get("categories") or [])
        for row in record.get("cases") or []:
            case = row.get("case")
            if case in seen:
                problems.append("%s was measured by two shards (%s and %s): a case counted twice is a total that "
                                "is not the corpus" % (case, seen[case], _label(path, "a shard record")))
                continue
            if row.get("category") not in declared:
                problems.append("%s carries category %r and its shard declares %s: the slice's table would not "
                                "describe the rows it holds"
                                % (case, row.get("category"), sorted(declared)))
            seen[case] = _label(path, "a shard record")
            rows.append(row)
    cases, corpus_digest = load_corpus(corpus)
    expected = {case["path"] for case in cases}
    if digests and digests != {corpus_digest}:
        problems.append("%s is sha256 %s and these records measured %s: the union is not this corpus"
                        % (repo_path(corpus), corpus_digest, ", ".join(sorted(d for d in digests if d))))
    for case in sorted(expected - set(seen)):
        problems.append("%s is in the corpus and in no shard: a case nobody measured cannot be counted as passed"
                        % case)
    for case in sorted(set(seen) - expected):
        problems.append("%s was measured and is not in the corpus: the shard ran a tree this union is not")
    if problems:
        raise NoSubject("; ".join(problems))
    rows.sort(key=lambda row: row["case"])
    heads = records[0][1]
    merged = {
        "tool": heads["tool"],
        "interface": heads["interface"] + " (run as %d shards and unioned)" % count,
        "subject": {"corpus": repo_path(corpus), "cases": len(rows), "sha256": corpus_digest},
        "compilers": heads["compilers"],
        "binary": heads.get("binary"),
        "host": heads.get("host"),
        "measured_at": max(record.get("measured_at") or "" for _, record in records),
        "run_s": round(sum(record.get("run_s") or 0 for _, record in records), 1),
        "totals": derive_totals(rows),
        "categories": derive_categories(rows),
        "cases": rows,
        "notes": heads["notes"],
        "shards": [{"index": record["shard"]["index"], "cases": record["shard"].get("cases"),
                    "categories": record["shard"].get("categories"), "host": record.get("host"),
                    "binary": record.get("binary"), "run_s": record.get("run_s")}
                   for _, record in sorted(records, key=lambda pair: pair[1]["shard"]["index"])],
    }
    return merged



def gate(artifact, committed, floor, floor_path=FLOOR, fresh=True, tight=False, page_text=None, corpus=CORPUS,
         ref="origin/master", record=ARTIFACT, on_master=False, writer=None, lag_fails=True):
    """The live run against the floor, and — for the writer — against the record.

    Two modes, because they ask two questions and only one of them can be asked on a
    pull request. `fresh=True` is the writer's: the committed scoreboard must be this
    run, row by row, so the record a reviewer is told to trust is the record this head
    produced. That comparison cannot be a merge gate — a branch that changes one case's
    verdict changes a row, so demanding it on a branch is what put `--write` in every
    branch's diff and what made any two of them conflict.

    `fresh=False` is the merge gate: the floor and its exemptions (minima, so a branch
    that grows the corpus edits nothing), the rows the reference compiler could not
    decide, and one cross-file rule — the floor and the committed scoreboard's own
    `gate` block must agree, because they are written together and a gap between them
    is a floor somebody lowered by hand. Freshness is the writer's invariant; the
    staleness a branch leaves behind comes back as `stale` rather than as a failure,
    and the job that owns these files rewrites master within the hour.

    Two rules are not about a row at all, and they are what make the rest mean
    something. `record_covers_corpus` refuses a record that is not this corpus, which
    is the only thing that can fail for the cases no row names; `reference_problems`
    refuses a record written by a different rustc than the one that ran. Both modes
    ask the second, because a record's provenance is not a property of who is
    asking. The first splits by head — a case the record does not name fails here if
    `on_master`, and is the writer's queue otherwise — because a branch may not write
    the record and master is where it is raised. `lag_fails=False` is a `push` to the
    trunk: there the head is master, but the lane is not the writer's either, so the
    same excess is reported and not failed for.
    """
    problems = list(stale_records(artifact, committed)) if fresh else []
    problems.extend(reference_problems(artifact, committed, ref, record))
    if not fresh:
        problems.extend(record_covers_corpus(artifact, committed, corpus, ref, record, on_master, writer,
                                             lag_fails))
    if not fresh and page_text is not None:
        # Not the run against the record — that is the writer's — but the record
        # against what it publishes, which no branch may make untrue.
        problems.extend(committed_pair_problems(committed, page_text))
    # The floor and the scoreboard are written in one commit by one writer, so a
    # scoreboard recording a different floor is a floor edited on its own — the shape
    # a hand-lowered rung takes when the corpus was not shrunk to match.
    recorded_floor = (committed.get("gate") or {})
    for field in ("min_cases", "min_passed"):
        if isinstance(floor.get(field), int) and recorded_floor.get(field) != floor.get(field):
            problems.append("%s holds `%s` = %r and the committed scoreboard records %r: they are written in one "
                            "commit, so one of them was edited alone"
                            % (_label(floor_path, "conformance/floor.json"), field, floor.get(field),
                               recorded_floor.get(field)))
    # A case whose recorded expectation rustc itself no longer meets is a corpus
    # decision, not a numerical drift, and `--write` must not silently rebase the
    # corpus onto whatever compiler the runner happens to have.
    for row in artifact["cases"]:
        if row.get("reason") == "corpus-invalid":
            problems.append("%s: the reference compiler no longer does what this case records (%s) — this is a "
                            "corpus decision, not a `--write`" % (row["case"], row.get("detail", "")))
    problems.extend(host_failures(artifact))
    problems.extend(gate_of(floor, artifact["totals"], artifact["cases"], floor_path, tight)["reasons"])
    return problems


REFERENCE_FAILURES = ("timeout", "unavailable", "unrunnable", "nocode")


def host_failures(artifact):
    """The rows where the reference compiler never produced a result.

    Keyed on the reference's own status, not the row's reason: a `bustc` hang is
    this toolchain's defect and the row says so, while a reference that timed out or
    stopped with no coded diagnostic (a host without a linker) measured the host. In
    neither case is the answer `--write`, which would record the host as the corpus.
    """
    problems = []
    rows = artifact.get("cases") or []
    for row in rows:
        reference = (row.get("rustc") or {}).get("status")
        if reference in REFERENCE_FAILURES:
            # An `error` case that passed with no coded reference is the case that
            # declares `rustc_code = "none"` — no other declaration can pass with a
            # code-less reference — so `nocode` there is its own contract and not the
            # host failing. Every other code-less row is the host, which is why this
            # is narrowed to a passing row of that kind and not to the status.
            if row.get("kind") == "error" and row.get("verdict") == "passed":
                continue
            problems.append("%s: the reference rustc %s here (%s), so this run measured the host and not the "
                            "case — this is not a `--write`, and the committed scoreboard must not be replaced"
                            % (row["case"], reference, (row.get("rustc") or {}).get("detail")
                               or row.get("detail") or "no detail"))
    # The other side of the same doctrine: a host that cannot generate code with `bustc`
    # (no `llc`, no `clang`, an unwritable temp dir) makes every program this corpus
    # expects to run fail, and the rows blame the compiler. If not one program that must
    # run did run while the reference built it, the run measured the host.
    ran = [row for row in rows if row.get("verdict") == "passed" and row.get("kind") == "pass"]
    # A case that must run and did not, on a host where the reference ran it: refused
    # (`BUSTY002`, which is what a link failure reports and what an unimplemented
    # surface reports) or failed (`nocode`, a panic). Either way, if not one program
    # that must run did run, this is not a corpus.
    broken = [row for row in rows if row.get("kind") == "pass" and row.get("verdict") != "passed"
              and (row.get("rustc") or {}).get("status") == "ran"
              and (row.get("busty") or {}).get("status") in ("refused", "nocode")]
    if not ran and broken:
        problems.append("%s: every program this corpus expects to run failed while the reference built and ran it "
                        "(%s) — the compiler under test cannot produce one here, so this run measured the host or "
                        "a broken build rather than the corpus, and `--write` must not record it"
                        % (broken[0]["case"], broken[0].get("detail") or broken[0].get("reason") or "no detail"))
    return problems


ROW_FIELDS = ("kind", "category", "verdict", "reason", "refusal", "promote", "detail",
              "rustc.status", "rustc.code", "rustc.stdout", "rustc.stdout_sha256", "rustc.exit",
              "busty.status", "busty.code", "busty.stdout", "busty.stdout_sha256", "busty.exit")


def _row_differences(live, recorded):
    """The fields of two rows that disagree, named — a bare tuple is not a diagnosis."""
    return [(name, left, right) for name, left, right in zip(ROW_FIELDS, _row_fingerprint(live), _row_fingerprint(recorded))
            if left != right]


def _row_fingerprint(row):
    """Everything a row claims about one case, both compilers included.

    The first version of this compared the busty half only, and a committed
    scoreboard could say rustc printed anything at all and the gate stayed green.
    """
    busty = row.get("busty") or {}
    rustc = row.get("rustc") or {}
    return (row.get("kind"), row.get("category"), row.get("verdict"), row.get("reason"),
            row.get("refusal"), row.get("promote"), row.get("detail"),
            rustc.get("status"), rustc.get("code"), rustc.get("stdout"), rustc.get("stdout_sha256"),
            rustc.get("exit"),
            busty.get("status"), busty.get("code"), busty.get("stdout"), busty.get("stdout_sha256"),
            busty.get("exit"))


def report(ok, problems, artifact=None, mutations_caught=None, text=False, extra=None, code=2):
    out = {"ok": ok, "problems": problems}
    if artifact is not None:
        out["totals"] = artifact["totals"]
        out["gate"] = artifact.get("gate")
    if extra:
        out.update(extra)
    if mutations_caught is not None:
        out["mutations_caught"] = mutations_caught
    if text:
        # The summary names the first problem; the loop below prints it with the rest,
        # so a failure reads once.
        print(("ok" if ok else "FAILED") + (" — " + problems[0] if problems else ""))
        if artifact is not None:
            totals = artifact["totals"]
            print("%d cases: %d passed, %d refused, %d failed" % (
                totals["cases"], totals["passed"], totals["refused"], totals["failed"]))
        if mutations_caught is not None:
            print("%d mutations, %d caught" % mutations_caught)
        if (extra or {}).get("reference"):
            reference = extra["reference"]
            print("reference: recorded %s, live %s — %s"
                  % (reference["recorded"], reference["live"],
                     "the same" if reference["same"] else
                     "a different rustc, which the gate refuses: the record's reference side was written by a "
                     "compiler this host does not have"))
        if (extra or {}).get("binary"):
            binary = extra["binary"]
            print("binary: %s md5 %s, written %s — %s"
                  % (binary["path"], binary["md5"], binary["written"],
                     "older than the newest source in this tree, so it may predate the change this verdict is "
                     "asked about: touch the crate you changed, rebuild, and check the md5 moves"
                     if binary.get("stale") else
                     "newer than every source in this tree"))
        if (extra or {}).get("base"):
            print("base: %s — the floor and scoreboard this verdict was judged against" % extra["base"])
        if (extra or {}).get("unrecorded"):
            owed = extra["unrecorded"]
            if (extra or {}).get("lag_reported"):
                # A push to the trunk: the gap is the writer's queue, not this lane's
                # verdict. It is said as a count with the debt named, because the one
                # thing this line may not do is read as "nothing is owed".
                print("unrecorded: %d %s this head measured and the record does not name (%s) — the writer still "
                      "owes the row%s (`./scripts/conformance.py --write --as-writer` on master). A push reports "
                      "the count and does not fail the lane for it; a case that failed, a case the corpus no "
                      "longer holds, and a floor under the record's own census still do"
                      % (len(owed), "case" if len(owed) == 1 else "cases", ", ".join(owed),
                         "" if len(owed) == 1 else "s"))
            else:
                print("unrecorded: %d %s this head measured and the record does not name (%s) — the writer adds "
                      "the row%s on master, where the same gap fails the gate; on this head it fails nothing"
                      % (len(owed), "case" if len(owed) == 1 else "cases", ", ".join(owed),
                         "" if len(owed) == 1 else "s"))
        if not ok:
            # The summary names `problems[0]` and printed it; repeating it here read as
            # two problems where there was one.
            for problem in problems[1:40]:
                print(problem)
    else:
        print(json.dumps(out, indent=2))
    return 0 if ok else code


def write_artifact(artifact, path):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(artifact, f, indent=2)
        f.write("\n")


def _label(path, fallback):
    """A file named the way the reader can find it, in a message about that file.

    Inside the repository that is its relative path; outside it, the path as given —
    naming the default instead would point a reader at a file that is not the one the
    message is about.
    """
    rel = os.path.relpath(path, ROOT)
    return fallback if rel == "." else (path if rel.startswith("..") else rel)


def load_json(path, what, missing=NoArtifact):
    """Read one JSON object, and refuse anything that is not an object.

    `[]`, `null` and `"x"` all parse, and every reader here starts with `.get`, so
    the container is validated where it is read rather than at each use.
    """
    try:
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
    except (OSError, ValueError) as e:
        raise missing("%s: %s" % (what, e))
    if not isinstance(data, dict):
        raise missing("%s holds a %s, and this file is one JSON object" % (what, type(data).__name__))
    return data


def load_floor(path=FLOOR):
    what = _label(path, "conformance/floor.json")
    return floor_from(load_json(path, what, missing=NoSubject), what)


def master_text(path, ref="origin/master"):
    """One file as `origin/master` holds it, read out of git rather than the tree.

    A branch's copies of the floor and the scoreboard are its base's, and this gate
    does not want its base's — it wants master's, because the question a pull request
    asks is "does this head hold every guarantee master's floor claims", and the
    answer must not depend on whether the branch happens to be rebased.
    """
    result = subprocess.run(["git", "show", "%s:%s" % (ref, path)], cwd=ROOT, capture_output=True, text=True)
    if result.returncode != 0:
        raise NoSubject("%s:%s cannot be read (%s): a branch's gate reads master's floor and scoreboard, so this "
                        "clone needs `origin/master` fetched"
                        % (ref, path, (result.stderr or "").strip().splitlines()[0] if result.stderr.strip()
                           else "no such revision"))
    return result.stdout


def judged_master_ref(asked=None, root=ROOT):
    """The master whose floor and record this head is judged against.

    `asked` is a caller's `--master-ref`, and it wins: a person who names a revision
    is asking this gate a question about that revision.

    Otherwise the answer is the master this head was *merged with*, because a pull
    request run checks out the merge ref GitHub builds and nothing else in that
    checkout is the base under test. `HEAD^1` is that base tip exactly — the merge ref
    is master-then-head — while `origin/master` is whatever master was when the lane
    started, which in a repository that lands every few minutes is usually a later
    commit than the merge ref was built on. Judging a head against that later commit
    is what reddened #1033, #890 and #1112 in one hour on branches that had deleted
    nothing: a case master landed after the merge ref was built is a case this tree
    does not hold, and the record that counts it reads as a case deleted. The mirror
    case is the same mistake from the other side — a record trailing the corpus on a
    head judged as master — so a run whose base is fixed in its checkout reads that
    base, and the only ref that moves under the gate is the one nobody pinned.

    A push to master is not a merge checkout and keeps `origin/master`: there the
    record and the corpus are one tree, and a record behind the corpus is a writer
    that has not run — `record_covers_corpus` reports that count on a push run
    (`lag_fails`) and tolerates it on a branch, so reading a revision that is not
    this head would take the comparison out of the only place it can be made.
    """
    if asked:
        return asked

    def rev(name):
        done = subprocess.run(["git", "rev-parse", "--verify", "--quiet", name],
                              cwd=root, capture_output=True, text=True)
        return done.stdout.strip() if done.returncode == 0 else None

    if rev("HEAD^2") is None:
        return "origin/master"
    return rev("HEAD^1") or "origin/master"


def stale_base_problems(ref="origin/master", root=ROOT):
    """Whether a revision a caller named is behind the base this checkout is testing.

    `judged_master_ref` resolves the base itself on a merge ref, so the default answer
    cannot fall behind; this is the guard for a caller that named a revision instead
    (`--master-ref origin/master` by hand, or an older tag). A pull request is checked
    out as a merge commit — `HEAD^1` is the base tip the merge ref was built on and
    `HEAD^2` is the head — and a revision that is a strict ancestor of that base judges
    the branch against a floor older than the base it is testing, which is a weaker bar
    wearing the same name.

    It fires only on a merge ref, and only when the named revision is a **strict ancestor**
    of `HEAD^1` — the direction that weakens the bar. A base that has moved *past* the
    merge ref is master, and a newer floor is not a weaker one: refusing that would red
    every pull request in a repository that lands twenty times an hour. On a push to
    master `HEAD` is the base, and `origin/master` lagging the checkout is an ordinary
    shallow fetch rather than a different question.
    """
    def rev(rev_range):
        done = subprocess.run(["git", "rev-parse", "--verify", "--quiet", rev_range],
                              cwd=root, capture_output=True, text=True)
        return done.stdout.strip() if done.returncode == 0 else None

    if not ref or rev("HEAD^2") is None:
        return []
    base, named = rev("HEAD^1"), rev(ref)
    if not base or not named or base == named:
        return []
    behind_ref = subprocess.run(["git", "merge-base", "--is-ancestor", named, base],
                                cwd=root, capture_output=True).returncode == 0
    if not behind_ref:
        # Ahead of the merge ref, or on another line of history: either way the floor is
        # not older than the base being tested, which is the only shape this refuses.
        return []
    behind = subprocess.run(["git", "rev-list", "--count", "%s..%s" % (named, base)],
                            cwd=root, capture_output=True, text=True).stdout.strip()
    return ["this pull request is built on %s and %s is %s commit(s) behind it: the floor and scoreboard "
            "this gate reads are older than the base it is testing, which is a weaker bar than master's. "
            "Fetch the base, or pass `--master-ref HEAD^1`"
            % (base[:12], ref, behind or "an unknown number of")]


def writer_pull_request(ref="origin/master"):
    """The writer's open record pull request as one phrase, `` for none open, `None` for unasked.

    Only master's red ever asks the question — a branch reads the same cases as
    `unrecorded` and is not failing — so this is a read of the account's own pull
    requests taken only where the answer changes a sentence. Tolerant by design: no
    `gh`, no token or a rate limit leaves the sentence naming the branch instead of the
    number, because a gate that refuses to report because it cannot reach GitHub is a
    worse instrument than one that says less.

    What it may not do is answer a question it did not get to ask. `""` is an answer —
    GitHub was read and holds no open record pull request — and `None` is not: the
    `selftest` lane runs with `contents: read` and no `pull-requests` scope, so its
    token is refused this call on every master push, and on 19 Dec the trunk read "No
    record pull request is open" while `capy/derive` sat open at #1453. Two threads
    re-derived a record that already had a repair in flight. The sentence is how a
    reader learns whose red this is, so it distinguishes the two.
    """
    try:
        done = subprocess.run(["gh", "pr", "list", "--head", "capy/derive", "--state", "open",
                               "--json", "number,headRefOid"],
                              cwd=ROOT, capture_output=True, text=True)
    except OSError:
        return None
    if done.returncode != 0:
        return None
    try:
        rows = json.loads(done.stdout or "[]")
    except ValueError:
        return None
    if not isinstance(rows, list):
        return None
    if not rows:
        return ""
    if not isinstance(rows[0], dict) or not rows[0].get("number"):
        return None
    number, head = rows[0]["number"], rows[0].get("headRefOid") or ""
    return "#%s on `%s`" % (number, head[:9]) if head else "#%s" % number


def trunk_push():
    """Whether this run is a `push` — the one lane a record behind the corpus is reported on.

    Asked of the event rather than of the tree, because the tree cannot tell the two
    apart: a push to master and a checkout of master are the same commits, and the
    difference is which lane is running. GitHub sets `GITHUB_EVENT_NAME` for every
    step of every job; absent (a person running the gate by hand), this is not a push
    and the record rule applies exactly as it always has.

    A push to another branch needs no exclusion: `on_masters_history` answers False on
    every head that is not master's history, and the tolerance is only ever asked of
    a head that is.
    """
    return os.environ.get("GITHUB_EVENT_NAME") == "push"


def on_masters_history(ref="origin/master"):
    """Whether this checkout is the revision the writer records: master, or behind it.

    One rule differs between a branch and master — a case the corpus holds and the
    record does not name — and the difference is who is able to fix it. A branch that
    adds a case trails the record by exactly one and may write neither the record nor
    a rung, so failing it there failed every case-adding pull request for being one
    (`#1044`, on nothing else). Master is where the writer raises the record, so a
    gate run that names master is asked the question the branch is not — and on a
    `push` to the trunk `trunk_push` narrows the answer to "reported", because that
    lane cannot write the record either and a trunk red on it read as the normal
    state rather than as a signal (`#999`'s silence is what `lag_fails` keeps for
    every other event).

    Asked of git rather than of a flag, because the question is about the tree and not
    about who invoked the gate: an ancestor of `origin/master` is master for this
    purpose, and a commit that is not — a pull request's head, or a merge-queue ref
    `gh-readonly-queue/master/…` — is a branch. A revision git cannot name is refused
    rather than guessed at: "this head is not master" is a claim to tolerate a trailing
    record, and nothing here may tolerate one on the strength of an unread revision.
    """
    def git(*argv):
        return subprocess.run(["git"] + list(argv), cwd=ROOT, capture_output=True, text=True)

    head = git("rev-parse", "--verify", "HEAD")
    tip = git("rev-parse", "--verify", ref + "^{commit}")
    if head.returncode != 0 or tip.returncode != 0:
        raise NoSubject("this head cannot be placed against %s (%s): whether the excess cases here are a failure "
                        "(master) or the rows the writer owes (a branch) is the difference between two rules, and "
                        "`git rev-parse` named neither revision"
                        % (ref, (head.stderr or tip.stderr or "no such revision").strip().splitlines()[0]))
    if head.stdout.strip() == tip.stdout.strip():
        return True
    return git("merge-base", "--is-ancestor", head.stdout.strip(), tip.stdout.strip()).returncode == 0


def floor_from(floor, what):
    """Validate a floor that has been parsed already, and return it."""
    for key in ("min_cases", "min_passed"):
        if type(floor.get(key)) is not int:
            raise NoSubject("%s declares no integer `%s`: a floor with no rung is not a floor" % (what, key))
        if floor[key] < 1:
            # A rung of zero requires nothing, and a run where every case is refused
            # would meet it: the empty-plan failure this gate exists to prevent.
            raise NoSubject("%s declares `%s` = %d: a rung of zero requires nothing, and a corpus that "
                            "measures nothing would meet it" % (what, key, floor[key]))
    if floor["min_passed"] > floor["min_cases"]:
        raise NoSubject("%s declares `min_passed` = %d above `min_cases` = %d: no corpus can meet it"
                        % (what, floor["min_passed"], floor["min_cases"]))
    seen = set()
    for entry in floor.get("failed_exempt") or []:
        if not isinstance(entry, dict) or not isinstance(entry.get("case"), str) or not entry["case"] \
                or not isinstance(entry.get("reason"), str) or not entry["reason"]:
            raise NoSubject("%s exempts %r: every exemption must name its case and its reason" % (what, entry))
        if entry["case"] in seen:
            raise NoSubject("%s exempts %s twice: the second entry would win silently" % (what, entry["case"]))
        seen.add(entry["case"])
    for entry in floor.get("refused_exempt") or []:
        if not isinstance(entry, dict) or not isinstance(entry.get("case"), str) or not entry["case"] \
                or not isinstance(entry.get("code"), str) or not entry["code"] \
                or not isinstance(entry.get("phrase"), str) or not entry["phrase"] \
                or not isinstance(entry.get("reason"), str) or not entry["reason"]:
            raise NoSubject("%s refuses-exempts %r: every exemption must name its case, the code and the phrase "
                            "it refuses with, and the surface it waits on" % (what, entry))
        if entry["case"] in seen:
            raise NoSubject("%s exempts %s twice: the second entry would win silently" % (what, entry["case"]))
        seen.add(entry["case"])
    return floor


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = ap.add_mutually_exclusive_group()
    mode.add_argument("--run", action="store_true", help="run the corpus and print the artifact")
    mode.add_argument("--write", action="store_true", help="run, write the artifact, render the page")
    mode.add_argument("--check", action="store_true", help="check the committed page against the artifact (default)")
    mode.add_argument("--mutate", action="store_true", help="check, then require every published number to be gated")
    mode.add_argument("--gate", action="store_true", help="run, then enforce conformance/floor.json")
    ap.add_argument("--corpus", default=CORPUS)
    ap.add_argument("--artifact", default=ARTIFACT)
    ap.add_argument("--floor", default=FLOOR)
    ap.add_argument("--page", default=PAGE)
    ap.add_argument("--bustc", default=BUSTC)
    ap.add_argument("--as-writer", action="store_true",
                    help="this process is the writer on master (the `derive` workflow (.github/workflows/derive.yml)): required for "
                         "--write, and the only mode that refuses slack between the floor and the run")
    ap.add_argument("--master-ref", default=None,
                    help="with --gate on a branch: the revision whose floor and scoreboard this head is judged "
                         "against. Default: the base this checkout was merged with (`HEAD^1` on a pull request's "
                         "merge ref), and `origin/master` when this checkout is not one. The artifacts in a "
                         "branch's own tree are its base's, and a measurement is master's to state")
    ap.add_argument("--shard", metavar="K/N",
                    help="run shard K of N: whole categories, largest first into the emptiest shard. A shard "
                         "reports its slice and holds its rows to master's rows; it reads no floor, because a "
                         "floor is a property of the union")
    ap.add_argument("--union", nargs="+", metavar="RECORD", action="append",
                    help="with --gate: decide on these `--shard K/N` records as one run — refuse a union that is "
                         "not the corpus it claims, then apply the whole-corpus gate to the merged rows")
    ap.add_argument("--merge", nargs="+", metavar="RECORD", action="append",
                    help="with --run: union these `--shard K/N` records into the one record their caller decides "
                         "on, reading no floor — for a split whose verdict belongs to another script and not to "
                         "conformance/floor.json")
    ap.add_argument("--text", action="store_true", help="human output; JSON is the default")
    ap.add_argument("--json", action="store_true", help="one JSON object on stdout; the default")
    args = ap.parse_args(argv)

    try:
        # A merge is a `--run`: it prints the split's rows for another script to
        # decide, so every mode that decides reads the whole corpus instead. These
        # are refused before the mode block, because `--merge` alone would otherwise
        # fall through to the page check and read as a `--check`.
        merge = [record for group in (args.merge or []) for record in group]
        if merge and (args.write or args.check or args.mutate):
            return report(False, ["`--shard`, `--union` and `--merge` are splits of a measured run: `--write`, "
                                  "`--check` and `--mutate` read the whole corpus and the page it renders, so "
                                  "they take a run with no `--shard`, `--union` or `--merge`"], text=args.text)
        if merge and args.gate:
            return report(False, ["`--merge` prints a split's rows for another script to decide and reads no "
                                  "floor: a split this repository decides is `--gate --union`"], text=args.text)
        if merge and not args.run:
            return report(False, ["`--merge` unions shard records into the record their caller decides on and "
                                  "reads no floor, so it is a `--run`: pass `--run` with it. A union this "
                                  "repository decides is `--gate --union`"], text=args.text)
        if args.run or args.write or args.gate:
            # One resolution for every read of master below — the record, the floor,
            # the shards, the union and `on_masters_history` — because a gate whose
            # inputs come from two different revisions is a claim about neither
            # (BUST-227). On a pull request that revision is the base its merge ref
            # was built on, not the tip `origin/master` pointed at when the lane ran.
            args.master_ref = judged_master_ref(args.master_ref)
            if args.gate and not args.as_writer:
                # Before anything else: a caller that named a base which has fallen
                # behind this pull request's own merge commit would spend a corpus run
                # judging against a floor nobody is being held to.
                stale_base = stale_base_problems(args.master_ref)
                if stale_base:
                    return report(False, stale_base, text=args.text)
            # `--gate` reads the committed scoreboard first: a broken one costs a
            # second rather than a corpus run, and the read is testable on a machine
            # with nothing built.
            committed = None
            if args.gate:
                if args.as_writer:
                    committed = require_artifact(
                        load_json(args.artifact, _label(args.artifact, "conformance/scoreboard.json")),
                        args.artifact)
                else:
                    committed = require_artifact(
                        json.loads(master_text(_label(args.artifact, "conformance/scoreboard.json"), args.master_ref)),
                        _label(args.artifact, "conformance/scoreboard.json") + " on " + args.master_ref)
            if args.write and not args.as_writer:
                return report(False, ["`--write` is the scheduled writer's: the `derive` workflow (`.github/workflows/derive.yml`) "
                                      "regenerates %s and the block it renders, raises the floor and commits both. A "
                                      "branch that runs this is a branch that changes a derived file, which is the "
                                      "conflict between any two branches that both grew the corpus. Add the case; "
                                      "the writer will measure it."
                                      % _label(args.artifact, "conformance/scoreboard.json")],
                              text=args.text)
            before = None
            if args.write:
                try:
                    before = load_json(args.artifact, _label(args.artifact, "conformance/scoreboard.json"))
                except (NoSubject, NoArtifact):
                    before = None
            shard = parse_shard(args.shard) if args.shard else None
            # `--union` and `--merge` are one flag with many records; `nargs="+"` under
            # `append` makes the records of one union one list, and a shell glob may
            # arrive as several.
            union = [record for group in (args.union or []) for record in group]
            if (shard or union) and (args.write or args.check or args.mutate):
                return report(False, ["`--shard`, `--union` and `--merge` are splits of a measured run: `--write`, "
                                      "`--check` and `--mutate` read the whole corpus and the page it renders, so "
                                      "they take a run with no `--shard`, `--union` or `--merge`"], text=args.text)
            if merge and union:
                return report(False, ["`--merge` and `--union` both merge shard records: `--union` decides them "
                                      "against conformance/floor.json and `--merge` prints them for another script "
                                      "to decide, and one record cannot be both"], text=args.text)
            if merge and shard:
                return report(False, ["`--merge` merges shard records and runs no cases: it cannot also be a shard "
                                      "of the split it merges"], text=args.text)
            if merge and args.as_writer:
                return report(False, ["`--merge` is the record a split's caller decides on: the writer measures "
                                      "the whole corpus in one process, because the record it commits is the "
                                      "record of one run"], text=args.text)
            if union and not args.gate:
                return report(False, ["`--union` decides on the shards' rows as one run, which is a gate: pass "
                                      "`--gate` with it. `--run` on a union would print a record nobody decided — "
                                      "that is `--merge`"], text=args.text)
            if union and shard:
                return report(False, ["`--union` merges shard records and runs no cases: it cannot also be a shard "
                                      "of the split it merges"], text=args.text)
            if union and args.as_writer:
                return report(False, ["`--union` is the merge gate on a split run: the writer measures the whole "
                                      "corpus in one process, because the record it commits is the record of one "
                                      "run"], text=args.text)
            artifact = (union_of(union or merge, args.corpus) if (union or merge)
                        else measure(args.corpus, args.bustc) if shard is None
                        else measure(args.corpus, args.bustc, shard=shard))
            # Before the rungs are raised and before the gate is asked: a row the compiler
            # outgrew is a `pass` row now, and the promotion is the writer's because it is
            # the only actor that can raise `min_passed` in the same commit.
            promoted = (promote_outgrown(artifact, corpus=args.corpus)
                        if args.write and args.as_writer else [])
            # The floor a branch is held to is master's: a branch that re-states a
            # rung has invented a bound it did not measure, and one that falls behind
            # master's rises would otherwise be judged against an older, weaker bound.
            # `--merge` reads none at all: the records are an arm's and its verdict is
            # `scripts/llvm_arm_verdicts.py`'s, so a merge on a machine with no
            # `origin/master` is not asking this repository's floor anything.
            floor = None
            if not merge:
                floor = (load_floor(args.floor) if args.as_writer
                         else floor_from(json.loads(master_text(_label(args.floor, "conformance/floor.json"),
                                                                args.master_ref)),
                                         _label(args.floor, "conformance/floor.json") + " on " + args.master_ref))
            if args.gate and shard is not None:
                # A shard's own verdict: its slice against master's rows one case at a
                # time, and no rung of the floor. `totals=False` and `missing=False`
                # are the same rule read on a slice — the cases outside it are not
                # cases this head lost — and every floor-shaped check that follows
                # (`gate_of`, the exemptions, the union's row set) belongs to the
                # process that merges the records. A shard that fails here still
                # fails the run: a case master passes and this build does not is a
                # regression wherever it is measured.
                problems = regressions(artifact, committed, floor, args.floor, args.master_ref,
                                       totals=False, missing=False)
                # A shard's slice against master's rows is only a comparison if the
                # rustc that ran is the rustc those rows were written by, so the
                # provenance rule is asked here too; the count rule is the union's,
                # because a slice is not the corpus.
                problems.extend(reference_problems(artifact, committed, args.master_ref, args.artifact))
                problems.extend(binary_problems(artifact))
                problems.extend(host_failures(artifact))
                problems.extend("%s: the reference compiler no longer does what this case records (%s) — this is a "
                                "corpus decision, not a `--write`" % (row["case"], row.get("detail", ""))
                                for row in artifact["cases"] if row.get("reason") == "corpus-invalid")
                artifact["gate"] = {"shard": shard, "ok": not problems, "reasons": problems}
                artifact["ok"] = not problems
                artifact["problems"] = problems
                reference = (committed.get("compilers") or {}).get("rustc")
                live = (artifact["compilers"] or {}).get("rustc")
                artifact["reference"] = {"recorded": reference, "live": live, "same": reference == live}
                artifact["base"] = args.master_ref
                if args.text:
                    return report(not problems, problems, artifact, text=True,
                                  extra={"reference": artifact["reference"],
                                         "binary": artifact.get("binary"),
                                         "base": args.master_ref})
                print(json.dumps(artifact, indent=2))
                return 0 if not problems else 2
            changed = not same_measurement(artifact, before)
            retired = []
            if args.write:
                # The writer leaves no slack: the rungs become what this run measured
                # before the gate is asked, and `tight` then holds it to that. An
                # exemption the run proved dead goes with them, because the gate asks
                # for its removal and the writer is the only actor that may remove one.
                raised, retired = retire_dead_exemptions(raise_floor(floor, artifact["totals"]),
                                                         artifact["cases"])
                if raised != floor:
                    problems = write_floor(raised, args.floor)
                    if problems:
                        return report(False, problems, artifact, text=args.text)
                    floor = raised
                    changed = True
            if floor is not None:
                artifact["gate"] = gate_of(floor, artifact["totals"], artifact["cases"], args.floor,
                                           tight=args.write and args.as_writer)
            if args.write:
                problems = (binary_problems(artifact) + host_failures(artifact)
                            or persist(artifact, args.page, args.artifact, args.corpus, floor))
                if problems:
                    return report(False, problems, artifact, text=args.text)
                # The artifact records reality whether or not the floor is met; the
                # exit says which, so a run that lost a case cannot look green.
                # `changed` is the writer's answer to "is there anything to commit",
                # and it is in the report because `report` prints the totals and the
                # gate, not the whole artifact: a key set on the artifact alone never
                # reaches the workflow that reads it.
                return report(artifact["gate"]["ok"], artifact["gate"]["reasons"], artifact, text=args.text,
                              extra={"changed": changed, "promoted": promoted, "retired": retired})
            if args.gate:
                # The artifact this job uploads is the record the gate decided on: the
                # rows, the subject digest and the compiler block, not only the verdict.
                # A reviewer is told to open it before the code, and a verdict with no
                # rows is a claim nothing in it can be checked against.
                page_text = None
                if args.as_writer:
                    try:
                        with open(args.page, encoding="utf-8") as f:
                            page_text = f.read()
                    except OSError as e:
                        problems = ["%s: %s" % (_label(args.page, "README.md"), e)]
                        return report(False, problems, artifact, text=args.text)
                problems = binary_problems(artifact)
                # Which side of the record rule this head is on, decided once: a case
                # the record does not name fails on master and is the writer's queue on
                # a branch. The writer's own mode asks the record directly and never
                # needs the answer.
                on_master = False if args.as_writer else on_masters_history(args.master_ref)
                # A `push` to the trunk is not the writer's lane and can close nothing:
                # the record it would have to add is the writer's. So the same gap is a
                # count here rather than a red — see `trunk_push`. Everything a change
                # set or a landing *can* produce keeps failing on it: a lost case, a
                # failed case, and a floor under the record's own census.
                lag_fails = not (on_master and trunk_push())
                problems += gate(artifact, committed, floor, args.floor, fresh=args.as_writer,
                                 tight=args.as_writer, page_text=page_text, corpus=args.corpus,
                                 ref=args.master_ref, record=args.artifact, on_master=on_master,
                                 writer=writer_pull_request(args.master_ref) if on_master and lag_fails else None,
                                 lag_fails=lag_fails)
                if not args.as_writer:
                    # A branch is judged on master's guarantees rather than on its
                    # own copies of the artifacts: the record in its tree is its
                    # base's, and requiring this head to re-derive it is what put a
                    # measurement in every branch's diff and made any two branches
                    # conflict. `stale` says how far master's record has to move.
                    problems.extend(regressions(artifact, committed, floor, args.floor, args.master_ref))
                    artifact["stale"] = stale_records(artifact, committed)
                    # The rows the writer owes, named rather than implied by `stale`:
                    # this list is the promotion a branch's excess cases wait on, and it
                    # is what master fails on until the writer records them. It is empty
                    # on a head whose corpus the record already covers.
                    artifact["unrecorded"] = unrecorded_cases(artifact, committed)
                artifact["ok"] = not problems
                artifact["problems"] = problems
                reference = (committed.get("compilers") or {}).get("rustc")
                live = (artifact["compilers"] or {}).get("rustc")
                artifact["reference"] = {"recorded": reference, "live": live, "same": reference == live}
                # The revision the verdict belongs to, in the record the lane uploads:
                # a reader asking "judged against what" gets an answer, and a base that
                # moved under the gate is visible after the fact.
                artifact["base"] = args.master_ref
                if args.text:
                    return report(not problems, problems, artifact, text=True,
                                  extra={"reference": artifact["reference"],
                                         "binary": artifact.get("binary"),
                                         "base": args.master_ref,
                                         "unrecorded": artifact.get("unrecorded") or [],
                                         "lag_reported": not lag_fails})
                print(json.dumps(artifact, indent=2))
                return 0 if not problems else 2
            if args.text:
                # `--run` is a recording of the corpus, not a verdict: `--text` is a
                # rendering of the same recording and exits the same way.
                totals = artifact["totals"]
                print("%d cases: %d passed (%d byte-for-byte, %d diagnostic, %d promoted), %d refused, %d failed"
                      % (totals["cases"], totals["passed"], totals["passed_behaviour"],
                         totals["passed_diagnostic"], totals["passed_promoted"],
                         totals["refused"], totals["failed"]))
                for row in artifact["cases"]:
                    if row["verdict"] != "passed":
                        print("  %-8s %s %s" % (row["verdict"], row["case"], row.get("reason") or row.get("refusal") or ""))
                for row in artifact["cases"]:
                    if row.get("divergence"):
                        print("  diverges %s rustc %s, busty %s" % (
                            row["case"], " ".join(row["divergence"]["rustc"]), " ".join(row["divergence"]["busty"])))
                return 0
            print(json.dumps(artifact, indent=2))
            return 0

        artifact = require_artifact(load_json(args.artifact, _label(args.artifact, "conformance/scoreboard.json")),
                                    args.artifact)
        floor = load_floor(args.floor)
        artifact.setdefault("gate", gate_of(floor, artifact["totals"], artifact["cases"], args.floor))
        try:
            with open(args.page, encoding="utf-8") as f:
                page = f.read()
        except OSError as e:
            return report(False, ["%s: %s" % (args.page, e)], text=args.text)
        problems = check(page, artifact, args.corpus, floor, args.page, args.floor, tight=args.as_writer)
        if problems:
            return report(False, problems, artifact, text=args.text)
        if args.mutate:
            tried = 0
            caught = 0
            escaped = []
            for old, new, mutated_page in mutations(page):
                tried += 1
                if check(mutated_page, artifact, args.corpus, floor):
                    caught += 1
                else:
                    escaped.append("%s -> %s" % (old, new))
            if escaped:
                return report(False, ["a mutation of the block passed the check: %s" % ", ".join(escaped[:10])],
                              artifact, (tried, caught), text=args.text)
            if tried == 0:
                return report(False, ["the block publishes no number, so the check proves nothing"],
                              artifact, (0, 0), text=args.text)
            return report(True, [], artifact, (tried, caught), text=args.text)
        return report(True, [], artifact, text=args.text)
    except NoArtifact as e:
        return report(False, [str(e)], text=args.text, code=4)
    except NoSubject as e:
        return report(False, [str(e)], text=args.text)
    except CaseError as e:
        return report(False, [str(e)], text=args.text)


if __name__ == "__main__":
    sys.exit(main())
