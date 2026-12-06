#!/usr/bin/env python3
"""Render `docs/compat-inventory.md` from the inventory artifact, and gate it.

Every figure on that page is a field of
`experiments/compat-inventory/results/inventory.json`, which `scripts/compat_inventory.py`
produced by compiling blueline's locked tree and counting what it read. This script
is the page's only writer:

- `--write` fills the `<!-- compat:KEY -->` blocks from the artifact and expands
  every `{{json.pointer}}` in the prose;
- the default mode re-renders and compares the page character for character, so a
  number that no longer re-derives fails the run and prints the diff;
- `--mutate` edits one published number at a time and asserts the comparison
  catches it, which is the only evidence that the check has teeth.

`--ledger` additionally requires every artifact field the page publishes to be
named in the ledger row that owns it (`docs/claim-ledger.md`, section 9): a count
without a row is a claim without a basis.

Exit 0 when the page matches the artifact, 2 on any drift, a missing artifact, or
a ledger pointer the ledger does not name.
"""

import argparse
import difflib
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ARTIFACT = ROOT / "experiments" / "compat-inventory" / "results" / "inventory.json"
DOC = ROOT / "docs" / "compat-inventory.md"
LEDGER = ROOT / "docs" / "claim-ledger.md"

MARK = "compat"
BEGIN = ("<!-- {k}:{{key}} (rendered from results/inventory.json by "
         "scripts/check_compat_claims.py; re-derived and compared here) -->")
END = "<!-- /{k}:{{key}} -->"
INLINE = re.compile(r"\{\{([a-zA-Z0-9_.\-]+)\}\}")

# How each feature cluster is counted, in the words of the counters. Prose only:
# no number here.
COUNTER_TEXT = {
    "unsafe": "`unsafe_fns` + `unsafe_blocks` + `unsafe_impls` + `unsafe_traits`",
    "ffi-extern": "`item_foreign_mod` + `foreign_fns` + `abi_fns`",
    "unions": "`item_union`",
    "dyn-trait-objects": "`dyn_types`",
    "hrtb": "`hrtb` (a `for<...>` bound)",
    "gat": "associated types with generics",
    "async": "`async_fns` + `async_blocks` + `awaits` + `async_trait_fns`",
    "const-generics": "`gp_const` (const generic parameters)",
    "impl-trait": "`impl_trait` + `impl_trait_ret` + `tait`",
    "closures": "`closures`",
    "macro-rules": "`item_macro_rules` (`macro_rules!` definitions)",
    "nightly": "`nightly_feature_attrs` (`#![feature(...)]`)",
    "no-std": "`no_std_files` (`#![no_std]`)",
    "specialization": "`default` items in an impl",
    "c-variadic": "`variadic_fns`",
    "unsafe-attrs-2024": "`attrs_unsafe_wrapper` (`#[unsafe(...)]`)",
    "let-else": "`let_else`",
    "let-chains": "`let_chains`",
    "raw-pointers": "`raw_ptr_types`",
    "derive-macros": "a `#[derive(...)]` naming a derive a proc-macro crate defines",
    "attr-macros": "a non-builtin attribute a proc-macro crate's attribute macro owns",
    "proc-macro-host": "the crate itself is `--crate-type proc-macro`",
    "build-script": "the crate has a `build.rs` the build runs",
    "c-toolchain": "its `build.rs` drives `cc` or `cmake`",
}

POINTERS = {
    "tree": ["tree.crates", "tree.units", "tree.files", "tree.lines", "tree.editions",
             "tree.proc_macro_crates", "tree.build_scripts", "tree.foreign_units"],
    "features": ["features"],
    "universal": ["tree.crates", "features"],
    "derives": ["maps.derives", "proc_macro_derives", "totals.attrs_derive_entries"],
    "tail": ["tail", "tree.crates"],
    "buildscripts": ["tree.build_scripts", "build_scripts_detail.directives",
                     "build_scripts_detail.tools", "build_scripts_detail.commands",
                     "build_scripts_detail.crates"],
    "order": ["order", "tree.crates", "tree.lines"],
    "absent": ["absent", "tree.crates"],
}


def f_num(n):
    return f"{n:,}" if isinstance(n, int) else str(n)


def resolve(m, pointer):
    cur = m
    for part in pointer.split("."):
        if isinstance(cur, dict) and part in cur:
            cur = cur[part]
        elif isinstance(cur, list):
            try:
                cur = cur[int(part)]
            except (ValueError, IndexError):
                raise KeyError(pointer)
        else:
            raise KeyError(f"{pointer} (no {part!r})")
    return cur


def block_tree(m):
    t = m["tree"]
    editions = ", ".join(f"`{k}` ×{v}" for k, v in sorted(t["editions"].items(),
                                                          key=lambda kv: -kv[1]))
    rows = [
        ("crates compiled", t["crates"]),
        ("cargo units (rustc invocations by cargo)", t["units"]),
        ("`.rs` files read", t["files"]),
        ("lines of Rust read", t["lines"]),
        ("editions", editions),
        ("proc-macro crates", t["proc_macro_crates"]),
        ("crates with a `build.rs`", t["build_scripts"]),
        ("rustc invocations a build script made itself", t["foreign_units"]),
    ]
    out = ["| the tree | count |", "|---|---:|"]
    for name, val in rows:
        out.append(f"| {name} | {f_num(val)} |")
    return "\n".join(out)


def block_features(m):
    rows = sorted(m["features"].items(), key=lambda kv: (-kv[1]["count"], kv[0]))
    out = ["| cluster | crates | lines | counted as |", "|---|---:|---:|---|"]
    for name, v in rows:
        out.append(f'| `{name}` | {f_num(v["count"])} | {f_num(v["lines"])} | '
                   f'{COUNTER_TEXT.get(name, "—")} |')
    return "\n".join(out)


def block_universal(m):
    total = m["tree"]["crates"]
    every = sorted(k for k, v in m["features"].items() if v["count"] == total)
    none = sorted(k for k, v in m["absent"].items() if v == total)
    parts = []
    if every:
        parts.append("Needed by every one of the " + f_num(total) + " crates: "
                     + ", ".join(f"`{k}`" for k in every) + ".")
    else:
        parts.append("No cluster is needed by every one of the " + f_num(total) + " crates.")
    if none:
        parts.append("Needed by none of them: " + ", ".join(f"`{k}`" for k in none) + ".")
    return " ".join(parts)


def block_derives(m):
    uses = m["maps"]["derives"]
    owner = m["proc_macro_derives"]
    rows = sorted(uses.items(), key=lambda kv: (-kv[1], kv[0]))
    out = ["| derive | uses | defined by |", "|---|---:|---|"]
    for name, n in rows:
        who = ", ".join(f"`{c}`" for c in owner.get(name, []) if c) or "_built in_"
        out.append(f"| `{name}` | {f_num(n)} | {who} |")
    return "\n".join(out)


def block_tail(m):
    out = ["| crate | lines | surface it needs |", "|---|---:|---|"]
    for r in m["tail"]:
        needs = ", ".join(f"`{n}`" for n in r["needs"])
        out.append(f'| `{r["name"]}` | {f_num(r["lines"])} | {needs} |')
    return "\n".join(out)


def block_buildscripts(m):
    d = m["build_scripts_detail"]
    directives = sorted(d["directives"].items(), key=lambda kv: (-kv[1], kv[0]))
    tools = sorted(d["tools"].items(), key=lambda kv: (-kv[1], kv[0]))
    commands = sorted(d["commands"].items(), key=lambda kv: (-kv[1], kv[0]))
    out = []
    out.append("| directive | build scripts that print it |")
    out.append("|---|---:|")
    for k, v in directives:
        out.append(f"| `cargo:{k}` | {f_num(v)} |")
    out.append("")
    out.append("| tool a build script drives | build scripts |")
    out.append("|---|---:|")
    for k, v in tools:
        out.append(f"| `{k}` | {f_num(v)} |")
    out.append("")
    out.append("| process a build script runs | build scripts |")
    out.append("|---|---:|")
    for k, v in commands:
        out.append(f"| `{k}` | {f_num(v)} |")
    return "\n".join(out)


def block_order(m):
    out = ["| step | cluster in | crates it makes compilable | cumulative crates | "
           "cumulative lines |", "|---:|---|---:|---:|---:|"]
    for o in m["order"]:
        root = " **(blueline compiles)**" if o["root_compilable"] else ""
        out.append(f'| {o["step"]} | `{o["feature"]}` | {f_num(o["newly_compilable"])} | '
                   f'{f_num(o["cumulative_crates"])}{root} | {f_num(o["cumulative_lines"])} |')
    return "\n".join(out)


def block_absent(m):
    rows = sorted(m["absent"].items(), key=lambda kv: (-kv[1], kv[0]))
    out = ["| cluster | crates that need it |", "|---|---:|"]
    for k, v in rows:
        out.append(f"| `{k}` | {f_num(v)} |")
    return "\n".join(out)


RENDERERS = {
    "tree": block_tree,
    "features": block_features,
    "universal": block_universal,
    "derives": block_derives,
    "tail": block_tail,
    "buildscripts": block_buildscripts,
    "order": block_order,
    "absent": block_absent,
}


def markers(key):
    return (BEGIN.format(k=MARK, key=key), END.format(k=MARK, key=key))


def render_blocks(text, m):
    out = text
    for key, fn in RENDERERS.items():
        begin, end = markers(key)
        start = out.find(begin)
        if start < 0:
            continue
        body = start + len(begin)
        stop = out.find(end, body)
        if stop < 0:
            raise ValueError(f"block {key!r} has an opening marker and no closing one")
        out = out[:body] + "\n" + fn(m) + "\n" + out[stop:]
    return out


def expand_inline(text, m):
    def sub(mo):
        ptr = mo.group(1)
        try:
            return f_num(resolve(m, ptr))
        except KeyError as e:
            raise ValueError(f"the page publishes {ptr!r}, which the artifact does not carry: {e}")

    return INLINE.sub(sub, text)


def render(text, m):
    return expand_inline(render_blocks(text, m), m)


def check(text, m):
    rendered = render(text, m)
    if rendered == text:
        return []
    diff = list(difflib.unified_diff(
        text.splitlines(), rendered.splitlines(), "committed", "re-derived",
        lineterm="", n=1))
    return diff[:60]


def ledger_problems(m, ledger_text):
    problems = []
    for key, ptrs in POINTERS.items():
        row = f"`{key}`"
        if row not in ledger_text:
            problems.append(f"no ledger row for the `{key}` block")
            continue
        for ptr in ptrs:
            if ptr not in ledger_text:
                problems.append(f"ledger does not name {ptr} (published by {key})")
    return problems


def mutations(text, m):
    """Every number on the page, edited one at a time, must break the check."""
    caught, missed = 0, []
    for mo in re.finditer(r"\d[\d,]*", text):
        raw = mo.group(0)
        try:
            val = int(raw.replace(",", ""))
        except ValueError:
            continue
        new = f"{val + 1:,}" if "," in raw or val >= 1000 else str(val + 1)
        if new == raw:
            continue
        mutated = text[:mo.start()] + new + text[mo.end():]
        if check(mutated, m):
            caught += 1
        else:
            missed.append(f"line {text[:mo.start()].count(chr(10)) + 1}: {raw} -> {new}")
    for key in RENDERERS:
        begin, _ = markers(key)
        if begin not in text and key not in ("tree",):
            missed.append(f"block {key} is not on the page")
    return {"caught": caught, "missed": missed}


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--artifact", default=str(ARTIFACT))
    ap.add_argument("--doc", default=str(DOC))
    ap.add_argument("--ledger", default=str(LEDGER))
    ap.add_argument("--write", action="store_true")
    ap.add_argument("--mutate", action="store_true")
    ap.add_argument("--no-ledger", action="store_true")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    artifact, doc = Path(args.artifact), Path(args.doc)
    for p in (artifact, doc):
        if not p.exists():
            print(json.dumps({"ok": False, "error": f"{p} does not exist"}))
            return 2
    m = json.loads(artifact.read_text())
    text = doc.read_text()

    if args.write:
        rendered = render(text, m)
        if rendered != text:
            doc.write_text(rendered)
        print(json.dumps({"ok": True, "wrote": str(doc), "bytes": len(rendered)}))
        return 0

    problems = check(text, m)
    ledger = []
    if not args.no_ledger and Path(args.ledger).exists():
        ledger = ledger_problems(m, Path(args.ledger).read_text())
    result = {"ok": not problems and not ledger, "doc": str(doc),
              "artifact": str(artifact), "drift": problems[:10], "ledger": ledger[:10]}
    if args.mutate:
        result["mutations"] = mutations(text, m)
        result["ok"] = result["ok"] and not result["mutations"]["missed"]
    if args.text:
        print(result if not result["ok"] else {"ok": True})
    else:
        print(json.dumps(result, indent=1))
    return 0 if result["ok"] else 2


if __name__ == "__main__":
    sys.exit(main())
