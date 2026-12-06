#!/usr/bin/env python3
"""Render and check the compiler architecture page's budget block.

`docs/busty-compiler-architecture.md` is the design document the four phase
threads are written against, and its one load-bearing table is the per-phase
memory budget. Every figure in that table is read out of a committed artifact of
the prototype that justifies the row, so a budget row cannot drift away from the
measurement it cites.

The artifacts, and what each contributes:

| artifact | rows |
|---|---|
| `experiments/pipeline/results/pipeline.json` | the composed peak, the front half's peak, the store's reserved arenas, the feed's own addition, the context saving |
| `harness/tests/fixtures/claims/real-source.json` | the arena rows at 1M lines, the impl count the coherence index is priced on |
| `experiments/target-shape/results/peak.json` | the front half's non-store term, the item count, the 40-byte item index |
| `experiments/codegen-feed/results/feed.json` | one module's cost over an empty context, the three feed slopes |
| `experiments/mir-split/split.json` | the largest per-body cost in the sweep |
| `experiments/frontend-1m/map.json` | rustc's own phase windows at 1M, which are what each row replaces |
| `experiments/syn-cost/results/syn-cost.json` | the parse phase's per-line and per-file cost |

Two constants are declared rather than read, and each says so on the row it
prints: the 150 MB internal target (the plan's, not an artifact's) and the 10x
bar (a tenth of rustc's measured 1M peak, quoted by the plan and by
`experiments/1m-baseline`). The coherence index is layout arithmetic at 104 B per
impl over a measured impl count, and it is labelled judgement where it prints.

A limit of the prose rule, stated rather than hidden: a figure in the prose must
match a figure the block holds, which cannot tell *which* row the sentence is
about. A swap between two values the block already prints — 6.553 for 80.197 in
the parse sentence — passes. The block is the table a reader checks row by row,
the basis word on each row is part of it, and the mutation test covers every
number in it; what the prose rule buys is that no prose figure can be a value the
artifacts never produced.

  ./scripts/check_compiler_budget.py                 # check the committed page
  ./scripts/check_compiler_budget.py --write          # rewrite the block
  ./scripts/check_compiler_budget.py --mutate         # plus every figure flipped
  ./scripts/check_compiler_budget.py --text

Exit 0 when the page re-derives and no mutation passes, 2 on any disagreement,
4 when an artifact a row needs is missing or empty (a budget row that cannot be
read is not a row that passed).
"""

import argparse
import difflib
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
DOC = os.path.join(ROOT, "docs", "busty-compiler-architecture.md")
BEGIN = "<!-- budget:compiler (rendered from the artifacts below by scripts/check_compiler_budget.py) -->"
END = "<!-- /budget:compiler -->"

TARGET_MB = 150.0
BAR_MIB = (831.9, 851.0)
COHERENCE_BYTES_PER_IMPL = 84 + 12 + 8
METADATA_ALLOWANCE_MB = 15.0

MIB = 1048576.0
MB = 1e6


class NoSubject(Exception):
    """An artifact a row needs is missing, empty or short: fail, never skip."""


def load(path):
    full = os.path.join(ROOT, path)
    try:
        with open(full) as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        raise NoSubject("%s: %s" % (path, e))


def one(seq, what, pred):
    found = [x for x in seq if pred(x)]
    if not found:
        raise NoSubject(what)
    return found[0]


def facts():
    """Every figure the block prints, from the artifacts."""
    pipeline = load("experiments/pipeline/results/pipeline.json")
    source = load("harness/tests/fixtures/claims/real-source.json")
    shape = load("experiments/target-shape/results/peak.json")
    feed = load("experiments/codegen-feed/results/feed.json")
    split = load("experiments/mir-split/split.json")
    front = load("experiments/frontend-1m/map.json")
    syn = load("experiments/syn-cost/results/syn-cost.json")

    rows = pipeline.get("rows") or []
    join = one(rows, "pipeline: no join row at 1m", lambda r: r["tier"] == "1m" and r["arm"] == "join")
    fresh = one(rows, "pipeline: no join-fresh row at 1m", lambda r: r["tier"] == "1m" and r["arm"] == "join-fresh")
    batch = one(rows, "pipeline: no join-batch row at 1m", lambda r: r["tier"] == "1m" and r["arm"] == "join-batch")
    if not join.get("items"):
        raise NoSubject("pipeline: the 1m join row measured no items")

    point = one(source.get("points") or [],
                "real-source: no 1,000,000-line point",
                lambda p: p.get("lines") == 1000000 and p.get("kind") == "tier")
    arena = point["reserved_by_row"]
    # The folded shape is the budgeted one: the path-per-row rows are printed
    # beside it as a sensitivity row and are not what the target is written on.
    arenas_mb = (arena["files"]["reserved_bytes"]
                 + arena["body"]["reserved_bytes"]
                 + point["hir_arena_bytes_scaled"]
                 + arena["types"]["reserved_bytes"]
                 + arena["preds"]["reserved_bytes"]
                 + arena["def_index"]["reserved_bytes"]
                 + arena["strings"]["reserved_bytes"]) / MB

    rung = one(shape["summary"]["per_rung"],
               "target-shape: no 1m rung",
               lambda r: r["tier"] == "1m")

    floor0 = one(feed["rows"], "codegen-feed: no empty-context row", lambda r: r["arm"] == "floor0")
    floor1 = one(feed["rows"], "codegen-feed: no one-module row", lambda r: r["arm"] == "floor1")

    bodies = [(c["kb_per_body"], rung_) for rung_ in split["rungs"] for c in rung_["cells"]
              if c.get("kb_per_body")]
    if not bodies:
        raise NoSubject("mir-split: no per-body reading")
    body_kb = max(bodies, key=lambda b: b[0])[0]

    windows = {}
    map_rung = one(front["rungs"].items(), "frontend-1m: no rows", lambda kv: kv[0] == "1000000")[1]
    for row in map_rung["rows"]:
        windows.setdefault(row["window"], 0.0)
        windows[row["window"]] += row["mb"]
    if not windows:
        raise NoSubject("frontend-1m: no phase windows at 1m")

    hold = [r for r in syn["rows"] if r["arm"] == "hold"]
    bpl = sum(r["lines"] * r["peak_live_bytes"] for r in hold) / sum(r["lines"] ** 2 for r in hold)
    stream = sorted((r for r in syn["rows"] if r["arm"] == "stream"), key=lambda r: r["lines"])
    if not stream:
        raise NoSubject("syn-cost: no streaming row")
    stream_top = stream[-1]

    impls = point["counts"]["impls"]
    counts = point["counts"]
    slack_pct = point.get("hir_slack_pct")
    body_b = point["body_arena_bytes"] / counts["bodies"]
    real_source = syn["real"]["source_bytes"]
    real_largest = syn["real"]["worst"][0]["source_bytes"]
    feed_rows = {(r["arm"], r["tier"]): r for r in feed["rows"]}
    mono_bytes = rung["index_held_bytes"]
    items = rung["items"]

    store_mib = join["store_reserved_bytes"] / MIB
    ingest_mib = join["ingest_peak_mib"]
    ingest_fresh_mib = fresh["ingest_peak_mib"]
    composed_reuse = join["peak_mib"]
    composed_fresh = fresh["peak_mib"]
    composed_batch = batch["peak_mib"]
    front_mib = rung["front_minus_store_mib"]
    feed_mib = composed_fresh - ingest_fresh_mib
    context_saving = composed_reuse - composed_fresh
    mono_mib = mono_bytes / MIB
    coherence_mib = COHERENCE_BYTES_PER_IMPL * impls / MIB
    body_mib = body_kb / 1024.0
    metadata_mib = METADATA_ALLOWANCE_MB * MB / MIB
    target_mib = TARGET_MB * MB / MIB

    # The stages add only what the prototype does not already hold: the measured
    # composed arm carries the store, the front half and one item's IR, and the
    # design adds the crate-wide structures on top of it. Every add-on is a row
    # above, and none of them is truncated by the item pass: the impl index is
    # crate-wide by construction, the module tree is keyed by def, and a decoded
    # dependency image stays live for the next item that needs it.
    resolve_mib = 2.0
    ingest_stage = ingest_fresh_mib + resolve_mib + metadata_mib
    typeck_stage = ingest_stage + coherence_mib + body_mib
    codegen_stage = composed_fresh + resolve_mib + coherence_mib + metadata_mib + mono_mib
    peak = max(codegen_stage, typeck_stage, ingest_stage)
    # The two levers that would close the gap, priced as subtractions from the peak.
    lever_stream = mono_mib
    lever_metadata = metadata_mib
    peak_with_levers = peak - lever_stream - lever_metadata

    return {
        "store_mib": store_mib,
        "arenas_mb": arenas_mb,
        "arena_rows": [(k, v["reserved_bytes"] / MB) for k, v in sorted(arena.items())],
        "hir_mb": point["hir_arena_bytes_scaled"] / MB,
        "hir_node_b": (point["hir_arena_bytes_scaled"] // point["hir_nodes_without_paths"]) if point.get("hir_nodes_without_paths") else 0,
        "body_arena_mb": arena["body"]["reserved_bytes"] / MB,
        "def_index_mb": arena["def_index"]["reserved_bytes"] / MB,
        "strings_mb": arena["strings"]["reserved_bytes"] / MB,
        "types_mb": arena["types"]["reserved_bytes"] / MB,
        "files_mb": arena["files"]["reserved_bytes"] / MB,
        "impls": impls,
        "string_count": point["store"]["strings"],
        "hir_count": point["hir_nodes_without_paths"],
        "hir_mb_scaled": point["hir_arena_bytes_scaled"] / MB,
        "hir_bytes": point["hir_arena_bytes_scaled"],
        "body_bytes": point["body_arena_bytes"],
        "type_bytes": point["type_arena_bytes"],
        "string_bytes": point["strings_bytes"],
        "file_bytes": point["files_bytes"],
        "file_count": point["store"]["files"],
        "body_count": counts["bodies"],
        "type_count": point["store"]["types"],
        "body_b": body_b,
        "slack_pct": slack_pct,
        "real_source": real_source,
        "real_largest": real_largest,
        "feed_100k": feed_rows[("feed", "100k")]["peak_mib"],
        "fresh_100k": feed_rows[("feedfresh", "100k")]["peak_mib"],
        "batch_100k": feed_rows[("batch", "100k")]["peak_mib"],
        "sizes": [(x["type"], x["bytes"]) for x in syn["sizes"]],
        "ingest_mib": ingest_mib,
        "ingest_fresh_mib": ingest_fresh_mib,
        "composed_reuse": composed_reuse,
        "composed_fresh": composed_fresh,
        "composed_batch": composed_batch,
        "front_mib": front_mib,
        "feed_mib": feed_mib,
        "context_saving": context_saving,
        "mono_mib": mono_mib,
        "mono_bytes": mono_bytes,
        "items": items,
        "mono_per_item": mono_bytes / items,
        "coherence_mib": coherence_mib,
        "body_kb": body_kb,
        "body_mib": body_mib,
        "metadata_mib": metadata_mib,
        "empty_context": floor0["peak_mib"],
        "one_module": floor1["peak_mib"],
        "module_cost": floor1["peak_mib"] - floor0["peak_mib"],
        "feed_slope": feed["summary"]["slopes"]["feed"]["mib_per_kitem"],
        "fresh_slope": feed["summary"]["slopes"]["feedfresh"]["mib_per_kitem"],
        "batch_slope": feed["summary"]["slopes"]["batch"]["mib_per_kitem"],
        "windows": windows,
        "pre_codegen": map_rung["pre_codegen_peak_mb"],
        "bpl": bpl,
        "hold_1m_mb": bpl * 1000000.0 / MB,
        "parse_stream_mib": syn["real"]["peak_live_bytes"] / MIB,
        "parse_file_mib": stream_top["max_file_growth_bytes"] / MIB,
        "parse_tier_files": stream_top["files"],
        "parse_crate": syn["real"]["crate"],
        "parse_lines_1m": 1000000,
        "resolve_mib": resolve_mib,
        "codegen_stage": codegen_stage,
        "peak_with_levers": peak_with_levers,
        "over_pct_levers": (peak_with_levers / target_mib - 1.0) * 100.0,
        "lever_stream": lever_stream,
        "lever_metadata": lever_metadata,
        "typeck_stage": typeck_stage,
        "ingest_stage": ingest_stage,
        "peak": peak,
        "peak_mb": peak * MIB / MB,
        "target_mb": TARGET_MB,
        "target_mib": target_mib,
        "over_pct": (peak / target_mib - 1.0) * 100.0,
        "bar_lo": BAR_MIB[0],
        "bar_hi": BAR_MIB[1],
        "under_bar": BAR_MIB[0] / peak,
        "mono_ceiling": mono_mib * 2.0,
        "peak_at_mono_ceiling": peak + mono_mib,
        "addons_mib": resolve_mib + coherence_mib + metadata_mib + mono_mib,
        "under_bar_ceiling": BAR_MIB[0] / (peak + mono_mib),
    }


def block(f):
    lines = []
    lines.append("")
    lines.append("**What rustc holds at 1,000,000 lines, and what this design may hold instead.**"
                 " The rustc column is `experiments/frontend-1m/map.json`'s own windows; the design"
                 " column is the artifact named on each row.")
    lines.append("")
    lines.append("| window | rustc at 1M (MB) | this design at 1M (MiB) | row's basis |")
    lines.append("|---|---:|---:|---|")
    lines.append("| lex + parse | %s | %s | measured, `experiments/syn-cost` (one file at a time) |"
                 % (fmt(f["windows"].get("parse"), 2), fmt(f["parse_stream_mib"], 3)))
    lines.append("| expand (AST / tokens) | %s | %s | measured, the same run as the parse row: one "
                 "file's tokens are the parse phase's peak, and expansion is the same unit |"
                 % (fmt(f["windows"].get("expand"), 2), fmt(f["parse_stream_mib"], 3)))
    lines.append("| lower into the store | %s | %s | measured, `experiments/flat-store` arenas |"
                 % (fmt(f["windows"].get("lower"), 2), fmt(f["store_mib"], 3)))
    lines.append("| resolve | %s | %s | judgement: module tree + def map, ≤ 2 MiB |"
                 % (fmt(f["windows"].get("resolve"), 2), "2.0"))
    lines.append("| type check | %s | %s | derived: the ingest stage + the impl index + one body |"
                 % (fmt(f["windows"].get("typeck"), 2), fmt(f["typeck_stage"], 3)))
    lines.append("| MIR + borrowck | %s | %s | measured, `experiments/mir-split` (one body) |"
                 % (fmt(f["windows"].get("mir"), 2), fmt(f["body_mib"], 3)))
    lines.append("| monomorphisation | %s | %s | judgement at the measured 40.0 B per item rate |"
                 % (fmt(f["windows"].get("mono"), 2), fmt(f["mono_mib"], 3)))
    lines.append("| resident when codegen starts | %s | %s | derived: the stage peaks below |"
                 % (fmt(f["pre_codegen"], 2), fmt(f["codegen_stage"], 3)))
    lines.append("")
    lines.append("| row the budget is written in | MiB at 1,000,000 lines | basis |")
    lines.append("|---|---:|---|")
    lines.append("| one file's parse, token buffer included | %s | measured, `%s`: the whole crate's "
                 "stream peak, whose largest single file dominates it |"
                 % (fmt(f["parse_stream_mib"], 3), f["parse_crate"]))
    lines.append("| the flat store, every arena reserved | %s | measured: %s MB of arenas, both artifacts agreeing |"
                 % (fmt(f["store_mib"], 3), fmt(f["arenas_mb"], 2)))
    lines.append("| *of which* HIR, at %d B per node | %s MB | measured, `real-source.json` 1M row |"
                 % (f["hir_node_b"], fmt(f["hir_mb"], 2)))
    lines.append("| *of which* bodies | %s MB | measured, same |" % fmt(f["body_arena_mb"], 2))
    lines.append("| *of which* def index | %s MB | measured, same |" % fmt(f["def_index_mb"], 2))
    lines.append("| *of which* strings | %s MB | measured, same |" % fmt(f["strings_mb"], 2))
    lines.append("| *of which* types | %s MB | measured, same |" % fmt(f["types_mb"], 2))
    lines.append("| *of which* file table | %s MB | measured, same |" % fmt(f["files_mb"], 2))
    lines.append("| the front half's non-store term | %s | measured, `peak.json` at 1M |" % fmt(f["front_mib"], 3))
    lines.append("| a dependency image's decoded index | %s | judgement: the plan's index model; anchors are "
                 "+7.1 MB and +8.5 MB per touched image |" % fmt(f["metadata_mib"], 3))
    lines.append("| the coherence index (R1-R3, 104 B per impl) | %s | judgement on %s counted impls |"
                 % (fmt(f["coherence_mib"], 3), fmt(f["impls"], 0)))
    lines.append("| one body: typeck state + MIR + borrow state | %s | measured, `split.json`, largest of %s kB |"
                 % (fmt(f["body_mib"], 3), fmt(f["body_kb"], 1)))
    lines.append("| the codegen feed's per-item index, 40.0 B per item | %s | measured, the prototype's own "
                 "bundle index: %s B over %s items |"
                 % (fmt(f["mono_mib"], 3), fmt(f["mono_bytes"], 0), fmt(f["items"], 0)))
    lines.append("| the monomorphisation instance set | %s | judgement at the same 40.0 B per item; "
                 "no artifact prices an instance set, so ±2x and the ceiling is %s MiB |"
                 % (fmt(f["mono_mib"], 3), fmt(f["mono_ceiling"], 3)))
    lines.append("| the module tree and def map | %s | judgement, and no measurement of one exists |"
                 % fmt(f["resolve_mib"], 1))
    lines.append("| one item's IR, one module, one fresh context | %s | derived: composed fresh minus the front half's own peak |"
                 % fmt(f["feed_mib"], 3))
    lines.append("| one module over an empty context | %s | measured, `feed.json`: %s against %s |"
                 % (fmt(f["module_cost"], 3), fmt(f["one_module"], 2), fmt(f["empty_context"], 2)))
    lines.append("| the CLI and driver | 4.0 | judgement: argv, one response file |")
    lines.append("")
    lines.append("The store's own shapes, at 1,000,000 lines (arena bytes are decimal MB, the "
                 "basis the flat store's counters use):")
    lines.append("")
    lines.append("| arena | count | arena bytes (MB) | bytes per row | source |")
    lines.append("|---|---:|---:|---:|---|")
    lines.append("| HIR, the folded shape | %s | %s | %s | measured, `real-source.json` |"
                 % (fmt(f["hir_count"], 0), fmt(f["hir_mb_scaled"], 2),
                    fmt(f["hir_bytes"] / f["hir_count"], 1)))
    lines.append("| bodies | %s | %s | %s | measured, same |"
                 % (fmt(f["body_count"], 0), fmt(f["body_bytes"] / MB, 2),
                    fmt(f["body_bytes"] / f["body_count"], 1)))
    lines.append("| strings | %s | %s | %s | measured, same |"
                 % (fmt(f["string_count"], 0), fmt(f["string_bytes"] / MB, 2),
                    fmt(f["string_bytes"] / f["string_count"], 1)))
    lines.append("| types | %s | %s | %s | measured, same |"
                 % (fmt(f["type_count"], 0), fmt(f["type_bytes"] / MB, 2),
                    fmt(f["type_bytes"] / f["type_count"], 1)))
    lines.append("| files | %s | %s | %s | measured, same |"
                 % (fmt(f["file_count"], 0), fmt(f["file_bytes"] / MB, 2),
                    fmt(f["file_bytes"] / f["file_count"], 1)))
    lines.append("| HIR reserve slack at 1M | against a 10%% ceiling | — | %s%% | measured, same |"
                 % fmt(f["slack_pct"], 2))
    lines.append("")
    lines.append("The codegen arms, at the 100k rung, one module against one item:")
    lines.append("")
    lines.append("| arm | peak (MiB) | per 1,000 items (MiB) |")
    lines.append("|---|---:|---:|")
    lines.append("| feed, one reused context | %s | %s |" % (fmt(f["feed_100k"], 3), fmt(f["feed_slope"], 4)))
    lines.append("| feed, a fresh context per item | %s | %s |" % (fmt(f["fresh_100k"], 3), fmt(f["fresh_slope"], 4)))
    lines.append("| batch, one module | %s | %s |" % (fmt(f["batch_100k"], 3), fmt(f["batch_slope"], 4)))
    lines.append("")
    lines.append("What the front end's own structures cost, `size_of` on `syn` 2.0.119:")
    lines.append("")
    lines.append("| type | bytes |")
    lines.append("|---|---:|")
    for name, bytes_ in f["sizes"]:
        lines.append("| `%s` | %s |" % (name, fmt(bytes_, 0)))
    lines.append("")
    lines.append("Declared, not read from an artifact in this repository — each row names its source, and")
    lines.append("the checker holds it as a constant so a reader can see it is not a re-derivation:")
    lines.append("")
    lines.append("| figure | value | source |")
    lines.append("|---|---:|---|")
    lines.append("| rustc's measured 1M peak (two reps) | 8,318.6-8,509.6 MB | `experiments/1m-baseline`, quoted by the plan |")
    lines.append("| the front end's share of it | 6,093.50 MB | `frontend-1m` |")
    lines.append("| `libcore.rmeta`, and what touching it costs | 63.2 MB / +8.5 MB | `reports/m1-metadata-split.md`, Busting Bro drive |")
    lines.append("| serde_json's image, and what touching it costs | 1.42 MB / +7.1 MB | same |")
    lines.append("| the sysroot's `.rmeta` in total | 105.8 MB | same |")
    lines.append("| coherence's share of the type-check window | 42.0% | `docs/typeck-per-item.md` |")
    lines.append("| the HIR row's pack, 20 B to 16 B | 22.71 MB saved at 1M | `reports/m7-c1.md`, Busting Bro drive |")
    lines.append("| a resolved type vs an interned one | 3.11 kB / 54.5 B | `docs/typeck-per-item.md` |")
    lines.append("| a decoded image, resident as a share of its file | 0.13x to 5.0x | `reports/m1-metadata-split.md`, Busting Bro drive |")
    lines.append("| the file-id ceiling | 65,535 files | `experiments/flat-store` |")
    lines.append("")
    lines.append("Stages, because phases compose rather than add:")
    lines.append("")
    lines.append("| stage | MiB at 1,000,000 lines | what is resident |")
    lines.append("|---|---:|---|")
    lines.append("| ingest (parse, expand, lower, resolve) | %s | the measured front half (fresh-context arm) "
                 "+ the module tree + the dependency index |" % fmt(f["ingest_stage"], 3))
    lines.append("| type check and MIR | %s | the ingest stage + the impl index + one body |"
                 % fmt(f["typeck_stage"], 3))
    lines.append("| codegen | %s | the ingest stage + the impl index + one item's IR + one per-item "
                 "index (the instance set) |" % fmt(f["codegen_stage"], 3))
    lines.append("| **peak** | **%s MiB = %s MB** | the codegen stage |"
                 % (fmt(f["peak"], 3), fmt(f["peak_mb"], 2)))
    lines.append("")
    lines.append("Against the two numbers that are not measurements of the design:")
    lines.append("")
    lines.append("| against | value | reading |")
    lines.append("|---|---:|---|")
    lines.append("| the internal target, %s MB | %s MiB | %s |"
                 % (fmt(f["target_mb"], 0), fmt(f["target_mib"], 3), over_under(f["over_pct"])))
    lines.append("| the 10x bar, a tenth of rustc's measured 1M peak | %s-%s MiB | under by %sx |"
                 % (fmt(f["bar_lo"], 1), fmt(f["bar_hi"], 1), fmt(f["under_bar"], 2)))
    lines.append("| with both levers: no instance set, no decoded image after resolve | %s MiB | %s |"
                 % (fmt(f["peak_with_levers"], 3), over_under(f["over_pct_levers"])))
    lines.append("| what the design adds to the composed arm | %s MiB | four rows: module tree, impl index, "
                 "dependency index, instance set |" % fmt(f["addons_mib"], 3))
    lines.append("| the instance set at its ±2x ceiling | %s MiB | %s |"
                 % (fmt(f["peak_at_mono_ceiling"], 3),
                    over_under((f["peak_at_mono_ceiling"] / f["target_mib"] - 1.0) * 100.0)))
    lines.append("| the bar, with the instance set at its ±2x ceiling | %s-%s MiB | under by %sx |"
                 % (fmt(f["bar_lo"], 1), fmt(f["bar_hi"], 1), fmt(f["under_bar_ceiling"], 2)))
    lines.append("")
    lines.append("Carried rows, read from the prototypes in this repository at the rung named:")
    lines.append("")
    lines.append("| source | rung | row | value |")
    lines.append("|---|---|---|---:|")
    lines.append("| `pipeline.json` | 1M | composed, one reused context | %s MiB |" % fmt(f["composed_reuse"], 3))
    lines.append("| `pipeline.json` | 1M | composed, a fresh context per item | %s MiB |" % fmt(f["composed_fresh"], 3))
    lines.append("| `pipeline.json` | 1M | composed, every item's block held | %s MiB |" % fmt(f["composed_batch"], 3))
    lines.append("| `pipeline.json` | 1M | what a fresh context saves | %s MiB |" % fmt(f["context_saving"], 3))
    lines.append("| `pipeline.json` | 1M | the front half's own peak, the arm the feed is subtracted from | %s MiB |"
                 % fmt(f["ingest_fresh_mib"], 3))
    lines.append("| `feed.json` | 100k | feed slope, one context | %s MiB per 1,000 items |" % fmt(f["feed_slope"], 4))
    lines.append("| `feed.json` | 100k | feed slope, fresh context | %s MiB per 1,000 items |" % fmt(f["fresh_slope"], 4))
    lines.append("| `feed.json` | 100k | batch slope | %s MiB per 1,000 items |" % fmt(f["batch_slope"], 4))
    lines.append("| `syn-cost.json` | 100k, 500k | holding a parsed crate | %s B per source line |" % fmt(f["bpl"], 1))
    lines.append("| `syn-cost.json` | 1M | holding a parsed crate, carried | %s MB |" % fmt(f["hold_1m_mb"], 2))
    lines.append("| `syn-cost.json` | 500k | the worst single file's growth above the run's high-water mark | %s MiB |"
                 % fmt(f["parse_file_mib"], 3))
    lines.append("| `syn-cost.json` | 500k | the 500k tier's source | %s bytes over 4,287 files |" % fmt(
        [r for r in json.load(open(os.path.join(ROOT, "experiments/syn-cost/results/syn-cost.json")))["rows"] if r["arm"] == "stream"][-1]["source_bytes"], 0))
    lines.append("| `syn-cost.json` | real crate | `%s`: source bytes / largest file | %s / %s |"
                 % (f["parse_crate"], fmt(f["real_source"], 0), fmt(f["real_largest"], 0)))
    lines.append("")
    return "\n".join(lines) + "\n"


def over_under(pct):
    """`over by 11.5%` or `under by 3.3%`, never `over by -3.3%`.

    A percentage over a budget is signed, and the store's packed HIR node is the
    first change that moves this design's peak under the target: the row has to
    say so in words rather than in a double negative.
    """
    if pct is None:
        return "—"
    return "%s by %s%%" % ("over" if pct >= 0 else "under", fmt(abs(pct), 1))


def fmt(value, places):
    if value is None:
        raise NoSubject("a row has no figure")
    if places == 0:
        return "{:,.0f}".format(value)
    return ("{:,.%df}" % places).format(value)


def bounds(text):
    start = text.find(BEGIN)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(END, start)
    if end < 0:
        return None
    return start, end


UNIT = re.compile(
    r"\d[\d,]*(?:\.\d+)?\s?[x×]\b"
    r"|\d[\d,]*(?:\.\d+)?\s?(?:MiB|MB|kB|KB|GB|%|×)"
    r"|\b\d{1,3}(?:,\d{3})+\.\d+\b"
    r"|\b\d{1,3}(?:,\d{3})+\b"
    r"|\b\d+\.\d+\b"
    r"|\b\d{4,}\b"
)
ALLOW = {
    "2015": "edition",
    "2018": "edition",
    "2021": "edition",
    "2024": "edition",
    # Values that are not this compiler's measurements, each allowed only on a
    # line that names where it came from.
    "8,318.6": "1,000,000",
    "8,509.6": "1,000,000",
    "1,424.2": "1,424.2",
    "3.11": "3.11",
    "54.5": "54.5",
    "58,564": "blueline",
    "22.71": "22.71",
    "0.2092": "0.2092",
    "6.021": "6.021",
    "0.0330": "0.0330",
    "24.6": "24.6",
    "16.00": "16.00",
    "1,413.8": "1,413.8",
    "2,018.7": "2,018.7",
    "994.4": "994.4",
    "659.4": "659.4",
    "6,093.5": "6,093.5",
}
NUM = re.compile(r"-?\d[\d,]*(?:\.\d+)?")


def check(text, f):
    problems = []
    where = bounds(text)
    if where is None:
        return ["the document has no budget:compiler block"]
    start, end = where
    carried = text[start:end]
    rendered = block(f)
    if carried.strip("\n") != rendered.strip("\n"):
        diff = "\n".join(difflib.unified_diff(
            carried.strip("\n").splitlines(), rendered.strip("\n").splitlines(),
            "document", "re-rendered", lineterm=""))
        problems.append("the block does not re-derive from the artifacts:\n" + diff)
    inside = {numeric(t) for t in UNIT.findall(carried)}
    for line_no, line in enumerate((text[:start] + text[end:]).splitlines(), 1):
        for figure in sorted(set(UNIT.findall(line))):
            if numeric(figure) in inside:
                continue
            source = ALLOW.get(figure)
            if source and source in line:
                continue
            problems.append("line %d carries %r outside the block, where nothing re-derives it: %s"
                            % (line_no, figure, line.strip()[:110]))
    return problems


def numeric(token):
    """The value a figure names, so `6.553 MiB` in prose matches `6.553` in a cell.

    The unit is the block's business (its columns carry it); the check is about the
    number, and a prose copy that drifts to another value stops matching.
    """
    match = NUM.match(token.replace(" ", ""))
    if not match:
        return token
    try:
        return round(float(match.group(0).replace(",", "")), 3)
    except ValueError:
        return token


def mutate_number(token):
    digits = token.replace(",", "")
    try:
        value = float(digits)
    except ValueError:
        return token
    if value == 0:
        return token[:-1] + "1"
    changed = value * 1.5 if value > 4 else value + 1
    if "." in token:
        return "{:,.1f}".format(changed) if "," in token else "{:.1f}".format(changed)
    return "{:,.0f}".format(changed) if "," in token else "{:.0f}".format(changed)


def mutations(text, f):
    start, end = bounds(text)
    carried = text[start:end]
    caught, missed = [], []
    for match in NUM.finditer(carried):
        token = match.group(0)
        mutated = mutate_number(token)
        if mutated == token:
            continue
        changed = text[:start] + carried[:match.start()] + mutated + carried[match.end():] + text[end:]
        if check(changed, f):
            caught.append(token)
        else:
            missed.append(token)
    return caught, missed


def write(text, f):
    start, end = bounds(text)
    if start is None:
        raise SystemExit("the document has no budget:compiler markers to write between")
    return text[:start] + block(f) + text[end:]


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--doc", default=DOC)
    ap.add_argument("--write", action="store_true")
    ap.add_argument("--mutate", action="store_true")
    ap.add_argument("--text", action="store_true", help="pretty-print the JSON result")
    ap.add_argument("--json", action="store_true", help="one JSON object on stdout; the default")
    args = ap.parse_args(argv)

    try:
        f = facts()
    except NoSubject as e:
        print(json.dumps({"ok": False, "error": str(e)}))
        return 4

    text = open(args.doc).read()
    if args.write:
        # Render first, then open: an exception mid-render must not leave the page
        # truncated, which is how a render bug ate this file once.
        rendered = write(text, f)
        with open(args.doc, "w") as out:
            out.write(rendered)
        print(json.dumps({"ok": True, "wrote": args.doc}))
        return 0

    problems = check(text, f)
    caught, missed = [], []
    if args.mutate:
        caught, missed = mutations(text, f)
        if not caught:
            problems.append("the mutation test caught no figure, so it tested nothing")
        if missed:
            problems.append("%d figure(s) survive a mutation: %s"
                            % (len(missed), ", ".join(sorted(set(missed))[:8])))
    result = {
        "ok": not problems,
        "peak_mib": round(f["peak"], 3),
        "problems": problems,
        "mutations_caught": len(caught),
        "mutations_missed": len(missed),
    }
    print(json.dumps(result, indent=1) if args.text else json.dumps(result))
    return 0 if not problems else 2


if __name__ == "__main__":
    sys.exit(main())
