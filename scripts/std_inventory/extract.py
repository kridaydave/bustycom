#!/usr/bin/env python3
"""Extract every std/core/alloc path a crate tree names, per crate, mechanically.

For each crate in `--vendor` plus the root tree in `--tree`, read the `.rs` files
its build can actually reach, and:

  1. blank comments and string/char/raw-string literals with a scanner, so prose
     and `panic!` text never count. Blanking preserves offsets, so a predicate is
     still readable in the text it was found in;
  2. blank items whose `#[cfg(...)]` is false for the host, evaluating the
     predicate on the *unblanked* text and using the crate's recorded feature
     set, so windows/wasi code and `#[cfg(test)]` bodies do not count;
  3. follow `mod name;` declarations from the crate roots, so a file whose `mod`
     is cfg'd out is never read at all;
  4. parse every `use` tree into leaf paths and match every qualified
     `std::`/`core::`/`alloc::` path outside a `use` statement;
  5. count bare identifiers for a fixed prelude-name list, and `.method(`
     call sites for a fixed std-trait-method list, which are the surface a path
     extractor cannot see.

Item keys truncate after the first upper-cased segment, so
`std::collections::HashMap::new` is `std::collections::HashMap` and
`std::mem::swap` keeps its full path. A glob import (`use std::net::*;`) is
recorded as its module (`std::net`), not as a path named `*`.

`--no-cfg` runs the same scan with the cfg pass disabled, which is how the report
prices what the filter removes.

Output is one JSON object keyed by `name-version` (`blueline` for the root tree),
each holding `items` (inline path sites), `imports` (use-tree leaves), `names`,
`methods`, `files`, `lines`, and `fallback` when a package had no crate root and
had to be walked as a directory. Exit 0 done, 2 bad input, 3 wall budget.
"""
import argparse
import json
import os
import re
import sys
import time

SKIP_DIRS = {"tests", "examples", "benches", "fuzz", "target", "scripts"}
ROOTS = ("src/lib.rs", "src/main.rs", "lib.rs", "main.rs", "build.rs")

PATH_RE = re.compile(r"(?<![\w:])(?:::)?(std|core|alloc)::[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*")
USE_HEAD = re.compile(r"(?:^|[;{}\]\n])\s*(?:pub(?:\([^)]*\))?\s+)?use\s")
MOD_RE = re.compile(r"\bmod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;")
PATH_ATTR_SHAPE = re.compile(r"#\[\s*path\s*=\s*")
CFG_ATTR_SHAPE = re.compile(r"#\[\s*cfg_attr\s*\(")
CFG_ATTR_RAW = re.compile(r'#\[\s*cfg_attr\s*\((.*)\)\s*\]', re.S)
COMMENT = re.compile(r"/\*.*?\*/|//[^\n]*", re.S)
PATH_ATTR_RAW = re.compile(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]')
CFG_ATTR = re.compile(r"#\[\s*cfg\((.*?)\)\s*\]", re.S)
ATTR = re.compile(r"#\s*!?\[", re.S)
CHAR_RE = re.compile(r"'(\\.|[^\\'])'")

PRELUDE = """Option Some None Result Ok Err String ToString Vec Box Clone Copy
PartialEq Eq PartialOrd Ord AsRef AsMut Into From Default Iterator Extend
IntoIterator DoubleEndedIterator ExactSizeIterator Fn FnMut FnOnce Drop Send
Sync Sized Unpin Debug Display Hash ToOwned TryFrom TryInto Borrow BorrowMut
Future Pin assert assert_eq assert_ne debug_assert debug_assert_eq format write
writeln print println eprint eprintln panic todo unimplemented unreachable vec
stringify include_str include_bytes env option_env concat matches dbg drop
line column module_path""".split()

METHODS = """iter into_iter collect map filter filter_map flat_map fold for_each
any all find position rev skip take step_by chain zip enumerate peekable
to_string to_owned clone as_ref as_mut as_str as_slice as_path as_os_str len
is_empty push pop insert remove extend extend_from_slice clear contains get
get_mut entry or_insert or_insert_with unwrap_or unwrap_or_else unwrap_or_default
write_all write_str read_to_string read_to_end read_exact flush lines split
trim replace to_lowercase to_uppercase starts_with ends_with chars bytes
parse display serialize deserialize sort sort_by sort_by_key retain drain
join concat with_capacity reserve split_off append""".split()

# What the host is. Anything not in here evaluates false, which is what removes
# windows, wasi, uefi and `#[cfg(test)]` code from a linux build.
FACTS = {
    "unix": None, "target_family": "unix", "target_os": "linux",
    "target_arch": "x86_64", "target_pointer_width": "64",
    "target_endian": "little", "target_env": "gnu", "panic": "unwind",
    "debug_assertions": None, "target_feature": "sse2",
}

CFG = None

# Bare cfgs that are false on any linux/x86_64 build of this tree.
NEGATIVE_CFGS = {
    "windows", "test", "doc", "doctest", "miri", "kasan", "loom", "wasm_bindgen_test",
    "emscripten", "target_wasm", "wasi", "uefi", "bootstrap", "rustc_private",
}


class Cfg:
    def __init__(self, facts, features):
        self.facts = dict(facts)
        self.features = set(features)

    def truth(self, body):
        """True, False, or None when the predicate is not decidable here."""
        try:
            return self._expr(body)
        except Exception:
            return None

    def eval(self, body):
        # An undecidable predicate keeps the code: over-counting the surface is
        # recoverable, silently dropping compiled code is not.
        return self.truth(body) is not False

    def _expr(self, s):
        s = s.strip()
        while s.startswith("(") and s.endswith(")"):
            s = s[1:-1].strip()
        for name in ("all", "any", "not"):
            if s.startswith(name + "(") and s.endswith(")"):
                vals = [self._expr(p) for p in split_top(s[len(name) + 1:-1])]
                if name == "all":
                    return all(vals)
                if name == "any":
                    return any(vals)
                return not (vals[0] if vals else True)
        m = re.match(r'([A-Za-z_][A-Za-z0-9_]*)\s*(?:=\s*"([^"]*)")?$', s)
        if not m:
            raise ValueError(s)
        key, value = m.group(1), m.group(2)
        if key == "feature":
            return value in self.features
        if value is None:
            if key in self.facts:
                return True
            # a bare cfg a build script sets (`linux_raw`) is not the same as one
            # this host refutes (`windows`), and only the first is decidable
            return None if key not in NEGATIVE_CFGS else False
        return self.facts.get(key) == value


def blank_noncode(text):
    """Return text of equal length with comments and literals replaced by spaces."""
    out = list(text)
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            while i < n and text[i] != "\n":
                out[i] = " "
                i += 1
        elif c == "/" and i + 1 < n and text[i + 1] == "*":
            depth = 1
            out[i] = out[i + 1] = " "
            i += 2
            while i < n and depth:
                if text.startswith("/*", i):
                    depth += 1
                    out[i] = out[i + 1] = " "
                    i += 2
                elif text.startswith("*/", i):
                    depth -= 1
                    out[i] = out[i + 1] = " "
                    i += 2
                else:
                    if text[i] != "\n":
                        out[i] = " "
                    i += 1
        elif c == "r" and i + 1 < n and text[i + 1] in '#"':
            j = i + 1
            hashes = 0
            while j < n and text[j] == "#":
                hashes += 1
                j += 1
            if j < n and text[j] == '"':
                close = '"' + "#" * hashes
                k = text.find(close, j + 1)
                k = n if k < 0 else k + len(close)
                for p in range(i, min(k, n)):
                    if text[p] != "\n":
                        out[p] = " "
                i = k
            else:
                i += 1
        elif c == "b" and i + 2 < n and text[i + 1] == "r":
            i += 1
        elif c == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            for p in range(i, min(j, n)):
                if text[p] != "\n":
                    out[p] = " "
            i = j
        elif c == "'":
            m = CHAR_RE.match(text, i)
            if m:
                for p in range(i, m.end()):
                    out[p] = " "
                i = m.end()
            else:
                i += 1
        else:
            i += 1
    return "".join(out)


def strip_cfg(code, raw, cfg):
    """Blank out items whose #[cfg(...)] is false on this target.

    The predicate is read from `raw`, not from `code`: blanking preserves offsets,
    so `code` locates the attribute while `raw` still holds `"aarch64"`.
    """
    out = list(code)
    for m in CFG_ATTR.finditer(code):
        if cfg.eval(COMMENT.sub(" ", raw[m.start(1):m.end(1)])):
            continue
        start = m.start()
        j = m.end()
        while True:
            while j < len(code) and code[j] in " \t\r\n":
                j += 1
            a = ATTR.match(code, j)
            if not a:
                break
            depth, k = 1, a.end()
            while k < len(code) and depth:
                if code[k] == "[":
                    depth += 1
                elif code[k] == "]":
                    depth -= 1
                k += 1
            j = k
        depth, k, end = 0, j, None
        while k < len(code):
            ch = code[k]
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
                if depth == 0:
                    end = k + 1
                    if end < len(code) and code[end] == ";":
                        end += 1
                    break
            elif ch == ";" and depth == 0:
                end = k + 1
                break
            k += 1
        end = len(code) if end is None else end
        for p in range(start, end):
            if code[p] != "\n":
                out[p] = " "
    return "".join(out)


def split_top(s):
    parts, depth, cur = [], 0, []
    for ch in s:
        if ch in "{([":
            depth += 1
        elif ch in "})]":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
    if "".join(cur).strip():
        parts.append("".join(cur))
    return [p.strip() for p in parts if p.strip()]


def use_leaves(body):
    """Expand one use tree body into full paths ('self' and globs included)."""
    body = re.sub(r"\s+as\s+[A-Za-z_]\w*$", "", body.strip())
    if body.startswith("::"):
        body = body[2:]
    brace = body.find("{")
    if brace < 0:
        return [body]
    prefix = body[:brace].rstrip().rstrip(":")
    inner = body[brace + 1:body.rindex("}")]
    out = []
    for leaf in split_top(inner):
        if leaf == "self":
            out.append(prefix)
        else:
            out.extend(prefix + "::" + sub if prefix else sub for sub in use_leaves(leaf))
    return out


def statements(code, head):
    """Yield the body of each `use` statement, which may contain braces."""
    for m in head.finditer(code):
        j, depth = m.end(), 0
        while j < len(code):
            ch = code[j]
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
            elif ch == ";" and depth <= 0:
                yield code[m.end():j]
                break
            j += 1


def item_key(path):
    if path.endswith("::*"):
        path = path[:-3]
    segs = path.split("::")
    for i in range(1, len(segs)):
        if segs[i][:1].isupper():
            return "::".join(segs[:i + 1])
    return path


NAME_PATS = [(n, re.compile(r"(?<![\w:.])" + re.escape(n) + r"\b")) for n in PRELUDE]
METHOD_PATS = [(n, re.compile(r"\." + re.escape(n) + r"\s*\(")) for n in METHODS]


def read_unit(path, cfg):
    """Blank and cfg-filter one file.

    Returns (raw, code, plain): the text as written, the same text with cfg-false
    items blanked, and the same text with only comments and literals blanked.
    All three share offsets, so an item's position in `code` is its position in
    `plain` — where the surrounding tokens still bound an attribute stack.
    """
    with open(path, encoding="utf-8", errors="replace") as f:
        raw = f.read()
    plain = blank_noncode(raw)
    return raw, (plain if cfg is None else strip_cfg(plain, raw, cfg)), plain


def scan_unit(code):
    items, imports = {}, {}
    for body in statements(code, USE_HEAD):
        for leaf in use_leaves(body):
            if leaf.split("::")[0] in ("std", "core", "alloc"):
                k = item_key(leaf)
                imports[k] = imports.get(k, 0) + 1
    for m in PATH_RE.finditer(_without_uses(code)):
        k = item_key(m.group(0).lstrip(":"))
        items[k] = items.get(k, 0) + 1
    names = {}
    for name, pat in NAME_PATS:
        c = len(pat.findall(code))
        if c:
            names[name] = c
    methods = {}
    for name, pat in METHOD_PATS:
        c = len(pat.findall(code))
        if c:
            methods[name] = c
    return {
        "items": items,
        "imports": imports,
        "names": names,
        "methods": methods,
        "question_marks": len(re.findall(r"\?", code)),
        "for_loops": len(re.findall(r"\bfor\b[^\n;]{0,120}\bin\b", code)),
    }


def _without_uses(code):
    out = list(code)
    for m in USE_HEAD.finditer(code):
        j, depth = m.end(), 0
        while j < len(code):
            ch = code[j]
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
            elif ch == ";" and depth <= 0:
                break
            j += 1
        for p in range(m.end(), min(j, len(code))):
            if out[p] != "\n":
                out[p] = " "
    return "".join(out)


def child_dir(path):
    """Where a `mod name;` declared in `path` looks for its file.

    A crate root and a `mod.rs` keep their directory; any other file owns a
    directory named after itself (`src/aead.rs` owns `src/aead/`).
    """
    here = os.path.dirname(path)
    base = os.path.basename(path)
    if base in ("mod.rs", "lib.rs", "main.rs", "build.rs"):
        return here
    return os.path.join(here, base[:-3])


def statement_start(code, pos):
    """True when `pos` opens an item: start of text, or after `; } ) ]`, `pub` allowed."""
    i = pos
    while True:
        while i > 0 and code[i - 1] in " \t\r\n":
            i -= 1
        if i > 0 and code[i - 1] == ")":
            depth, j = 0, i - 1
            while j >= 0:
                if code[j] == ")":
                    depth += 1
                elif code[j] == "(":
                    depth -= 1
                    if depth == 0:
                        break
                j -= 1
            k = j - 1
            while k >= 0 and code[k] in " \t":
                k -= 1
            if k >= 2 and code[k - 2:k + 1] == "pub":
                i = k - 2
                continue
            return False
        if i >= 3 and code[i - 3:i] == "pub" and (i == 3 or code[i - 4] not in "A-Za-z0-9_"):
            i -= 3
            continue
        return i == 0 or code[i - 1] in "{;})]"


def attrs_before(code, pos):
    """Attribute spans immediately preceding an item, nearest first.

    Only whitespace, a `pub`/`pub(..)` visibility and further attributes may sit
    between an attribute and its item; a `;`, a brace or any other identifier
    ends the stack. That is what stops one item's #[path] from routing the item
    after it.
    """
    out = []
    i = pos
    while True:
        while i > 0 and code[i - 1] in " \t\r\n":
            i -= 1
        if i >= 3 and code[i - 3:i] == "pub" and (i == 3 or code[i - 4] not in
                                                  "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_"):
            i -= 3
            continue
        if i > 0 and code[i - 1] == ")":
            depth, j, ok = 0, i - 1, False
            while j >= 0:
                if code[j] == ")":
                    depth += 1
                elif code[j] == "(":
                    depth -= 1
                    if depth == 0:
                        ok = True
                        break
                j -= 1
            if ok and j >= 3 and code[j - 3:j] == "pub":
                i = j - 3
                continue
            break
        if i > 0 and code[i - 1] != "]":
            break
        depth, j = 0, i - 1
        while j >= 0:
            if code[j] == "]":
                depth += 1
            elif code[j] == "[":
                depth -= 1
                if depth == 0:
                    break
            j -= 1
        k = j - 1
        while k >= 0 and code[k] in " \t":
            k -= 1
        if k < 0 or code[k] != "#":
            break
        out.append((k, i))
        i = k
    return out


def declared_mods(code, plain, raw, here):
    """Files a `mod name;` declaration pulls in, cfg-filtered out ones excluded.

    A `#[path = "..."]` is read from `raw`: blanking has already emptied the
    literal in `code`, which is why the attribute is located by shape in `code`
    and its value read at the same offsets in `raw`.
    """
    out = []
    for m in MOD_RE.finditer(code):
        name = m.group(1)
        # a `mod` that is not at statement position is part of something else
        if not statement_start(code, m.start()):
            continue
        routed = None
        for start, end in attrs_before(plain, m.start()):
            if PATH_ATTR_SHAPE.match(code, start):
                routed = PATH_ATTR_RAW.match(raw, start)
                break
            if CFG_ATTR_SHAPE.match(code, start):
                # the span bounds the attribute; a greedy regex over the file would
                # swallow the rest of it
                attr = CFG_ATTR_RAW.match(raw, start, end + 1)
                if not attr:
                    continue
                parts = split_top(attr.group(1))
                if len(parts) != 2:
                    continue
                inner = re.match(r'\s*path\s*=\s*"([^"]+)"\s*$', parts[1])
                if inner and (CFG is None or CFG.truth(parts[0]) is not False):
                    out.append(os.path.normpath(os.path.join(here, inner.group(1))))
                continue
        if routed:
            out.append(os.path.normpath(os.path.join(here, routed.group(1))))
            continue
        for cand in (f"{name}.rs", os.path.join(name, "mod.rs")):
            p = os.path.join(here, cand)
            if os.path.exists(p):
                out.append(p)
                break
    return out


def units(root, cfg):
    """Yield (raw, code) for every file the package's build reaches, once each."""
    roots = [os.path.join(root, r) for r in ROOTS if os.path.exists(os.path.join(root, r))]
    if not roots:
        for dirpath, dirnames, filenames in os.walk(root):
            dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS and not d.startswith("."))
            for f in sorted(filenames):
                if f.endswith(".rs"):
                    yield read_unit(os.path.join(dirpath, f), cfg)
        return
    seen, queue = set(), list(roots)
    while queue:
        p = queue.pop()
        if p in seen or not os.path.exists(p) or not p.endswith(".rs"):
            continue
        seen.add(p)
        try:
            raw, code, plain = read_unit(p, cfg)
        except OSError:
            continue
        queue.extend(declared_mods(code, plain, raw, child_dir(p)))
        yield raw, code


def one(args):
    root, features = args
    global CFG
    CFG = None if features is None else Cfg(FACTS, features)
    has_roots = any(os.path.exists(os.path.join(root, r)) for r in ROOTS)
    tot = {"files": 0, "lines": 0, "items": {}, "imports": {}, "names": {},
           "methods": {}, "question_marks": 0, "for_loops": 0, "fallback": not has_roots}
    for raw, code in units(root, CFG):
        r = scan_unit(code)
        tot["files"] += 1
        tot["lines"] += raw.count("\n") + (0 if raw.endswith("\n") else 1)
        for key in ("items", "imports", "names", "methods"):
            for k, v in r[key].items():
                tot[key][k] = tot[key].get(k, 0) + v
        tot["question_marks"] += r["question_marks"]
        tot["for_loops"] += r["for_loops"]
    return tot


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--vendor", required=True, help="directory of extracted crates, one per name-version")
    ap.add_argument("--tree", required=True, help="root tree checkout (scanned as crate 'blueline')")
    ap.add_argument("--census", required=True, help="the compiled-crate census artifact (features per crate)")
    ap.add_argument("--out", required=True, help="JSON output path")
    ap.add_argument("--no-cfg", action="store_true", help="disable the cfg pass (prices what it removes)")
    ap.add_argument("--jobs", type=int, default=2, help="parallel processes (default 2)")
    ap.add_argument("--budget-s", type=int, default=3600, help="wall budget (default 3600)")
    a = ap.parse_args()

    started = time.time()
    try:
        doc = json.load(open(a.census))
        census = {f"{c['name']}-{c['version']}": c for c in doc["crates"]}
    except (OSError, ValueError, KeyError) as e:
        print(json.dumps({"error": f"census artifact unreadable: {e}"}))
        return 2
    # FACTS below describes one host. Evaluating them against a census taken on
    # another triple would silently keep the wrong cfg branches.
    host = doc.get("provenance", {}).get("host_triple")
    if host and host != "x86_64-unknown-linux-gnu":
        print(json.dumps({"error": f"cfg facts are x86_64-unknown-linux-gnu only; census is {host}"}))
        return 2
    if not os.path.isdir(a.vendor) or not os.path.isdir(a.tree):
        print(json.dumps({"error": "vendor or tree directory missing"}))
        return 2

    jobs = []
    for entry in sorted(os.listdir(a.vendor)):
        d = os.path.join(a.vendor, entry)
        if os.path.isdir(d):
            feats = set(census.get(entry, {}).get("features") or [])
            jobs.append((d, None if a.no_cfg else feats))
    jobs.append((a.tree, None if a.no_cfg else set()))

    from multiprocessing import Pool
    with Pool(max(1, a.jobs)) as pool:
        results = pool.map(one, jobs)

    crates = {}
    for (d, _f), tot in zip(jobs, results):
        crates["blueline" if d == a.tree else os.path.basename(d)] = tot
    if time.time() - started > a.budget_s:
        print(json.dumps({"error": "wall budget ran out before the scan finished"}))
        return 3

    sites = sum(sum(c["items"].values()) + sum(c["imports"].values()) for c in crates.values())
    if len(crates) < 10 or sites < 100:
        print(json.dumps({"error": "inventory too small to be this tree", "crates": len(crates),
                          "sites": sites}))
        return 2
    os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
    json.dump(crates, open(a.out, "w"), indent=1, sort_keys=True)
    print(json.dumps({
        "out": a.out,
        "cfg": not a.no_cfg,
        "crates": len(crates),
        "files": sum(c["files"] for c in crates.values()),
        "lines": sum(c["lines"] for c in crates.values()),
        "items": len({k for c in crates.values() for k in c["items"]}),
        "sites": sites,
        "fallback_packages": sorted(k for k, c in crates.items() if c.get("fallback")),
    }))
    return 0


if __name__ == "__main__":
    sys.exit(main())
