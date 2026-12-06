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
INLINE = re.compile(r"\{\{([a-zA-Z0-9_.\-]+)\}\}")
# A published figure carries the field it came from, in an HTML comment the
# rendered page does not show: `1,643<!--compat:tree.files-->`. That is what lets
# the check re-derive a number written in prose, not only one in a table.
ANCHOR = re.compile(r"(?<![\w,.])([^\s`|<()\[\]]+)<!--compat:([a-zA-Z0-9_.\-]+)-->")
FENCE = re.compile(r"```.*?```", re.S)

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
    "provenance": ["provenance.blueline_rev", "provenance.cargo_lock_sha256",
                   "provenance.host_triple", "provenance.rustc", "provenance.cargo",
                   "provenance.cargo_check"],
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
    "bounds": ["maps.bounds_by_name", "totals.bounds"],
    "editions": ["tree.editions"],
    "cfgpreds": ["maps.cfg_names", "totals.attrs_cfg", "totals.attrs_cfg_attr"],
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


def block_provenance(m):
    p = m["provenance"]
    rows = [
        ("repository", f'`{p["blueline_repo"]}`'),
        ("commit", f'`{p["blueline_rev"]}`'),
        ("`Cargo.lock` sha256", f'`{p["cargo_lock_sha256"]}`'),
        ("host triple", f'`{p["host_triple"]}`'),
        ("compiler", f'`{p["rustc"]}`'),
        ("cargo", f'`{p["cargo"]}`'),
        ("what was run", f'`{p["cargo_check"]}`'),
    ]
    out = ["| the artifact behind this page | value |", "|---|---|"]
    for k, v in rows:
        out.append(f"| {k} | {v} |")
    return "\n".join(out)


def block_tree(m):
    t = m["tree"]
    editions = ", ".join(f"`{k}` ×{v}" for k, v in sorted(t["editions"].items(),
                                                          key=lambda kv: -kv[1]))
    root = t["root_crate"].split(" ")[0]
    root_needs = next((c["needs"] for c in m["crates"] if c["name"] == root), [])
    rows = [
        ("crates compiled", t["crates"]),
        ("cargo units (rustc invocations by cargo)", t["units"]),
        ("`.rs` files read", t["files"]),
        ("lines of Rust read", t["lines"]),
        ("editions", editions),
        ("proc-macro crates", t["proc_macro_crates"]),
        ("crates with a `build.rs`", t["build_scripts"]),
        ("rustc invocations a build script made itself", t["foreign_units"]),
        ("what the root crate itself needs",
         ", ".join(f"`{n}`" for n in root_needs)),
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


BUILTIN_DERIVES = ["Clone", "Copy", "Debug", "Default", "Hash", "PartialEq", "Eq",
                   "PartialOrd", "Ord"]


def block_derives(m):
    uses = m["maps"]["derives"]
    owner = m["proc_macro_derives"]
    rows = sorted(uses.items(), key=lambda kv: (-kv[1], kv[0]))
    out = ["| derive | uses | defined by |", "|---|---:|---|"]
    for name, n in rows:
        if owner.get(name):
            who = ", ".join(f"`{c}`" for c in owner[name])
        elif name in BUILTIN_DERIVES:
            who = "_the language_"
        else:
            # A derive written inside a `cfg_attr` whose predicate is false still
            # appears in the source and still counts as written; it is not defined
            # by any proc-macro crate this build compiles.
            who = "_no defining crate in this tree_"
        out.append(f"| `{name}` | {f_num(n)} | {who} |")
    definers = sorted({c for crates in owner.values() for c in crates})
    out.append("")
    out.append("Proc-macro crates that define a derive in this table: "
               + ", ".join(f"`{c}`" for c in definers) + ".")
    return "\n".join(out)


def block_tail(m):
    out = ["| crate | lines | surface it needs |", "|---|---:|---|"]
    for r in m["tail"]:
        needs = ", ".join(f"`{n}`" for n in r["needs"])
        out.append(f'| `{r["name"]}` {{ver}} | {f_num(r["lines"])} | {needs} |'
                   .replace("{ver}", r["version"]))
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
    out.append("")
    out.append("The crates: " + ", ".join(f"`{c}`" for c in d["crates"]) + ".")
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


def block_editions(m):
    rows = sorted(m["tree"]["editions"].items(), key=lambda kv: (-kv[1], kv[0]))
    out = ["| edition | crates |", "|---|---:|"]
    for k, v in rows:
        out.append(f"| `{k}` | {f_num(v)} |")
    return "\n".join(out)


def block_bounds(m):
    rows = sorted(m["maps"]["bounds_by_name"].items(), key=lambda kv: (-kv[1], kv[0]))[:15]
    out = ["| trait bound | uses |", "|---|---:|"]
    for k, v in rows:
        out.append(f"| `{k}` | {f_num(v)} |")
    return "\n".join(out)


def block_cfgpreds(m):
    rows = sorted(m["maps"]["cfg_names"].items(), key=lambda kv: (-kv[1], kv[0]))[:12]
    out = ["| cfg predicate | occurrences in the compiled files |", "|---|---:|"]
    for k, v in rows:
        out.append(f"| `{k}` | {f_num(v)} |")
    return "\n".join(out)


RENDERERS = {
    "provenance": block_provenance,
    "tree": block_tree,
    "features": block_features,
    "universal": block_universal,
    "derives": block_derives,
    "tail": block_tail,
    "buildscripts": block_buildscripts,
    "order": block_order,
    "bounds": block_bounds,
    "editions": block_editions,
    "cfgpreds": block_cfgpreds,
    "absent": block_absent,
}


def markers(key):
    begin = (f"<!-- {MARK}:{key} (rendered from results/inventory.json by "
             f"scripts/check_compat_claims.py; re-derived and compared here) -->")
    end = f"<!-- /{MARK}:{key} -->"
    return begin, end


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


def derived(m, key):
    """Figures the artifact's rows imply rather than carry: arithmetic, not readings."""
    if key == "steps":
        return len(m["order"])
    if key == "root_step":
        return next((o["step"] for o in m["order"] if o["root_compilable"]), None)
    if key == "root_edition":
        root = m["tree"]["root_crate"].split(" ")[0]
        return next((c["edition"] for c in m["crates"] if c["name"] == root), None)
    raise KeyError(key)


def value_of(m, ptr):
    if ptr.startswith("derived."):
        return f_num(derived(m, ptr.split(".", 1)[1]))
    try:
        return f_num(resolve(m, ptr))
    except KeyError as e:
        raise ValueError(f"the page publishes {ptr!r}, which the artifact does not carry: {e}")


def expand_inline(text, m):
    return INLINE.sub(lambda mo: f"{value_of(m, mo.group(1))}<!--compat:{mo.group(1)}-->", text)


def unanchor(text):
    """The pre-render form: every anchored figure back to its pointer token."""
    return ANCHOR.sub(lambda mo: "{{%s}}" % mo.group(2), text)


def render(text, m):
    return expand_inline(render_blocks(unanchor(text), m), m)


def stray_numbers(text):
    """Digits in prose that no field produced: a claim with no basis.

    What is exempt by construction, and only this: fenced code, inline code that
    names something (`x86_64-unknown-linux-gnu`, `cargo:rustc-cfg`), headings, and
    section references (`§4.1`). A bare number in prose — the form a claim takes —
    has to carry its field in an anchor.
    """
    bare = FENCE.sub("", text)
    bare = re.sub(r"`[^`\n]*[A-Za-z][^`\n]*`", "", bare)
    bare = re.sub(r"^#{1,6} .*$", "", bare, flags=re.M)
    bare = re.sub(r"§\d+(\.\d+)*", "", bare)
    for key in RENDERERS:
        begin, end = markers(key)
        start = bare.find(begin)
        if start >= 0:
            stop = bare.find(end, start)
            bare = bare[:start] + bare[stop + len(end):] if stop >= 0 else bare
    bare = ANCHOR.sub("", bare)
    bare = INLINE.sub("", bare)
    bare = re.sub(r"\]\([^)]*\)", "]", bare)          # link destinations
    bare = re.sub(r"https?://\S+", "", bare)
    return re.findall(r"(?<![A-Za-z])\d[\d,]*", bare)


def check(text, m):
    problems = []
    rendered = render(text, m)
    if rendered != text:
        problems = list(difflib.unified_diff(
            text.splitlines(), rendered.splitlines(), "committed", "re-derived",
            lineterm="", n=1))[:60]
    stray = stray_numbers(text)
    if stray:
        problems.append("numbers with no artifact field behind them: " + ", ".join(stray[:10]))
    return problems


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


def claim_spans(text):
    """Where the page's figures live: rendered blocks and anchored prose values.

    Those are the spans a mutation has to break. Headings, section references,
    inline code and fenced commands are not figures; `stray_numbers` is what keeps
    a claim from hiding in them.
    """
    spans = []
    for key in RENDERERS:
        begin, end = markers(key)
        start = text.find(begin)
        if start < 0:
            continue
        stop = text.find(end, start)
        if stop >= 0:
            spans.append((start, stop + len(end)))
    for mo in ANCHOR.finditer(text):
        spans.append((mo.start(1), mo.end(1)))
    return spans


def mutations(text, m):
    """Every figure on the page, edited one at a time, must break the check."""
    spans = claim_spans(text)
    caught, missed = 0, []
    for lo, hi in spans:
        for mo in re.finditer(r"\d[\d,]*", text[lo:hi]):
            raw = mo.group(0)
            try:
                val = int(raw.replace(",", ""))
            except ValueError:
                continue
            new = f"{val + 1:,}" if "," in raw or val >= 1000 else str(val + 1)
            if new == raw:
                continue
            at = lo + mo.start()
            mutated = text[:at] + new + text[at + len(raw):]
            if check(mutated, m):
                caught += 1
            else:
                missed.append(f"line {text[:at].count(chr(10)) + 1}: {raw} -> {new}")
    for key in RENDERERS:
        begin, _ = markers(key)
        if begin not in text:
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
