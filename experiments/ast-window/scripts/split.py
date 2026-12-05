#!/usr/bin/env python3
"""Reduce the ast-window arms into `split.json`, the composition, and its prose.

The cells are one-dimensional: two cells differ in one knob, so the difference
between their windows is that knob's cost. This script turns those differences
into bytes-per-unit levers, prices the 1M window from the levers and the 1M
anchor's own measurements, re-derives the README's blocks, and re-checks
everything it publishes.

Every lever carries both operands and one unit, and every row is labelled
`measured`, `extrapolated` or `upstream`. The 1M window total and its node row
are measured on the same fixture by `experiments/frontend-1m` (BUST-50); this
script applies its own levers to those two measured quantities and prints the
held-out error beside the result, so a model that misses the anchor is visible
rather than dressed up.

  split.py --arms 100000=experiments/ast-window/arms-100000-poopmachine.json \\
           --arms 250000=... --arms 500000=... --anchor experiments/frontend-1m/arms-1000000.json \\
           --census-1m ... --out experiments/ast-window
  split.py ... --check          # re-derive and diff the committed split.json

One JSON object on stdout; exit 2 when a lever is missing, a cell is absent, or
a published block does not re-derive.
"""

import argparse
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))

BEGIN = "<!-- ast-window:claims (rendered from split.json by scripts/split.py) -->"
END = "<!-- /ast-window:claims -->"

# The MiB the whole repository quotes: kB/1024, labelled MB like the front-end
# map does.
MIB = 1.0 / 1024.0

CELLS = ("base", "pad", "names-long", "names-repeat", "names-locals",
         "names-locals-long", "attrs-dense", "attrs-dense-2", "macro-1",
         "macro-1-one", "macro-3", "macro-3-one", "nest-deep", "nest-balanced")
CONTROLS = ("malloc-trim", "malloc-mmap", "malloc-top")
# The density levers only exist where `attrs-1` and `attrs-2` were run, which is
# the rung this directory measured on its own host; the other rungs carry the two
# dense cells and their own lever.
OPTIONAL = ("attrs-1", "attrs-2", "pad-8", "macro-1-one", "macro-3-one")


def _gen_cell():
    path = os.path.join(HERE, "gen_cell.py")
    spec = importlib.util.spec_from_file_location("ast_window_gen", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def mb(kb):
    return round(kb * MIB, 2)


def cell_rows(arms):
    """One row per cell: window, node row, the rest, and what the knobs were."""
    out = {}
    for name, row in arms["cells"].items():
        passes = {}
        for r in row["passes"]["rows"]:
            passes.setdefault(r["pass"], []).append(r)
        if "parse_crate" not in passes or "macro_expand_crate" not in passes:
            raise SystemExit(f"busty: cell {name} has no parse/expand boundary")
        parse_end = passes["parse_crate"][-1]["rss_end_kb"]
        expand_end = passes["macro_expand_crate"][-1]["rss_end_kb"]
        stats = row["input_stats"].get("ast_post") or {}
        nodes = stats.get("total_bytes")
        if not nodes:
            raise SystemExit(f"busty: cell {name} has no AST node row")
        fixture = row["fixture"]
        counts = stats.get("count_by_class") or {}
        sizes = stats.get("size_by_class") or {}
        attrs = counts.get("Attribute", 0)
        out[name] = {
            "window_mb": mb(expand_end - parse_end),
            "parse_end_mb": mb(parse_end),
            "expand_end_mb": mb(expand_end),
            "nodes_mb": round(nodes / 1048576.0, 2),
            "node_count": stats.get("total_items"),
            "residual_mb": round(((expand_end - parse_end) - nodes / 1024.0) / 1024.0, 2),
            "peak_mb": mb(row["ru_maxrss_kb"]),
            "source_bytes": fixture["source_bytes"],
            "lines": fixture["lines"],
            "items": fixture["items"],
            "distinct_names": fixture["symbols"]["distinct"],
            "distinct_bytes": fixture["symbols"]["distinct_bytes"],
            "attribute_count": attrs,
            "expansions": (fixture["items"] * int(fixture["knobs"].get("sites", 5))
                           * int(fixture["knobs"].get("macro", 0))),
            "attribute_bytes": (stats.get("by_class") or {}).get("Attribute"),
            "attribute_size": sizes.get("Attribute"),
            "exit_code": row["exit_code"],
            "cmd": row["cmd_text"],
            "cell_env": row.get("cell_env") or {},
        }
        if out[name]["exit_code"] != 0:
            raise SystemExit(f"busty: cell {name} exited {out[name]['exit_code']}")
    return out


def spread(primary, repeat):
    """Per-cell window movement between two runs of the same cell on one host."""
    out = {}
    for name, row in primary.items():
        other = repeat.get(name)
        if other is None:
            continue
        out[name] = round(abs(row["window_mb"] - other["window_mb"]), 2)
    return out


def lever(primary, repeat=None, *, a, b, da, db, unit, note):
    """A cost per unit, from two cells, with the floor that decides its status.

    `da`/`db` read the lever's own denominator out of a cell, so the arithmetic
    and the artifact cannot drift apart. A lever whose movement between two runs
    of the same cell is at least its own difference is reported `at_noise`.
    """
    ca, cb = primary[a], primary[b]
    denominator = db(cb) - da(ca)
    delta = cb["residual_mb"] - ca["residual_mb"]
    row = {
        "from": a,
        "to": b,
        "numerator_mb": round(delta, 2),
        "denominator": denominator,
        "unit": unit,
        "bytes_per_unit": round(delta * 1048576.0 / denominator, 2) if denominator else None,
        "note": note,
    }
    if repeat:
        floor = max(repeat.get(a, 0), repeat.get(b, 0))
        row["repeat_spread_mb"] = floor
        row["status"] = "measured" if abs(delta) > floor else "at_noise"
    else:
        row["status"] = "measured"
    return row


def nodes_fit(primaries):
    """`residual = floor + k * nodes` on the base cell of every rung."""
    points = []
    for rung, primary in sorted(primaries.items()):
        base = primary["base"]
        points.append({"rung": int(rung), "nodes_mb": base["nodes_mb"],
                       "residual_mb": base["residual_mb"]})
    if len(points) < 2:
        raise SystemExit("busty: the node fit needs at least two rungs")
    n = len(points)
    sx = sum(p["nodes_mb"] for p in points)
    sy = sum(p["residual_mb"] for p in points)
    sxx = sum(p["nodes_mb"] ** 2 for p in points)
    sxy = sum(p["nodes_mb"] * p["residual_mb"] for p in points)
    denom = n * sxx - sx * sx
    if denom == 0:
        raise SystemExit("busty: the rungs have no node spread; no fit")
    k = (n * sxy - sx * sy) / denom
    floor = (sy - k * sx) / n
    residuals = []
    for p in points:
        pred = floor + k * p["nodes_mb"]
        residuals.append({"rung": p["rung"],
                          "predicted_mb": round(pred, 2),
                          "measured_mb": p["residual_mb"],
                          "nodes_mb": p["nodes_mb"],
                          "error_pct": round(100.0 * (p["residual_mb"] - pred) / pred, 2)})
    return {"model": "non-node residual_mb = floor_mb + k * nodes_mb, least squares on the "
                     "base cell",
            "floor_mb": round(floor, 2), "k_bytes_per_node_byte": round(k, 3),
            "points": points, "rows": residuals}


def composition(split, anchor, census):
    """The 1M window in bytes: measured rows, one lever row each, and the rest."""
    window = anchor["window_mb"]
    nodes = anchor["nodes_mb"]
    node_count = anchor["node_count"]
    attr_bytes = anchor["attribute_bytes"]
    attr_size = anchor["attribute_size"]
    attr_count = attr_bytes / attr_size
    source_bytes = anchor["source_bytes"]
    names = census["symbols"]["distinct"]

    lv = split["levers"]
    source_row = lv["source_text"]
    name_row = lv["distinct_name"]
    attr_rows = []
    for name in ("attribute_light", "attribute_two", "attribute_heavy", "attribute_heaviest"):
        if name in lv:
            attr_rows.append(lv[name])
    for rung, art in split["rungs"].items():
        cells = art["cells"]
        for a, b, note in (("base", "attrs-dense", "four more attributes per item"),
                           ("attrs-dense", "attrs-dense-2", "four more again")):
            if a in cells and b in cells:
                row = lever(cells, {}, a=a, b=b,
                            da=lambda c: c["attribute_count"],
                            db=lambda c: c["attribute_count"],
                            unit="B per attribute node", note=note)
                row["rung"] = int(rung)
                attr_rows.append(row)
    attr_lo = min(attr_rows, key=lambda r: r["bytes_per_unit"])
    attr_hi = max(attr_rows, key=lambda r: r["bytes_per_unit"])
    fit = split["nodes"]

    source_mb = round(source_bytes * source_row["bytes_per_unit"] / 1048576.0, 2)
    names_mb = round(names * name_row["bytes_per_unit"] / 1048576.0, 2)
    attrs_lo = round(attr_count * attr_lo["bytes_per_unit"] / 1048576.0, 2)
    attrs_hi = round(attr_count * attr_hi["bytes_per_unit"] / 1048576.0, 2)
    backing_hi = round(window - nodes - source_mb - names_mb - attrs_lo, 2)
    backing_lo = round(window - nodes - source_mb - names_mb - attrs_hi, 2)
    span_mb = round(node_count * 8 / 1048576.0, 2)

    rows = [
        {"component": "AST node structs",
         "mb": round(nodes, 2),
         "basis": f"-Zinput-stats on the 1M arm: {node_count:,} nodes x size_of",
         "label": "measured",
         "design": "streamed: a lowering pass that consumes one item at a time never "
                   "holds the crate's node tree, and the node tree is the only part of "
                   "this window rustc needs whole."},
        {"component": "  of which the span field inside each node",
         "mb": span_mb,
         "basis": f"{node_count:,} nodes x 8 B (`Span` is two `u32`s in 1.96.1)",
         "label": "measured count x upstream size",
         "design": "shrinks: spans are already 8 B; a narrower encoding saves bytes per "
                   "node, not the tree."},
        {"component": "container and allocator backing for those nodes",
         "mb_low": backing_lo, "mb_high": backing_hi,
         "basis": "the window less the node, source, name and attribute rows (a range, "
                  "because the attribute row is one)",
         "label": "difference",
         "design": "streamed: it is the tree's own per-node allocation, so it leaves with "
                   "the tree; nothing else in the compiler reads it."},
        {"component": "source text resident in the window",
         "mb": source_mb,
         "basis": f"{source_bytes/1048576.0:,.2f} MB of source x "
                  f"{source_row['bytes_per_unit']} B per byte (pad-8, "
                  f"{source_row['rung']:,} lines)",
         "label": "extrapolated: slope measured, size measured",
         "design": "re-read: a streaming parse mmaps the file per module and drops it after "
                   "expanding it; nothing downstream needs the text."},
        {"component": "interned identifier and attribute text",
         "mb": names_mb,
         "basis": f"{names:,} distinct names x {name_row['bytes_per_unit']} B per name "
                  f"(names-locals, {name_row['rung']:,} lines)",
         "label": "extrapolated: slope measured, census derived",
         "design": "keep, and shrink: the text is interned once and every node holds a "
                   "symbol id, so this is the one part of the AST a rewrite should keep."},
        {"component": "attribute token streams",
         "mb_low": attrs_lo, "mb_high": attrs_hi,
         "basis": f"{attr_count:,.0f} attribute nodes x "
                  f"{attr_lo['bytes_per_unit']}-{attr_hi['bytes_per_unit']} B per attribute "
                  f"(`{attr_lo['from']} -> {attr_lo['to']}` at {attr_lo['rung']:,} and "
                  f"`{attr_hi['from']} -> {attr_hi['to']}` at {attr_hi['rung']:,})",
         "label": "extrapolated: slopes measured at two rungs, as a range",
         "design": "re-read: an attribute's tokens are only needed while it is expanded "
                   "or lowered, so a rewrite that lowers item by item re-lexes them."},
    ]
    named_lo = round(nodes + source_mb + names_mb + attrs_lo, 2)
    named_hi = round(nodes + source_mb + names_mb + attrs_hi, 2)
    check_lo = round(named_lo + backing_hi, 2)
    check_hi = round(named_hi + backing_lo, 2)
    return {
        "window_mb": round(window, 2),
        "rows": rows,
        "backing_low_mb": backing_lo,
        "backing_high_mb": backing_hi,
        "named_low_mb": round(named_lo, 2),
        "named_high_mb": round(named_hi, 2),
        "reconciles_low_mb": check_lo,
        "reconciles_high_mb": check_hi,
        "anchor": {"source": "experiments/frontend-1m/arms-1000000.json",
                   "window_mb": round(window, 2), "nodes_mb": round(nodes, 2),
                   "node_count": node_count, "attribute_count": round(attr_count, 0),
                   "attribute_levers": [attr_lo["bytes_per_unit"], attr_hi["bytes_per_unit"]],
                   "source_bytes": source_bytes, "distinct_names": names},
        "held_out": split["nodes_held_out"],
    }


def held_out(split, anchor):
    """Predict the 1M residual from the rung fit, then compare with the anchor."""
    fit = split["nodes"]
    pred = fit["floor_mb"] + fit["k_bytes_per_node_byte"] * anchor["nodes_mb"]
    measured = anchor["window_mb"] - anchor["nodes_mb"]
    return {"model": fit["model"], "predicted_residual_mb": round(pred, 2),
            "measured_residual_mb": round(measured, 2),
            "error_pct": round(100.0 * (measured - pred) / pred, 2),
            "label": "extrapolated (the 1M window total and node row are measured; the "
                     "split inside it is priced from slopes measured at 100k, 250k and "
                     "500k)"}


def design_rows(split):
    rows = []
    for name, row in split["levers"].items():
        rows.append({"lever": name, "status": row["status"],
                     "reading": row["bytes_per_unit"], "unit": row["unit"],
                     "from": "%s -> %s" % (row["from"], row["to"])})
    return rows


def build(args):
    primaries, repeats = {}, {}
    for spec in args.arms:
        rung, path = spec.split("=", 1)
        with open(path) as f:
            primaries[rung] = {"path": os.path.basename(path), "arms": json.load(f)}
    for spec in args.rep:
        rung, path = spec.split("=", 1)
        with open(path) as f:
            repeats[rung] = {"path": os.path.basename(path), "arms": json.load(f)}
    if not primaries:
        raise SystemExit("busty: no arms artifacts; an empty grid is not a measurement")
    for rung, art in primaries.items():
        art["cells"] = cell_rows(art["arms"])
        missing = [c for c in CELLS if c not in art["cells"] and c not in OPTIONAL]
        if missing:
            raise SystemExit(f"busty: rung {rung} has no {', '.join(missing)} cell")
        for c in OPTIONAL:
            if c in art["cells"]:
                art["cells"][c]["optional"] = True
        for c in CONTROLS:
            if c not in art["cells"]:
                art["cells"].pop(c, None)
    for rung, art in repeats.items():
        art["cells"] = cell_rows(art["arms"])

    rungs = {rung: {"path": art["path"],
                    "hostname": art["arms"]["runtime"]["hostname"],
                    "runtime": art["arms"]["runtime"],
                    "noise": art["arms"]["runtime"]["noise"],
                    "cells": art["cells"]}
             for rung, art in primaries.items()}
    spreads = {}
    for rung, art in primaries.items():
        if rung in repeats:
            spreads[rung] = spread(art["cells"], repeats[rung]["cells"])

    def one(rung):
        return primaries[rung]["cells"]

    any_rung = sorted(primaries)[0]
    prim = one(any_rung)
    spre = spreads.get(any_rung, {})

    levers = {
        "source_text": lever(
            prim, spre, a="base", b="pad-8",
            da=lambda c: c["source_bytes"], db=lambda c: c["source_bytes"],
            unit="B per byte of source text",
            note="eight times the base cell's source bytes, as comments: no node, "
                 "no symbol"),
        "source_text_small": lever(
            prim, spre, a="base", b="pad",
            da=lambda c: c["source_bytes"], db=lambda c: c["source_bytes"],
            unit="B per byte of source text",
            note="one extra copy of the source bytes: below this host's spread, which "
                 "is why the 8x cell is the lever"),
        "distinct_name": lever(
            prim, spre, a="base", b="names-locals",
            da=lambda c: c["distinct_names"], db=lambda c: c["distinct_names"],
            unit="B per distinct identifier",
            note="six unique locals per item; nodes and statements unchanged"),
        "name_text": lever(
            prim, spre, a="names-locals", b="names-locals-long",
            da=lambda c: c["distinct_bytes"], db=lambda c: c["distinct_bytes"],
            unit="B per byte of distinct identifier text",
            note="45-character locals against 2-5; the long names also add ~2% distinct "
                 "names (the short ones collide with the fixture's own), which is 0.6% of "
                 "this movement at ~75 B per name and is inside the spread"),
        "attribute_light": lever(
            prim, spre, a="base", b="attrs-1",
            da=lambda c: c["attribute_count"], db=lambda c: c["attribute_count"],
            unit="B per attribute node",
            note="one more attribute per item"),
        "attribute_two": lever(
            prim, spre, a="base", b="attrs-2",
            da=lambda c: c["attribute_count"], db=lambda c: c["attribute_count"],
            unit="B per attribute node",
            note="two more attributes per item"),
        "attribute_heavy": lever(
            prim, spre, a="base", b="attrs-dense",
            da=lambda c: c["attribute_count"], db=lambda c: c["attribute_count"],
            unit="B per attribute node",
            note="four more attributes per item, including a doc string"),
        "attribute_heaviest": lever(
            prim, spre, a="attrs-dense", b="attrs-dense-2",
            da=lambda c: c["attribute_count"], db=lambda c: c["attribute_count"],
            unit="B per attribute node",
            note="four more again, on top of the dense cell"),
        "macro_per_expansion": lever(
            prim, spre, a="base", b="macro-1",
            da=lambda c: c["expansions"], db=lambda c: c["expansions"],
            unit="B per identity macro expansion at depth 1",
            note="five expansions per item, in every leaf; the one-site cell is inside "
                 "this host's spread, so the five-site cell is the lever"),
        "macro_per_level": lever(
            prim, spre, a="macro-1-one", b="macro-3-one",
            da=lambda c: c["expansions"], db=lambda c: c["expansions"],
            unit="B per expansion per extra expansion level",
            note="one site per item at depth 3 against depth 1"),
        "nesting_shape": lever(
            prim, spre, a="nest-balanced", b="nest-deep",
            da=lambda c: 0, db=lambda c: c["node_count"],
            unit="B per node of shape effect between a depth-7 and a depth-127 tree",
            note="the same operators, node types and count; only the shape moves"),
    }

    for name, row in levers.items():
        row.setdefault("rung", int(any_rung))
    split = {"levers": levers, "rungs": rungs, "spreads": spreads,
             "nodes": nodes_fit({r: a["cells"] for r, a in primaries.items()})}
    with open(args.anchor) as f:
        anchor_arms = json.load(f)
    row = anchor_arms["arms"]["frontend_no_profile"]
    passes = {}
    for r in row["time_passes"]["rows"]:
        passes.setdefault(r["pass"], []).append(r)
    parse_end = passes["parse_crate"][-1]["rss_end_kb"]
    expand_end = passes["macro_expand_crate"][-1]["rss_end_kb"]
    stats = row["input_stats"]["ast_post"]
    anchor = {"window_mb": mb(expand_end - parse_end),
              "nodes_mb": round(stats["total_bytes"] / 1048576.0, 2),
              "node_count": stats["total_items"],
              "attribute_bytes": stats["by_class"]["Attribute"]}
    with open(args.census_1m) as f:
        census_1m = json.load(f)
    anchor.update({"attribute_size": _attribute_size(prim), "source_bytes": None})
    split["nodes_held_out"] = held_out(split, anchor)
    anchor["source_bytes"] = _source_bytes(census_1m)
    split["window_1m"] = composition(split, anchor, census_1m)
    split["window_1m"]["held_out"] = held_out(split, anchor)
    split["design"] = design_rows(split)
    return split


def _attribute_size(primary):
    sizes = {c["attribute_size"] for c in primary.values() if c["attribute_size"]}
    if len(sizes) != 1:
        raise SystemExit("busty: the cells disagree on the Attribute node size")
    return sizes.pop()


def _source_bytes(census_1m):
    return census_1m["source_bytes"]


# ---- rendering ------------------------------------------------------------

def _n(value, digits=1):
    if value is None:
        return "--"
    return f"{value:,.{digits}f}"


def render_headline(split):
    """One paragraph with every figure, so the prose above it carries none."""
    c = split["window_1m"]
    rows = {r["component"].strip(): r for r in c["rows"]}
    nodes = rows["AST node structs"]
    spans = rows["of which the span field inside each node"]
    backing = rows["container and allocator backing for those nodes"]
    source = rows["source text resident in the window"]
    names = rows["interned identifier and attribute text"]
    attrs = rows["attribute token streams"]
    lv = split["levers"]
    macro = lv.get("macro_per_expansion")
    return ("Of the **%s MB** window, **%s MB** is AST node structs (and **%s MB** of that "
            "is the span field inside them), **%s-%s MB** is attribute token streams, "
            "**%s MB** is source text resident because it was read, **%s MB** is the "
            "interned name text, and **%s-%s MB** — %s-%s%% of the window — is the "
            "container and allocator backing of the node tree itself. Each identity macro "
            "expansion costs **%s B** on top and each extra nesting level of it another "
            "**%s B** (the 1M fixture expands no macros, so that term is zero here). "
            "Re-shaping an expression tree at an identical node count moves the window by "
            "at most **%s MB**, so shape is not a lever."
            % (_n(c["window_mb"]), _n(nodes["mb"]), _n(spans["mb"]),
               _n(attrs["mb_low"]), _n(attrs["mb_high"]), _n(source["mb"]),
               _n(names["mb"]), _n(backing["mb_low"]), _n(backing["mb_high"]),
               _n(100.0 * backing["mb_low"] / c["window_mb"]),
               _n(100.0 * backing["mb_high"] / c["window_mb"]),
               _n(macro["bytes_per_unit"]),
               _n(lv["macro_per_level"]["bytes_per_unit"]),
               _n(max(abs(r["numerator_mb"]) for r in
                      _levers_by_rung(split).get("nesting_shape", [{"numerator_mb": 0}])))))


def render_composition(split):
    c = split["window_1m"]
    lines = []
    lines.append("The 1,000,000-line window is **%s MB** of resident memory between the end of "
                 "`parse_crate` and the end of `macro_expand_crate`, on the fixture the front-end "
                 "map measures (`experiments/frontend-1m/arms-1000000.json`). This table splits "
                 "it, and every row says what its own number rests on." % _n(c["window_mb"]))
    lines.append("")
    lines.append("| component | MB | of %s MB | basis | label | what a rewrite does |" % _n(c["window_mb"]))
    lines.append("|---|---:|---:|---|---|---|")
    for r in c["rows"]:
        if "mb_low" in r:
            amount = "%s-%s" % (_n(r["mb_low"]), _n(r["mb_high"]))
            share = "%s-%s%%" % (_n(100.0 * r["mb_low"] / c["window_mb"]),
                                 _n(100.0 * r["mb_high"] / c["window_mb"]))
        else:
            amount = _n(r["mb"])
            share = "%s%%" % _n(100.0 * r["mb"] / c["window_mb"])
        lines.append("| %s | %s | %s | %s | %s | %s |"
                     % (r["component"], amount, share, r["basis"], r["label"], r["design"]))
    lines.append("")
    h = c["held_out"]
    lines.append("The 1M total and the node row are measured on the fixture in "
                 "`experiments/frontend-1m/arms-1000000.json`; the span row is a count times a "
                 "compiler constant and the backing row is the difference, while the source, "
                 "name and attribute rows are extrapolations from slopes this directory "
                 "measured, each basis naming the rung that measured it (source and names from "
                 "the 100k rung, the only one with those cells; the attribute range spans "
                 "rungs). The "
                 "held-out error of the residual model against this same window is **%s%%** of "
                 "the non-node residual (%s MB predicted, %s MB measured). Nodes, source, names "
                 "and attributes are together "
                 "**%s-%s MB, %s-%s%% of the window**, and the node-backing row is what closes "
                 "the rest — %s-%s MB."
                 % (_n(h["error_pct"]), _n(h["predicted_residual_mb"]),
                    _n(h["measured_residual_mb"]),
                    _n(c["named_low_mb"]), _n(c["named_high_mb"]),
                    _n(100.0 * c["named_low_mb"] / c["window_mb"]),
                    _n(100.0 * c["named_high_mb"] / c["window_mb"]),
                    _n(c["rows"][2]["mb_low"]), _n(c["rows"][2]["mb_high"])))
    return "\n".join(lines)


# What a lever's denominator counts. A count of names, attributes, expansions or
# nodes is not a byte, so the table prints the noun and never a `B`.
_DENOMINATOR = {
    "source_text": "source bytes",
    "source_text_small": "source bytes",
    "distinct_name": "distinct names",
    "name_text": "distinct-text bytes",
    "attribute_light": "attribute nodes",
    "attribute_two": "attribute nodes",
    "attribute_heavy": "attribute nodes",
    "attribute_heaviest": "attribute nodes",
    "macro_per_expansion": "expansions",
    "macro_per_level": "expansions",
    "macro_per_level_wide": "expansions",
    "nesting_shape": "nodes",
}


def render_levers(split):
    lines = ["Every lever is a difference between two cells that differ in one knob, divided "
             "by that knob's own count on the same row. MB are the window's MiB (kB/1024). "
             "`at noise` means the movement is no larger than what two runs of the same cell "
             "move, so the row is a bound rather than a cost.", ""]
    lines.append("| lever | rung | movement | denominator | reading | status |")
    lines.append("|---|---|---:|---:|---:|---|")
    by = _levers_by_rung(split)
    for name in sorted(by):
        for row in by[name]:
            lines.append("| %s (%s -> %s) | %s | %s MB | %s %s | %s B per %s | %s |"
                         % (name, row["from"], row["to"], f"{row['rung']:,}",
                            _n(row["numerator_mb"]), f"{row['denominator']:,}",
                            _DENOMINATOR.get(name, "units"), _n(row["bytes_per_unit"]),
                            row["unit"].split(" per ", 1)[1], row["status"]))
    lines.append("")
    fit = split["nodes"]
    lines.append("The non-node residual, fitted on the `base` cell at every rung: "
                 "`%s`, floor **%s MB**, **%s B of backing per byte of node struct**. "
                 "The fit's own rows: %s. The 1M window is not one of its points and its "
                 "held-out miss is printed beside the composition above."
                 % (fit["model"], _n(fit["floor_mb"]), _n(fit["k_bytes_per_node_byte"], 3),
                    "; ".join("%s: %s MB measured, %s MB predicted (%s%%)"
                              % (f"{r['rung']:,}", _n(r["measured_mb"]), _n(r["predicted_mb"]),
                                 _n(r["error_pct"])) for r in fit["rows"])))
    return "\n".join(lines)


def _levers_by_rung(split):
    """The same lever at every rung, so a reader sees whether it is a slope."""
    out = {}
    for rung, art in sorted(split["rungs"].items()):
        cells = art["cells"]
        spre = split["spreads"].get(rung, {})
        for name, (a, b, da, db, unit, note) in _LEVER_SPECS.items():
            if a not in cells or b not in cells:
                continue
            row = lever(cells, spre, a=a, b=b, da=da, db=db, unit=unit, note=note)
            row["rung"] = int(rung)
            if rung not in split["spreads"]:
                row["status"] = "measured (one run on this host)"
            out.setdefault(name, []).append(row)
    return out


_LEVER_SPECS = {
    "source_text": ("base", "pad-8", lambda c: c["source_bytes"], lambda c: c["source_bytes"],
                    "B per byte of source text", ""),
    "source_text_small": ("base", "pad", lambda c: c["source_bytes"],
                          lambda c: c["source_bytes"], "B per byte of source text", ""),
    "distinct_name": ("base", "names-locals", lambda c: c["distinct_names"],
                      lambda c: c["distinct_names"], "B per distinct identifier", ""),
    "name_text": ("names-locals", "names-locals-long", lambda c: c["distinct_bytes"],
                  lambda c: c["distinct_bytes"],
                  "B per byte of distinct identifier text", ""),
    "attribute_light": ("base", "attrs-1", lambda c: c["attribute_count"],
                        lambda c: c["attribute_count"], "B per attribute node", ""),
    "attribute_two": ("base", "attrs-2", lambda c: c["attribute_count"],
                      lambda c: c["attribute_count"], "B per attribute node", ""),
    "attribute_heavy": ("base", "attrs-dense", lambda c: c["attribute_count"],
                        lambda c: c["attribute_count"], "B per attribute node", ""),
    "attribute_heaviest": ("attrs-dense", "attrs-dense-2", lambda c: c["attribute_count"],
                           lambda c: c["attribute_count"], "B per attribute node", ""),
    "macro_per_expansion": ("base", "macro-1", lambda c: c["expansions"],
                            lambda c: c["expansions"],
                            "B per identity macro expansion at depth 1", ""),
    "macro_per_level": ("macro-1-one", "macro-3-one", lambda c: c["expansions"],
                        lambda c: c["expansions"],
                        "B per expansion per extra expansion level", ""),
    "macro_per_level_wide": ("macro-1", "macro-3", lambda c: c["expansions"],
                             lambda c: c["expansions"],
                             "B per expansion per extra expansion level", ""),
    "nesting_shape": ("nest-balanced", "nest-deep", lambda c: 0, lambda c: c["node_count"],
                      "B per node of shape effect between a depth-7 and a depth-127 tree", ""),
}


def render_controls(split):
    """The allocator arms and the shape control: what the residual is not."""
    out = []
    rung = sorted(split["rungs"])[0]
    cells = split["rungs"][rung]["cells"]
    base = cells["base"]
    for name in ("malloc-trim", "malloc-mmap", "malloc-top"):
        row = cells.get(name)
        if row is None:
            continue
        env = ", ".join("%s=%s" % kv for kv in row["cell_env"].items())
        out.append("| `%s` | `%s` | %s MB | %s MB |" % (name, env, _n(row["window_mb"]),
                                                        _n(row["window_mb"] - base["window_mb"], 2)))
    if not out:
        return ""
    return ("\n".join(["The residual is live storage, not freed pages. The `base` cell again "
                       "under three malloc policies, at %s lines on the same host:" % f"{int(rung):,}",
                       "", "| arm | environment | window | against `base` |", "|---|---|---:|---:|"]
                      + out
                      + ["", "The same crate keeps its bytes because the tree it builds is "
                         "still reachable; no allocator setting returns them, so a rewrite has "
                         "to stop building the tree."]))


def render_residency(split):
    """What has to be live at once, from the rungs' own boundaries."""
    lines = []
    for rung, art in sorted(split["rungs"].items(), key=lambda kv: int(kv[0])):
        base = art["cells"]["base"]
        lines.append("- **%s lines**: resident at the end of expansion **%s MB**, the front "
                     "end's own peak for this cell; the process then peaks at %s MB, so "
                     "%s MB of the peak is built after the whole crate's AST already exists. "
                     "Nothing in that later work reads the AST tree, which is why lowering can "
                     "consume it item by item and free it as it goes."
                     % (f"{int(rung):,}", _n(base["expand_end_mb"]), _n(base["peak_mb"]),
                        _n(base["peak_mb"] - base["expand_end_mb"])))
    return "\n".join(lines)


def render_block(split):
    parts = [render_headline(split), render_composition(split),
             "### The levers", render_levers(split),
             "### What the residual is not", render_controls(split),
             "### What the window's peak means", render_residency(split)]
    return "\n\n".join(p for p in parts if p)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="split", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--arms", action="append", default=[], metavar="RUNG=PATH")
    ap.add_argument("--rep", action="append", default=[], metavar="RUNG=PATH")
    ap.add_argument("--anchor", default=os.path.join(ROOT, "experiments", "frontend-1m",
                                                    "arms-1000000.json"))
    ap.add_argument("--census-1m", required=False)
    ap.add_argument("--out", default=HERE)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--write-block", action="store_true",
                    help="replace the README's claims block with the one this run renders")
    args = ap.parse_args(argv)
    if not args.census_1m:
        print(json.dumps({"error": "pass --census-1m: the 1M name count comes from the "
                                   "generator's census"}))
        return 2
    try:
        split = build(args)
    except SystemExit as exc:
        if isinstance(exc.code, str):
            print(json.dumps({"error": exc.code}))
            return 2
        raise
    out_json = os.path.join(args.out, "split.json")
    block = render_block(split)
    problems = []
    if args.check:
        with open(out_json) as f:
            if json.load(f) != json.loads(json.dumps(split)):
                problems.append("split.json does not re-derive from the arms")
        readme = os.path.join(ROOT, "experiments", "ast-window", "README.md")
        text = open(readme).read()
        start, end = text.find(BEGIN), text.find(END)
        if start < 0 or end < 0:
            problems.append("the README has no claims block")
        elif text[start + len(BEGIN):end].strip("\n") != block:
            problems.append("the README's claims block is not what split.json renders")
    else:
        with open(out_json, "w") as f:
            json.dump(split, f, indent=1)
            f.write("\n")
        if args.write_block:
            readme = os.path.join(ROOT, "experiments", "ast-window", "README.md")
            text = open(readme).read()
            start, end = text.find(BEGIN), text.find(END)
            if start < 0 or end < 0:
                print(json.dumps({"error": "the README has no claims block markers"}))
                return 2
            head = text[:start + len(BEGIN)]
            tail = text[end:]
            with open(readme, "w") as f:
                f.write(head + "\n" + block + "\n" + tail)
    out = {"split": out_json, "problems": problems, "block": block}
    if problems:
        print(json.dumps({k: v for k, v in out.items() if k != "block"}))
        return 2
    print(json.dumps({k: v for k, v in out.items() if k != "block"}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
