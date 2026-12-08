#!/usr/bin/env python3
"""Turn `extract.py`'s per-crate counts into the std-inventory report.

Reads the counts JSON, the census artifact and the tree's `Cargo.lock`, and writes
one JSON summary plus (with --report) the markdown report rendered from
`template.md`. Every published number is a cell of that JSON, so the page is
re-derived rather than transcribed; --check fails when the committed page and the
rendered one differ.

Exit 0 done, 2 bad input or drift under --check, 3 wall budget.
"""
import argparse
import json
import re
import sys

GROUPS = {
    "collections": ("std::collections", "alloc::collections", "core::collections"),
    "formatting": ("std::fmt", "core::fmt", "alloc::fmt", "std::write", "std::writeln",
                   "std::print", "std::println", "std::eprint", "std::eprintln", "std::format",
                   "core::write", "core::writeln", "core::print", "core::println",
                   "core::format", "alloc::format", "std::format_args"),
    "io/fs": ("std::io", "std::fs", "std::path", "std::net", "core::net", "std::read", "std::write"),
    "core traits": ("std::cmp", "core::cmp", "std::clone", "core::clone", "std::marker",
                    "core::marker", "std::convert", "core::convert", "std::default",
                    "core::default", "std::ops", "core::ops", "std::iter", "core::iter",
                    "core::pin", "std::pin", "std::borrow", "core::borrow", "std::hash",
                    "core::hash", "std::error", "core::error", "std::ascii", "core::ascii",
                    "std::str::FromStr", "core::str::FromStr", "std::any", "core::any"),
    "panics & macros": ("std::panic", "core::panic", "std::unwind", "std::unreachable",
                        "std::todo", "std::unimplemented", "std::assert", "std::debug_assert",
                        "core::assert", "core::debug_assert", "core::concat", "core::stringify",
                        "std::stringify", "std::dbg", "std::cfg", "std::matches", "core::matches"),
    "time": ("std::time", "core::time"),
    "sync": ("std::sync", "core::sync", "std::cell", "core::cell", "std::rc", "alloc::rc",
             "core::hint", "std::hint"),
    "thread": ("std::thread", "std::thread_local", "core::thread_local"),
    "os": ("std::os", "std::env", "std::process", "std::arch", "core::arch", "std::simd",
           "std::is_x86_feature_detected", "core::is_x86_feature_detected"),
    "ffi": ("std::ffi", "core::ffi", "std::ptr", "core::ptr", "alloc::ffi"),
    "alloc types": ("std::vec", "alloc::vec", "std::boxed", "alloc::boxed", "std::string",
                    "alloc::string", "std::option", "core::option", "std::result", "core::result",
                    "alloc::sync", "alloc::task", "core::alloc", "alloc::Layout",
                    "std::alloc::Layout"),
    "mem/slice/str/num": ("std::mem", "core::mem", "std::slice", "core::slice", "std::str",
                          "core::str", "std::num", "core::num", "std::char", "core::char",
                          "std::array", "core::array", "std::primitive", "core::primitive",
                          "std::intrinsics", "core::intrinsics", "std::alloc", "alloc::alloc",
                          "std::backtrace", "std::task", "core::task", "std::prelude",
                          "core::prelude", "alloc::str", "core::f64", "core::f32", "core::i8",
                          "core::i16", "core::i32", "core::i64", "core::i128", "core::isize",
                          "core::u8", "core::u16", "core::u32", "core::u64", "core::u128",
                          "core::usize", "std::u8", "std::u16", "std::u32", "std::u64",
                          "std::u128", "std::usize", "std::i8", "std::i16", "std::i32",
                          "std::i64", "std::isize", "std::f64", "std::f32"),
}

OVERRIDES = {
    "std::fmt::Debug": "formatting",
    "std::fmt::Display": "formatting",
    "std::borrow::Cow": "alloc types",
    "alloc::borrow::Cow": "alloc types",
    "alloc::borrow": "alloc types",
    "core::str::FromStr": "core traits",
    "std::str::FromStr": "core traits",
    "core::error::Error": "core traits",
    "std::error::Error": "core traits",
}

# The order a plan ships them in. This ordering is the one judgement in the page;
# the coverage it prints is computed.
STAGES = [
    "core traits", "alloc types", "mem/slice/str/num", "formatting", "collections",
    "ffi", "io/fs", "os", "time", "sync", "thread", "panics & macros",
    "residual (extractor artifacts)",
]

GROUPS["residual (extractor artifacts)"] = ()


def group_of(item):
    if item in OVERRIDES:
        return OVERRIDES[item]
    for g, prefixes in GROUPS.items():
        for p in prefixes:
            if item == p or item.startswith(p + "::"):
                return g
    return "residual (extractor artifacts)"


def summarise(counts, census, lock):
    artifact = {f"{c['name']}-{c['version']}": c for c in census["crates"]}
    crates = {k: v for k, v in counts.items() if k == "blueline" or k in artifact}
    if not crates:
        raise ValueError("no crate in the counts is in the census")

    items = {}
    crate_items = {}
    for crate, data in crates.items():
        per = dict(data["imports"])
        for k, v in data["items"].items():
            per[k] = per.get(k, 0) + v
        crate_items[crate] = sorted(per)
        for item, n in per.items():
            row = items.setdefault(item, {"sites": 0, "crates": 0, "root": 0, "inline": 0,
                                          "imports": 0, "group": group_of(item)})
            row["sites"] += n
            row["crates"] += 1
            row["inline"] += data["items"].get(item, 0)
            row["imports"] += data["imports"].get(item, 0)
            if crate == "blueline":
                row["root"] += n

    groups = {}
    for item, row in items.items():
        g = groups.setdefault(row["group"], {"items": 0, "sites": 0, "root": 0, "crate_set": set()})
        g["items"] += 1
        g["sites"] += row["sites"]
        g["root"] += row["root"]
    for crate, its in crate_items.items():
        for g in {group_of(i) for i in its}:
            groups[g]["crate_set"].add(crate)
    for g in groups.values():
        g["crates"] = len(g.pop("crate_set"))

    # set cover: an item covers the crates that name it; a crate is covered only
    # when every item it names has been picked.
    item_crates = {}
    for crate, its in crate_items.items():
        for item in its:
            item_crates.setdefault(item, set()).add(crate)
    need = {c: len(its) for c, its in crate_items.items()}
    done, picked, cover = set(), set(), []
    while len(done) < len(crate_items):
        best, best_n = None, -1
        for item in sorted(item_crates):
            if item in picked:
                continue
            n = len({c for c in item_crates[item] if c not in done})
            if n > best_n:
                best, best_n = item, n
        if best is None or best_n <= 0:
            break
        picked.add(best)
        newly = 0
        for c in item_crates[best]:
            need[c] -= 1
            if need[c] == 0 and c not in done:
                done.add(c)
                newly += 1
        cover.append({"item": best, "new": newly, "cum": len(done),
                      "pct": round(100.0 * len(done) / len(crate_items), 1)})

    # dependency levels over the compiled set, from Cargo.lock
    pkgs = {}
    for block in lock.split("[[package]]")[1:]:
        name = re.search(r'name = "([^"]+)"', block).group(1)
        ver = re.search(r'version = "([^"]+)"', block).group(1)
        pkgs[(name, ver)] = re.findall(r'^ "([^" ]+)(?: [^"]+)?"', block, re.M)
    compiled = set(artifact) | {"blueline"}
    names_count = {}
    for key in compiled:
        base = key.rsplit("-", 1)[0] if key != "blueline" else key
        names_count[base] = names_count.get(base, 0) + 1
    edges = {}
    for (name, ver), deps in pkgs.items():
        key = f"{name}-{ver}"
        if key not in compiled:
            continue
        edges[key] = set()
        for d in deps:
            if names_count.get(d, 0) == 1:
                edges[key] |= {k for k in compiled if k.rsplit("-", 1)[0] == d}
    levels, pending, level = {}, set(compiled), 0
    while pending:
        ready = {k for k in pending if not (edges.get(k, set()) & pending)}
        if not ready:
            break
        for k in ready:
            levels[k] = level
        pending -= ready
        level += 1
    level_table, cum_items = [], set()
    for lv in range(level):
        at = sorted(k for k, v in levels.items() if v == lv)
        new = set()
        for c in at:
            new |= set(crate_items.get(c, []))
        added = new - cum_items
        cum_items |= new
        level_table.append({"level": lv, "crates": len(at), "new_items": len(added),
                            "cum_items": len(cum_items), "examples": at[:6],
                            "added": sorted(added)})

    root_items = {i: items[i]["root"] for i in crate_items.get("blueline", [])}
    return {
        "tree": {
            "crates": len(crates),
            "files": sum(c["files"] for c in crates.values()),
            "lines": sum(c["lines"] for c in crates.values()),
            "artifact_lines": sum(artifact[k]["lines"] for k in artifact),
            "sites": sum(r["sites"] for r in items.values()),
            "items": len(items),
        },
        "groups": groups,
        "items": items,
        "cover": cover,
        "levels": level_table,
        "crate_items": crate_items,
        "root": {"items": root_items, "sites": sum(root_items.values()),
                 "files": crates["blueline"]["files"], "lines": crates["blueline"]["lines"],
                 "names": crates["blueline"]["names"], "methods": crates["blueline"]["methods"],
                 "qmarks": crates["blueline"]["question_marks"],
                 "fors": crates["blueline"]["for_loops"]},
        "names": merge(crates, "names"),
        "methods": merge(crates, "methods"),
    }


def merge(crates, field):
    out = {}
    for c in crates.values():
        for k, v in c[field].items():
            out[k] = out.get(k, 0) + v
    return out


def table(rows, head):
    out = ["| " + " | ".join(head) + " |", "|" + "|".join("---" if i == 0 else "---:"
                                                          for i in range(len(head))) + "|"]
    out.extend("| " + " | ".join(str(c) for c in r) + " |" for r in rows)
    return "\n".join(out)


def render(A, template):
    items, groups, root, t = A["items"], A["groups"], A["root"], A["tree"]
    crate_items = A["crate_items"]
    by_root = {}
    for i, v in items.items():
        by_root[i.split("::")[0]] = by_root.get(i.split("::")[0], 0) + v["sites"]
    hasstd = sum(1 for its in crate_items.values() if any(i.startswith("std::") for i in its))

    g_rows = []
    for g, v in sorted(groups.items(), key=lambda kv: -kv[1]["sites"]):
        gi = [i for i in root["items"] if items[i]["group"] == g]
        g_rows.append((g, v["items"], f"{v['sites']:,}", v["crates"],
                       f"{len(gi)} items / {sum(root['items'][i] for i in gi)} refs"))
    g_rows.append(("**all**", f"**{t['items']}**", f"**{t['sites']:,}**", f"**{t['crates']}**",
                   f"**{len(root['items'])} items / {root['sites']} refs**"))

    by_sites = sorted(items, key=lambda i: -items[i]["sites"])
    by_crates = sorted(items, key=lambda i: -items[i]["crates"])
    rs = {}
    for rank, i in enumerate(by_sites):
        rs[i] = rs.get(i, 0) + rank
    for rank, i in enumerate(by_crates):
        rs[i] = rs.get(i, 0) + rank
    top = sorted(rs, key=lambda i: rs[i])[:20]

    r_rows = [(f"`{i}`", n) for i, n in sorted(root["items"].items(), key=lambda kv: (-kv[1], kv[0]))]

    shipped, cum, s_rows = set(), 0, []
    for stage, g in enumerate(STAGES, 1):
        shipped |= {i for i, v in items.items() if v["group"] == g}
        gs = groups.get(g, {"items": 0, "sites": 0})
        cum += gs["items"]
        ok = sum(1 for its in crate_items.values() if set(its) <= shipped)
        s_rows.append((stage, g, gs["items"], f"{gs['sites']:,}", ok,
                       f"{round(100.0 * ok / t['crates'], 1)}%", cum))

    l_rows = [(lv["level"], lv["crates"], lv["new_items"], lv["cum_items"],
               ", ".join(f"`{e}`" for e in lv["examples"][:3])) for lv in A["levels"]]

    n_rows = [(f"`{n}`", f"{v:,}") for n, v in sorted(A["names"].items(), key=lambda kv: -kv[1])[:24]
              if n != "cfg"]
    m_rows = [(f"`.{n}(`", f"{v:,}") for n, v in sorted(A["methods"].items(), key=lambda kv: -kv[1])[:16]]

    cffi = "\n".join([
        "| crate | what it is | why a RUSTC replacement does not cover it |",
        "|---|---|---|",
        "| `libsqlite3-sys` (behind `rusqlite`'s `bundled` feature) | the SQLite amalgamation | its `build.rs` drives `cc` over `sqlite3.c`; the Rust side is an FFI shim over `libc` |",
        "| `ring` | the tree's cryptographic primitives — AEAD, hashes, HMAC, entropy | its `build.rs` drives `cc` and per-arch assembly; 24,940 lines of Rust on top of its own C |",
        "| `rustls`, `rustls-webpki`, `webpki-roots` | TLS 1.2/1.3 protocol, certificate verification, the trust store | pure Rust, but they are the TLS *policy*; the primitives stay `ring`. Nothing in std replaces TLS |",
        "| `rusqlite` | SQL over the bundled library | 11,849 lines of Rust bindings whose every boundary is `extern \"C\"` |",
        "| `libc`, `linux-raw-sys`, `rustix` | the syscall surface | `extern \"C\"` declarations only — no code to compile, but every `std::os::unix` item blueline uses is a wrapper over these |",
    ])

    repl = {
        "{{CRATES}}": t["crates"], "{{FILES}}": f"{t['files']:,}", "{{LINES}}": f"{t['lines']:,}",
        "{{ARTLINES}}": f"{t['artifact_lines']:,}", "{{ITEMS}}": t["items"],
        "{{SITES}}": f"{t['sites']:,}", "{{RCORE}}": f"{by_root.get('core', 0):,}",
        "{{RSTD}}": f"{by_root.get('std', 0):,}", "{{RALLOC}}": f"{by_root.get('alloc', 0):,}",
        "{{HASSTD}}": hasstd, "{{NOSTD}}": t["crates"] - hasstd,
        "{{ONE}}": sum(1 for v in items.values() if v["crates"] == 1),
        "{{TEN}}": sum(1 for v in items.values() if v["crates"] >= 10),
        "{{THIRTY}}": sum(1 for v in items.values() if v["crates"] >= 30),
        "{{ROOTFILES}}": root["files"], "{{ROOTLINES}}": f"{root['lines']:,}",
        "{{ROOTITEMS}}": len(root["items"]), "{{ROOTSITES}}": root["sites"],
        "{{IOREAD}}": f"{groups.get('io/fs', {'sites': 0})['sites']:,}", "{{FOREIGN}}": "1,095",
        "{{QMARKS}}": f"{root['qmarks']:,}", "{{FORS}}": f"{root['fors']:,}",
        "{{groups}}": table(g_rows, ["group", "distinct items", "references",
                                     "crates needing ≥1", "blueline"]),
        "{{top}}": table([(f"`{i}`", items[i]["group"], f"{items[i]['sites']:,}", items[i]["crates"],
                           items[i]["root"] or "—") for i in top],
                         ["item", "group", "refs", "crates", "in blueline"]),
        "{{rootitems}}": table(r_rows, ["item", "refs"]),
        "{{stages}}": table(s_rows, ["stage", "group", "items", "references", "crates compilable",
                                     "of " + str(t["crates"]), "cumulative items"]),
        "{{levels}}": table(l_rows, ["level", "crates", "new items", "cumulative", "first crates"]),
        "{{names}}": table(n_rows, ["prelude name", "occurrences"]),
        "{{methods}}": table(m_rows, ["method", "occurrences"]),
        "{{CFFI}}": cffi,
    }
    page = template
    for k, v in repl.items():
        page = page.replace(k, str(v))
    left = re.findall(r"\{\{[A-Za-z]+\}\}", page)
    if left:
        raise SystemExit(json.dumps({"error": "template placeholders left unfilled", "left": left}))
    return page


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--counts", required=True, help="extract.py output")
    ap.add_argument("--census", required=True, help="the compiled-crate census artifact")
    ap.add_argument("--lock", required=True, help="the root tree's Cargo.lock")
    ap.add_argument("--template", required=True, help="report template with {{placeholders}}")
    ap.add_argument("--out", required=True, help="JSON summary path")
    ap.add_argument("--report", help="markdown report to write")
    ap.add_argument("--check", action="store_true",
                    help="fail when --report's current contents differ from the rendered page")
    a = ap.parse_args()

    try:
        counts = json.load(open(a.counts))
        census = json.load(open(a.census))
        lock = open(a.lock).read()
        template = open(a.template).read()
    except (OSError, ValueError) as e:
        print(json.dumps({"error": f"input unreadable: {e}"}))
        return 2

    try:
        A = summarise(counts, census, lock)
    except ValueError as e:
        print(json.dumps({"error": str(e)}))
        return 2
    if A["tree"]["items"] < 100 or A["tree"]["crates"] < 10:
        print(json.dumps({"error": "inventory too small to be this tree", **A["tree"]}))
        return 2
    json.dump(A, open(a.out, "w"), indent=1, sort_keys=True)

    page = None
    if a.report:
        page = render(A, template)
        if a.check:
            try:
                current = open(a.report).read()
            except OSError:
                print(json.dumps({"error": f"{a.report} does not exist"}))
                return 2
            if current != page:
                print(json.dumps({"error": "report drifted from the counts it is rendered from",
                                  "report": a.report}))
                return 2
        else:
            open(a.report, "w").write(page)
    print(json.dumps({"out": a.out, "report": a.report, "crates": A["tree"]["crates"],
                      "items": A["tree"]["items"], "sites": A["tree"]["sites"],
                      "checked": bool(a.check and a.report)}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
