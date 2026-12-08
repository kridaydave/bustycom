#!/usr/bin/env python3
"""Extract every std/core/alloc path a crate tree names, per crate, mechanically.

For each crate in `--vendor` plus the root tree in `--tree`, read every `.rs` file
the package ships under `src/` (plus a root `build.rs`), and:

  1. blank comments and string/char/raw-string literals with a scanner, so prose
     and `panic!` text never count;
  2. blank items whose `#[cfg(...)]` is false for the host, using the crate's
     recorded feature set from the census artifact, so windows/wasi and
     `#[cfg(test)]` bodies do not count;
  3. parse every `use` tree into leaf paths and match every qualified
     `std::`/`core::`/`alloc::` path outside a `use` statement;
  4. count bare identifiers for a fixed prelude-name list, and `.method(`
     call sites for a fixed std-trait-method list, which are the surface a path
     extractor cannot see.

Item keys truncate after the first upper-cased segment, so
`std::collections::HashMap::new` is `std::collections::HashMap` and
`std::mem::swap` keeps its full path.

Output is one JSON object keyed by `name-version` (`blueline` for the root tree),
each holding `items` (inline path sites), `imports` (use-tree leaves), `names`,
`methods`, `files`, `lines`. Exit 0 done, 2 bad input, 3 wall budget.
"""
import argparse
import json
import os
import re
import sys
import time

SKIP_DIRS = {"tests", "examples", "benches", "fuzz", "target", "scripts"}

PATH_RE = re.compile(r"(?<![\w:])(std|core|alloc)::[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*")
USE_RE = re.compile(r"(?:^|[;{}\)])\s*(?:pub(?:\([^)]*\))?\s+)?use\s+([^;{}]+?);")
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


class Cfg:
    def __init__(self, facts, features):
        self.facts = dict(facts)
        self.features = set(features)

    def eval(self, body):
        try:
            return self._expr(body)
        except Exception:
            return True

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
            return key in self.facts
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


def strip_cfg(code, cfg):
    """Blank out items whose #[cfg(...)] is false on this target."""
    out = list(code)
    for m in CFG_ATTR.finditer(code):
        if cfg.eval(m.group(1)):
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
        if ch == "{":
            depth += 1
        elif ch == "}":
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
    depth = 0
    for idx, ch in enumerate(body):
        if ch == "{":
            if depth == 0:
                prefix = body[:idx].rstrip().rstrip(":")
                inner = body[idx + 1:body.rindex("}")]
                out = []
                for leaf in split_top(inner):
                    if leaf == "self":
                        out.append(prefix)
                    else:
                        out.extend(prefix + "::" + sub if prefix else sub
                                   for sub in use_leaves(leaf))
                return out
            depth += 1
        elif ch == "}":
            depth -= 1
    return [body]


def item_key(path):
    segs = path.split("::")
    for i in range(1, len(segs)):
        if segs[i][:1].isupper():
            return "::".join(segs[:i + 1])
    return path


def tree_files(root):
    for dirpath, dirnames, filenames in os.walk(root):
        rel = os.path.relpath(dirpath, root)
        dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS and not d.startswith("."))
        if rel == ".":
            dirnames[:] = [d for d in dirnames if d == "src"]
        elif rel.split(os.sep)[0] != "src":
            continue
        for f in sorted(filenames):
            if f.endswith(".rs"):
                yield os.path.join(dirpath, f)


NAME_PATS = [(n, re.compile(r"(?<![\w:.])" + re.escape(n) + r"\b")) for n in PRELUDE]
METHOD_PATS = [(n, re.compile(r"\." + re.escape(n) + r"\s*\(")) for n in METHODS]


def scan(path):
    try:
        text = open(path, encoding="utf-8", errors="replace").read()
    except OSError:
        return None
    code = blank_noncode(text)
    if CFG is not None:
        code = strip_cfg(code, CFG)
    items, imports = {}, {}
    for m in USE_RE.finditer(code):
        for leaf in use_leaves(m.group(1)):
            if leaf.split("::")[0] in ("std", "core", "alloc"):
                k = item_key(leaf)
                imports[k] = imports.get(k, 0) + 1
    inline = list(code)
    for m in USE_RE.finditer(code):
        for p in range(m.start(1), m.end(1)):
            inline[p] = " "
    for m in PATH_RE.finditer("".join(inline)):
        k = item_key(m.group(0))
        items[k] = items.get(k, 0) + 1
    return {
        "lines": text.count("\n") + 1,
        "items": items,
        "imports": imports,
        "names": {n: len(p.findall(code)) for n, p in NAME_PATS if p.findall(code)},
        "methods": {n: len(p.findall(code)) for n, p in METHOD_PATS if p.findall(code)},
        "question_marks": len(re.findall(r"\?", code)),
        "for_loops": len(re.findall(r"\bfor\b[^\n;{]{0,120}\bin\b", code)),
    }


def one(args):
    root, features = args
    global CFG
    CFG = Cfg(FACTS, features)
    tot = {"files": 0, "lines": 0, "items": {}, "imports": {}, "names": {},
           "methods": {}, "question_marks": 0, "for_loops": 0}
    for f in tree_files(root):
        r = scan(f)
        if not r:
            continue
        tot["files"] += 1
        tot["lines"] += r["lines"]
        for key in ("items", "imports"):
            for k, v in r[key].items():
                tot[key][k] = tot[key].get(k, 0) + v
        for key in ("names", "methods"):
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
    ap.add_argument("--jobs", type=int, default=2, help="parallel processes (default 2)")
    ap.add_argument("--budget-s", type=int, default=3600, help="wall budget (default 3600)")
    a = ap.parse_args()

    started = time.time()
    try:
        census = {f"{c['name']}-{c['version']}": c for c in json.load(open(a.census))["crates"]}
    except (OSError, ValueError, KeyError) as e:
        print(json.dumps({"error": f"census artifact unreadable: {e}"}))
        return 2
    if not os.path.isdir(a.vendor) or not os.path.isdir(a.tree):
        print(json.dumps({"error": "vendor or tree directory missing"}))
        return 2

    jobs = []
    for entry in sorted(os.listdir(a.vendor)):
        d = os.path.join(a.vendor, entry)
        if os.path.isdir(d):
            jobs.append((d, set(census.get(entry, {}).get("features") or [])))
    jobs.append((a.tree, set()))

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
        "crates": len(crates),
        "files": sum(c["files"] for c in crates.values()),
        "lines": sum(c["lines"] for c in crates.values()),
        "items": len({k for c in crates.values() for k in c["items"]}),
        "sites": sites,
    }))
    return 0


if __name__ == "__main__":
    sys.exit(main())
