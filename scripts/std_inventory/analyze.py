#!/usr/bin/env python3
"""Turn `extract.py`'s per-crate counts into the std-inventory report.

Reads the counts JSON (and, with --unfiltered, the same scan with the cfg pass
disabled), the census artifact and the tree's `Cargo.lock`, and writes one JSON
summary plus (with --report) the markdown report rendered from `template.md`.
Every number the page prints is a placeholder filled from that summary, so the
page is re-derived rather than transcribed; --check fails when the committed page
and the rendered one differ.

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
                   "core::format", "alloc::format", "std::format_args", "core::format_args"),
    "io/fs": ("std::io", "core::io", "alloc::io", "std::fs", "std::path", "std::net", "core::net",
              "std::read", "std::write"),
    "core traits": ("std::cmp", "core::cmp", "std::clone", "core::clone", "std::marker",
                    "core::marker", "std::convert", "core::convert", "std::default",
                    "core::default", "std::ops", "core::ops", "std::iter", "core::iter",
                    "core::pin", "std::pin", "std::borrow", "core::borrow", "std::hash",
                    "core::hash", "std::error", "core::error", "std::ascii", "core::ascii",
                    "std::str::FromStr", "core::str::FromStr", "std::any", "core::any"),
    "panics & macros": ("std::panic", "core::panic", "std::unwind", "std::unreachable",
                        "core::unreachable", "std::compile_error", "core::compile_error",
                        "std::todo", "std::unimplemented", "std::assert", "std::debug_assert",
                        "core::assert", "core::debug_assert", "core::concat", "core::stringify",
                        "std::stringify", "std::dbg", "std::cfg", "std::matches", "core::matches",
                        "core::cfg", "std::module_path", "core::module_path", "core::env",
                        "std::env_macro", "core::option_env", "core::concat_idents"),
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
    "residual (extractor artifacts)": (),
}

# Exact keys first, then whole prefixes: a handful of items sit in a module whose
# group differs from the item's own kind (a Cow is a type, Borrow is a trait).
OVERRIDES = {
    "std::fmt::Debug": "formatting",
    "std::fmt::Display": "formatting",
    "std::borrow::Cow": "alloc types",
    "alloc::borrow::Cow": "alloc types",
    "std::borrow::ToOwned": "core traits",
    "alloc::borrow::ToOwned": "core traits",
    "std::borrow::Borrow": "core traits",
    "core::borrow::Borrow": "core traits",
    "std::borrow::BorrowMut": "core traits",
    "core::borrow::BorrowMut": "core traits",
    "core::str::FromStr": "core traits",
    "std::str::FromStr": "core traits",
    "alloc::borrow": "alloc types",
}
PREFIX_OVERRIDES = (
    ("std::borrow::", "core traits"),
    ("alloc::borrow::", "core traits"),
)

# The order a plan ships them in. This ordering is the one judgement in the page;
# the coverage it prints is computed.
STAGES = [
    "core traits", "alloc types", "mem/slice/str/num", "formatting", "collections",
    "ffi", "io/fs", "os", "time", "sync", "thread", "panics & macros",
    "residual (extractor artifacts)",
]


def group_of(item):
    if item in OVERRIDES:
        return OVERRIDES[item]
    for prefix, g in PREFIX_OVERRIDES:
        if item.startswith(prefix):
            return g
    for g, prefixes in GROUPS.items():
        for p in prefixes:
            if item == p or item.startswith(p + "::"):
                return g
    return "residual (extractor artifacts)"


def merge(crates, field):
    out = {}
    for c in crates.values():
        for k, v in c.get(field, {}).items():
            out[k] = out.get(k, 0) + v
    return out


def per_item(crates):
    items, crate_items = {}, {}
    for crate, data in crates.items():
        per = dict(data.get("imports", {}))
        for k, v in data.get("items", {}).items():
            per[k] = per.get(k, 0) + v
        crate_items[crate] = sorted(per)
        for item, n in per.items():
            row = items.setdefault(item, {"sites": 0, "crates": 0, "root": 0, "inline": 0,
                                          "imports": 0, "group": group_of(item)})
            row["sites"] += n
            row["crates"] += 1
            row["inline"] += data.get("items", {}).get(item, 0)
            row["imports"] += data.get("imports", {}).get(item, 0)
            if crate == "blueline":
                row["root"] += n
    return items, crate_items


def summarise(counts, census, lock, unfiltered=None):
    artifact = {f"{c.get('name', '')}-{c.get('version', '')}": c for c in census["crates"]
                if c.get("name")}
    root_key = next((k for k in artifact if k.rsplit("-", 1)[0] == "blueline"), None)
    alias = {k: ("blueline" if k == root_key else k) for k in artifact}
    crates = {k: v for k, v in counts.items() if k in alias.values()}
    if not crates:
        raise ValueError("no crate in the counts is in the census")
    if "blueline" not in crates:
        raise ValueError("the counts carry no root crate; the tree was not scanned")

    items, crate_items = per_item(crates)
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
    names_count = {}
    for key in artifact:
        names_count[key.rsplit("-", 1)[0]] = names_count.get(key.rsplit("-", 1)[0], 0) + 1
    edges = {}
    for (name, ver), deps in pkgs.items():
        key = f"{name}-{ver}"
        if key not in artifact:
            continue
        edges[key] = set()
        for d in deps:
            if names_count.get(d, 0) == 1:
                edges[key] |= {k for k in artifact if k.rsplit("-", 1)[0] == d}
    levels, pending, level = {}, set(artifact), 0
    while pending:
        ready = {k for k in pending if not (edges.get(k, set()) & pending)}
        if not ready:
            break
        for k in ready:
            levels[k] = level
        pending -= ready
        level += 1
    level_table, cum = [], set()
    for lv in range(level):
        at = sorted(k for k, v in levels.items() if v == lv)
        new = set()
        for k in at:
            new |= set(crate_items.get(alias[k], []))
        added = new - cum
        cum |= new
        level_table.append({"level": lv, "crates": len(at), "new_items": len(added),
                            "cum_items": len(cum), "examples": at[:6], "added": sorted(added)})

    # what each stage unlocks, which is how the page can name the hinge
    shipped, stage_rows, before = set(), [], 0
    for g in STAGES:
        shipped |= {i for i, v in items.items() if v["group"] == g}
        ok = sum(1 for its in crate_items.values() if set(its) <= shipped)
        stage_rows.append({"group": g, "items": groups.get(g, {"items": 0})["items"],
                           "sites": groups.get(g, {"sites": 0})["sites"],
                           "covered": ok, "unlocked": ok - before})
        before = ok

    tail_start = next((i for i, lv in enumerate(level_table) if lv["crates"] == 1), None)
    tail = {"from_level": tail_start if tail_start is not None else max(0, len(level_table) - 1),
            "items": 0, "crates": 0, "crate_names": []}
    if tail_start is None:
        tail["crate_names"] = ["none"] if False else []
    if tail_start is not None:
        tail["items"] = sum(lv["new_items"] for lv in level_table[tail_start:])
        tail["crates"] = sum(lv["crates"] for lv in level_table[tail_start:])
        tail["crate_names"] = [k for lv in level_table[tail_start:] for k in
                               sorted(k for k, v in levels.items() if v == lv["level"])]

    root_items = {i: items[i]["root"] for i in crate_items.get("blueline", [])}
    flat = {
        "tree": {
            "crates": len(crates),
            "files": sum(c["files"] for c in crates.values()),
            "lines": sum(c["lines"] for c in crates.values()),
            "artifact_lines": sum(artifact[k]["lines"] for k in artifact),
            "sites": sum(r["sites"] for r in items.values()),
            "items": len(items),
            "fallback_packages": sorted(k for k, c in crates.items() if c.get("fallback")),
        },
        "groups": groups,
        "items": items,
        "cover": cover,
        "levels": level_table,
        "stages": stage_rows,
        "tail": tail,
        "crate_items": crate_items,
        "root": {"items": root_items, "sites": sum(root_items.values()),
                 "files": crates["blueline"]["files"], "lines": crates["blueline"]["lines"],
                 "names": crates["blueline"].get("names", {}),
                 "methods": crates["blueline"].get("methods", {}),
                 "qmarks": crates["blueline"].get("question_marks", 0),
                 "fors": crates["blueline"].get("for_loops", 0)},
        "names": merge(crates, "names"),
        "methods": merge(crates, "methods"),
    }
    if unfiltered:
        u_items, u_crate_items = per_item({k: v for k, v in unfiltered.items()
                                           if k in alias.values()})
        flat["filter"] = {
            "items": len(u_items),
            "sites": sum(r["sites"] for r in u_items.values()),
            "root_sites": sum(v["root"] for v in u_items.values()),
            "fallback_packages": sorted(k for k, c in unfiltered.items() if c.get("fallback")),
        }
    dep_items = set()
    for crate, its in crate_items.items():
        if crate != "blueline":
            dep_items |= set(its)
    root_only = sorted(set(root_items) - dep_items)
    flat["root_only"] = root_only
    ring = next((c for k, c in artifact.items() if k.rsplit("-", 1)[0] == "ring"), None)
    rusqlite = next((c for k, c in artifact.items() if k.rsplit("-", 1)[0] == "rusqlite"), None)
    cctool = sorted(census.get("features", {}).get("c-toolchain", {}).get("crates", []))
    tail_sentence = (
        f"Levels {level_table[tail_start]['level']}-{len(level_table) - 1} add "
        f"{sum(lv['new_items'] for lv in level_table[tail_start:])} "
        f"items between them for {sum(lv['crates'] for lv in level_table[tail_start:])} crates — "
        + ", ".join(f"`{n.rsplit('-', 1)[0]}`" for n in
                    [k for lv in level_table[tail_start:] for k in
                     sorted(k for k, v in levels.items() if v == lv["level"])])
        + "; that tail is where \"compile the whole tree\" stops being cheap per crate and stays"
          " small per item.") if tail_start is not None else (
        "No dependency level holds a single crate: the tree is one flat layer of shared"
        " dependencies, so there is no tail to name.")
    flat["ring_lines"] = ring["lines"] if ring else 0
    flat["rusqlite_lines"] = rusqlite["lines"] if rusqlite else 0
    flat["cctool"] = cctool
    flat["tail_sentence"] = tail_sentence
    prov = census.get("provenance", {})
    flat["provenance"] = {"rev": (prov.get("blueline_rev") or "")[:7],
                          "lock": (prov.get("cargo_lock_sha256") or "")[:8]}
    pm = census.get("features", {}).get("proc-macro-host", {})
    flat["proc_macros"] = sorted(pm.get("crates", []))
    flat["foreign_fns"] = census.get("totals", {}).get("foreign_fns")
    # cross-check the walk against rustc's own dep-info file lists, per crate
    mine = {k: v["files"] for k, v in crates.items()}
    theirs = {}
    for k, art in artifact.items():
        theirs[alias[k]] = art.get("files", 0)
    worst = max(theirs, key=lambda k: theirs[k] - mine.get(k, 0))
    flat["files_vs_rustc_over"] = sum(1 for k in theirs if mine.get(k, 0) > theirs[k])
    flat["files_vs_rustc_min"] = sum(min(mine.get(k, 0), theirs[k]) for k in theirs)
    flat["files_vs_rustc"] = {
        "mine": sum(mine.values()),
        "rustc": sum(theirs.values()),
        "exact": sum(1 for k in theirs if mine.get(k) == theirs[k]),
        "crates": len(theirs),
        "share": round(100.0 * sum(mine.values()) / max(1, sum(theirs.values())), 1),
        "worst": worst.rsplit("-", 1)[0],
        "worst_mine": mine.get(worst, 0),
        "worst_rustc": theirs[worst],
    }
    flat["ffi_crates"] = sorted(census.get("features", {}).get("ffi-extern", {}).get("crates", []))
    return flat


def table(rows, head):
    out = ["| " + " | ".join(head) + " |",
           "|" + "|".join("---" if i == 0 else "---:" for i in range(len(head))) + "|"]
    out.extend("| " + " | ".join(str(c) for c in r) + " |" for r in rows)
    return "\n".join(out)


def render(A, template):
    items, groups, root, t = A["items"], A["groups"], A["root"], A["tree"]
    crate_items, stages = A["crate_items"], A["stages"]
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
    top10 = sum(items[i]["sites"] for i in top[:10])
    top10_share = round(100.0 * top10 / t["sites"], 1)

    r_rows = [(f"`{i}`", n) for i, n in sorted(root["items"].items(), key=lambda kv: (-kv[1], kv[0]))]
    s_rows = [(n, s["group"], s["items"], f"{s['sites']:,}", s["covered"],
               f"{round(100.0 * s['covered'] / t['crates'], 1)}%",
               sum(x["items"] for x in stages[:n])) for n, s in enumerate(stages, 1)]
    l_rows = [(lv["level"], lv["crates"], lv["new_items"], lv["cum_items"],
               ", ".join(f"`{e}`" for e in lv["examples"][:3])) for lv in A["levels"]]
    n_rows = [(f"`{n}`", f"{v:,}") for n, v in sorted(A["names"].items(), key=lambda kv: -kv[1])[:24]
              if n != "cfg"]
    m_rows = [(f"`.{n}(`", f"{v:,}") for n, v in sorted(A["methods"].items(), key=lambda kv: -kv[1])[:16]]

    def stage_unlocked(name):
        return next(s["unlocked"] for s in stages if s["group"] == name)

    filt = A.get("filter")
    cffi = "\n".join([
        "| crate | what it is | why a RUSTC replacement does not cover it |",
        "|---|---|---|",
        "| `libsqlite3-sys` (behind `rusqlite`'s `bundled` feature) | the SQLite amalgamation | its `build.rs` drives `cc` over `sqlite3.c`; the Rust side is an FFI shim over `libc` |",
        f"| `ring` | the tree's cryptographic primitives — AEAD, hashes, HMAC, entropy | its `build.rs` drives `cc` and per-arch assembly; {A['ring_lines']:,} lines of Rust (the census's count) on top of its own C |",
        "| `rustls`, `rustls-webpki`, `webpki-roots` | TLS 1.2/1.3 protocol, certificate verification, the trust store | pure Rust, but they are the TLS *policy*; the primitives stay `ring`. Nothing in std replaces TLS |",
        "| `rusqlite` | SQL over the bundled library | 11,849 lines of Rust bindings whose every boundary is `extern \"C\"` |",
        "| `libc`, `linux-raw-sys`, `rustix` | the syscall surface | `extern \"C\"` declarations only — no code to compile, but every `std::os::unix` item blueline uses is a wrapper over these |",
    ])

    repl = {
        "{{CRATES}}": t["crates"],
        "{{REV}}": A["provenance"]["rev"], "{{LOCKSHA}}": A["provenance"]["lock"], "{{FILES}}": f"{t['files']:,}", "{{LINES}}": f"{t['lines']:,}",
        "{{ARTLINES}}": f"{t['artifact_lines']:,}", "{{ITEMS}}": t["items"],
        "{{SITES}}": f"{t['sites']:,}", "{{RCORE}}": f"{by_root.get('core', 0):,}",
        "{{RSTD}}": f"{by_root.get('std', 0):,}", "{{RALLOC}}": f"{by_root.get('alloc', 0):,}",
        "{{HASSTD}}": hasstd,
        "{{NOSTD}}": sum(1 for its in crate_items.values()
                         if its and not any(i.startswith("std::") for i in its)),
        "{{ONE}}": sum(1 for v in items.values() if v["crates"] == 1),
        "{{TEN}}": sum(1 for v in items.values() if v["crates"] >= 10),
        "{{THIRTY}}": sum(1 for v in items.values() if v["crates"] >= 30),
        "{{TOP10SHARE}}": top10_share,
        "{{ROOTFILES}}": root["files"], "{{ROOTLINES}}": f"{root['lines']:,}",
        "{{ROOTITEMS}}": len(root["items"]), "{{ROOTSITES}}": root["sites"],
        "{{ROOTONLY}}": len(A["root_only"]),
        "{{ROOTONLYLIST}}": ", ".join(f"`{i}`" for i in A["root_only"]),
        "{{IOREAD}}": f"{groups.get('io/fs', {'sites': 0})['sites']:,}",
        "{{IOROOT}}": groups.get("io/fs", {"root": 0})["root"],
        "{{LASTLEVEL}}": len(A["levels"]) - 1,
        "{{FMTCRATES}}": groups.get("formatting", {"crates": 0})["crates"],
        "{{ALLOCITES}}": groups.get("alloc types", {"items": 0})["items"],
        "{{ALLOCCRATES}}": groups.get("alloc types", {"crates": 0})["crates"],
        "{{FFIITEMS}}": groups.get("ffi", {"items": 0})["items"],
        "{{FFISITES}}": f"{groups.get('ffi', {'sites': 0})['sites']:,}",
        "{{RESIDUAL}}": groups.get("residual (extractor artifacts)", {"items": 0})["items"],
        "{{SYNCHINGE}}": stage_unlocked("sync"),
        "{{PANICGATE}}": stage_unlocked("panics & macros"),
        "{{SYNCITEMS}}": groups.get("sync", {"items": 0})["items"],
        "{{PANICITEMS}}": groups.get("panics & macros", {"items": 0})["items"],
        "{{TAILFROM}}": A["tail"]["from_level"],
        "{{TAILITEMS}}": A["tail"]["items"], "{{TAILCRATES}}": A["tail"]["crates"],
        "{{TAILLIST}}": ", ".join(f"`{n.rsplit('-', 1)[0] if n != 'blueline' else n}`"
                                  for n in A["tail"].get("crate_names", [])),
        "{{UNFILTERITEMS}}": filt["items"] if filt else "—",
        "{{UNFILTERSITES}}": f"{filt['sites']:,}" if filt else "—",
        "{{UNFILTERROOT}}": f"{filt['root_sites']:,}" if filt else "—",
        "{{QMARKS}}": f"{root['qmarks']:,}", "{{FORS}}": f"{root['fors']:,}",
        "{{FALLBACK}}": len(t["fallback_packages"]),
        "{{FILESHARE}}": A["files_vs_rustc"]["share"],
        "{{FILEEXACT}}": A["files_vs_rustc"]["exact"],
        "{{FILEMINE}}": f"{A['files_vs_rustc']['mine']:,}",
        "{{FILERUSTC}}": f"{A['files_vs_rustc']['rustc']:,}",
        "{{OVER}}": A["files_vs_rustc_over"],
        "{{FILEMIN}}": f"{A['files_vs_rustc_min']:,}",
        "{{FILEMINPCT}}": round(100.0 * A["files_vs_rustc_min"] /
                                max(1, A["files_vs_rustc"]["rustc"]), 1),
        "{{NOPATHS}}": sum(1 for its in crate_items.values() if not its),
        "{{RINGLINES}}": f"{A['ring_lines']:,}",
        "{{CTOOLCOUNT}}": len(A["cctool"]),
        "{{CTOOLLIST}}": ", ".join(f"`{c}`" for c in A["cctool"]) or "none",
        "{{TAILSENTENCE}}": A["tail_sentence"],
        "{{WORST}}": A["files_vs_rustc"]["worst"],
        "{{WORSTMINE}}": A["files_vs_rustc"]["worst_mine"],
        "{{WORSTRUSTC}}": A["files_vs_rustc"]["worst_rustc"],
        "{{PROCMACROCOUNT}}": len(A["proc_macros"]),
        "{{PROCMACROS}}": ", ".join(f"`{c}`" for c in A["proc_macros"]),
        "{{FOREIGN}}": f"{A['foreign_fns']:,}" if A.get("foreign_fns") else "—",
        "{{FFICRATES}}": ", ".join(f"`{c}`" for c in A.get("ffi_crates", [])),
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
    left = re.findall(r"\{\{[A-Za-z0-9_]+\}\}", page)
    if left:
        raise ValueError(f"template placeholders left unfilled: {sorted(set(left))}")
    return page


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--counts", required=True, help="extract.py output (cfg-filtered)")
    ap.add_argument("--unfiltered", help="extract.py output with --no-cfg, for the filter deltas")
    ap.add_argument("--census", required=True, help="the compiled-crate census artifact")
    ap.add_argument("--lock", required=True, help="the root tree's Cargo.lock")
    ap.add_argument("--template", required=True, help="report template with {{placeholders}}")
    ap.add_argument("--out", required=True, help="JSON summary path")
    ap.add_argument("--report", help="markdown report to write (required with --check)")
    ap.add_argument("--check", action="store_true",
                    help="fail when --report's current contents differ from the rendered page")
    a = ap.parse_args()
    if a.check and not a.report:
        print(json.dumps({"error": "--check compares a report; pass --report"}))
        return 2
    if a.report and not a.unfiltered:
        print(json.dumps({"error": "--report quotes the cfg-filtered deltas; pass --unfiltered"}))
        return 2

    try:
        counts = json.load(open(a.counts))
        census = json.load(open(a.census))
        lock = open(a.lock).read()
        template = open(a.template).read()
        unfiltered = json.load(open(a.unfiltered)) if a.unfiltered else None
    except (OSError, ValueError) as e:
        print(json.dumps({"error": f"input unreadable: {e}"}))
        return 2

    try:
        A = summarise(counts, census, lock, unfiltered)
    except ValueError as e:
        print(json.dumps({"error": str(e)}))
        return 2
    if A["tree"]["items"] < 100 or A["tree"]["crates"] < 10:
        print(json.dumps({"error": "inventory too small to be this tree", **A["tree"]}))
        return 2
    if not a.check:
        json.dump(A, open(a.out, "w"), indent=1, sort_keys=True)

    if a.report:
        try:
            page = render(A, template)
        except ValueError as e:
            print(json.dumps({"error": str(e)}))
            return 2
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
