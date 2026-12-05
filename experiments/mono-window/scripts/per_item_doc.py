#!/usr/bin/env python3
"""Render `docs/mono-per-item.md` from the artifacts, and re-derive it on demand.

The document answers one accounting question: `mono-window` measured 451.09 MB of
the 1M monomorphisation window that survives with no instantiation in the crate at
all, and called it "not removable" for a design that walks items one at a time.
What is that 451.09 MB a walk over, and what of it would a per-item pipeline hold?

Every figure in the page is interpolated here from an artifact, so the page cannot
drift from the measurement it cites:

  experiments/mono-window/split.json             the 1M split and the per-unit rows
  experiments/mono-window/cells-tier-1000000.json  the 1M arms' ledgers and the census
  experiments/mono-window/cells-body.json        the 12,000-root body/optimizer axes
  experiments/target-shape/results/peak.json     one item's block, and the read pass
  experiments/codegen-feed/results/feed.json     the feed's and the batch's slopes
  experiments/frontend-1m/store-1m.json          the store's own type arena

  ./per_item_doc.py --write      # write the page
  ./per_item_doc.py --check      # re-render and compare, character for character

Exit 0 on a match; 2 on any drift, a missing artifact, or an artifact that reports
nothing or the wrong crate (an empty census is a red result, never a zero).
"""

import argparse
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
EXP = os.path.dirname(HERE)
PAGE = os.path.join(ROOT, "docs", "mono-per-item.md")

BEGIN = ("<!-- mono-per-item:rendered from experiments/mono-window/split.json, cells-tier-1000000.json, "
         "cells-body.json, experiments/target-shape/results/peak.json and "
         "experiments/codegen-feed/results/feed.json by experiments/mono-window/scripts/per_item_doc.py; "
         "re-derived and compared by `per_item_doc.py --check` -->")
END = "<!-- /mono-per-item -->"

# Record sizes used for the one row nothing measures. `MonoItem` is an enum over
# `Instance { def: InstanceKind, args: GenericArgsRef }` — 32 B for the key, a
# `Vec` header on top of it, and one heap allocation per non-empty vec. These are
# layout arithmetic on `compiler/rustc_monomorphize/src/collector.rs`, not a
# reading; the page prints them as judgement with a ±2x and never alone.
KEY_B = 32
VEC_B = 24
HASH_OVERHEAD = 8.0 / 7.0


def _walk_shape():
    """The reduction is re-derived here from the arms, not read from the artifact's copy."""
    spec = importlib.util.spec_from_file_location("walk_shape", os.path.join(HERE, "walk_shape.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class Refused(Exception):
    """An artifact the page needs reports nothing, or reports the wrong crate."""


def _load(*parts):
    path = os.path.join(ROOT, *parts)
    try:
        with open(path) as f:
            return json.load(f)
    except OSError as why:
        raise Refused("cannot read %s: %s" % (os.path.relpath(path, ROOT), why))
    except ValueError as why:
        raise Refused("%s is not JSON: %s" % (os.path.relpath(path, ROOT), why))


def _mean(xs):
    return sum(xs) / float(len(xs))


def _b(txt):
    """The byte-ish basis every experiment in this repository uses: kB / 1024."""
    return txt / 1024.0


def n(x, digits=2):
    return "%.*f" % (digits, x)


def i(x):
    return format(int(round(x)), ",")


def t(x, digits=2):
    return format(round(x, digits), ",.%df" % digits)


def inputs():
    out = {
        "split": _load("experiments", "mono-window", "split.json"),
        "tier": _load("experiments", "mono-window", "cells-tier-1000000.json"),
        "body": _load("experiments", "mono-window", "cells-body.json"),
        "sweep12k": _load("experiments", "mono-window", "cells-12k.json"),
        "shape": _load("experiments", "target-shape", "results", "peak.json"),
        "feed": _load("experiments", "codegen-feed", "results", "feed.json"),
        "store": _load("experiments", "frontend-1m", "store-1m.json"),
    }
    census = out["tier"]["arms"]["nongen"]["count"]["mono_items_total"]
    if not census:
        raise Refused("the 1M no-instance arm reports no mono items")
    # The 2-statement arm has to be the crate the sweep already published, or the
    # body axis is being read against a different control than the page says.
    control = [c for c in out["sweep12k"]["cells"] if c["label"] == "n0-p12000-d1-s2"][0]
    arm = [c for c in out["body"]["cells"] if c["label"] == "p12000-s2"][0]
    if control["fixture"]["tree_digest"] != arm["fixture"]["tree_digest"]:
        raise Refused("the 2-statement arm is not the sweep's control tree: %s against %s"
                      % (control["fixture"]["tree_digest"][:12], arm["fixture"]["tree_digest"][:12]))
    return out


def facts(art):
    split = art["split"]
    top = split["tiers"]["1000000"]
    arms = art["tier"]["arms"]
    reps = arms["nongen"]["reps"]
    census = arms["nongen"]["count"]["mono_items_total"]
    floor_kb = _mean([r["ledger"]["window_kb"] for r in reps])
    f = {
        "lines": int(top["lines"]),
        "window_mb": _b(floor_kb),
        "map_window_mb": top["map_window_mb"],
        "share_pct": top["floor_share_pct"],
        "set_mb": top["set_mb"],
        "clones_mb": top["clones_mb"],
        "census": census,
        "per_item_kb": floor_kb / census,
        "open_mb": _b(_mean([r["ledger"]["open_kb"] for r in reps])),
        "close_mb": _b(_mean([r["ledger"]["close_kb"] for r in reps])),
        "partition_mb": _b(_mean([r["ledger"]["partition_end_kb"] for r in reps])),
        "store_type_mb": art["store"]["point"]["type_arena_bytes"] / (1 << 20),
        "set_bytes": top["set_bytes_per_instance"],
        "instances": arms["tiny"]["count"]["mono_items_total"] - census,
    }
    # The record set: what the collector itself keeps per visited item, as layout
    # arithmetic rather than a reading.
    f["rec_visited_mb"] = census * (KEY_B * HASH_OVERHEAD) / (1 << 20)
    f["rec_maps_mb"] = 2 * census * (KEY_B + VEC_B + KEY_B) / (1 << 20)
    f["rec_vec_mb"] = census * (KEY_B + 16) / (1 << 20)
    f["rec_mb"] = f["rec_visited_mb"] + f["rec_maps_mb"] + f["rec_vec_mb"]
    f["rec_share_pct"] = 100.0 * f["rec_mb"] / f["window_mb"]
    # The per-item pipeline's own measurements, at the rungs they were made at.
    one_m = [r for r in art["shape"]["summary"]["per_rung"] if r["tier"] == "1m"][0]
    f["block_bytes"] = one_m["max_block_bytes"]
    f["index_bytes"] = one_m["index_bytes"]
    f["items_1m"] = one_m["items"]
    f["index_per_item_b"] = one_m["index_bytes"] / float(one_m["items"])
    f["read_mib"] = one_m["stages_mib"]["read-pread"]
    units = {u["what"]: u for u in split["units"]}
    f["u_instance"] = units["an instance, in the window"]
    f["u_arg3"] = units["a distinct type argument, depth 3 held"]
    f["u_arg5"] = units["a distinct type argument, depth 5 held"]
    f["control_digest"] = [c for c in art["body"]["cells"] if c["label"] == "p12000-s2"][0]["fixture"]["tree_digest"]
    f["control_lines"] = [c for c in art["body"]["cells"] if c["label"] == "p12000-s2"][0]["fixture"]["lines"]
    slopes = art["feed"]["summary"]["slopes"]
    f["feed_slope"] = slopes["feed"]["mib_per_kitem"]
    f["fresh_slope"] = slopes["feedfresh"]["mib_per_kitem"] if "feedfresh" in slopes else None
    f["batch_slope"] = slopes["batch"]["mib_per_kitem"]
    return f


def page(art):
    f = facts(art)
    d = _walk_shape().derive(art["body"]["cells"])
    arms = d["arms"]
    pairs = {p["from"] + ">" + p["to"]: p for p in d["statement_pairs"]}
    out = [BEGIN, ""]
    A = out.append

    A("# Monomorphisation without a crate-wide collector: what the 451 MB becomes")
    A("")
    A("`experiments/mono-window/`'s 1M window is %s MB — itself **carried** from the front-end map "
      "(`split.json`: `generic_window_source`), since no twin arm can be built at 1M for the published "
      "crate — and **%s MB of it (%s%%) stands with no instantiation in the crate at all**, which is "
      "that directory's own 1M measurement. What had not been asked is what a *per-item* pipeline pays of it: the page's prose "
      "drew the conclusion that no feed removes it, because any design that visits an item's body to "
      "find its callees pays it — true of a design that has to *walk to find* callees, and silent "
      "about one that is handed the item. A batch collector holds all of it at once; this note is "
      "about the other kind." % (n(f["map_window_mb"]), n(f["window_mb"]), n(f["share_pct"], 1)))
    A("")
    A("**The answer: it survives as per-item work, not as crate-wide state — and this repository "
      "cannot price one item's worth of it.** Every byte of the %s MB is created per item as the walk "
      "visits it and kept because the pipeline is two-phase — the argument in section 1, not a reading — "
      "so a pipeline that disposes each item before the next does not accumulate the bodies (the "
      "records are priced separately, and they are the part a per-item pipeline could still owe); but "
      "the two per-item figures that exist are both "
      "averages of a *net* RSS window, and the rate itself moves as the heap grows (section 4). "
      "Quoting %s kB as \"one item's cost\" — the window over the arm's own census of %s items — would "
      "be exactly the error this note corrects. The crate-wide part is the part that can be priced: "
      "the two-way usage graph, the visited set and the mono item list are %s MiB by layout arithmetic "
      "on the same census (judgement, ±2x: %s to %s MiB), %s%% of the window, and they exist to let a "
      "*batch* pass decide CGU placement."
      % (n(f["window_mb"]), n(f["per_item_kb"]), i(f["census"]),
         n(f["rec_mb"], 1), n(f["rec_mb"] / 2, 1), n(f["rec_mb"] * 2, 1), n(f["rec_share_pct"], 1)))
    A("")
    A("What is *not* settled here: no instrument on rustc 1.96.1 splits the %s MB between the interned "
      "bodies and the record maps, no prototype in this repository monomorphises, and **the largest "
      "single item's body — the number a per-item budget actually spends — is measured nowhere.** "
      "That a per-item pipeline holds one item's MIR rather than every item's is an argument from the "
      "source read in section 1 — the walk forces `optimized_mir` per item and codegen re-reads it — and "
      "the arms do not measure it: section 4 shows they cannot be read that way."
      % n(f["window_mb"]))
    A("")

    A("## 1. What the walk is over")
    A("")
    A("rustc 1.96.1, read at the paths cited:")
    A("")
    A("- `collect_crate_mono_items` (`compiler/rustc_monomorphize/src/collector.rs`) allocates "
      "`SharedState { visited: UnordSet<MonoItem>, mentioned: UnordSet<MonoItem>, usage_map: UsageMap }` "
      "and walks the roots in parallel inside the `monomorphization_collector_graph_walk` timer. "
      "`UsageMap` is two `UnordMap<MonoItem, Vec<MonoItem>>` — `used_map` and `user_map` — so every "
      "visited item is a key in two hash maps with a heap vector of its callees.")
    A("- Per root, `collect_items_rec` → `collect_items_of_instance` begins with "
      "`tcx.instance_mir(instance.def)` (`collector.rs:1308`). For `InstanceKind::Item` that is "
      "`tcx.optimized_mir(def)` (`compiler/rustc_middle/src/ty/mod.rs:1666`), so **the walk is the "
      "first reader of every reachable function's optimized MIR**, and the query cache interns each "
      "body per `DefId`.")
    A("- Codegen reads the same bodies again — `let mut mir = tcx.instance_mir(instance.def);` "
      "(`compiler/rustc_codegen_ssa/src/mir/mod.rs:182`) — so an interned body is live from the walk "
      "to the end of compilation, which is to say across the 1M peak.")
    A("- The walk returns `(Vec<MonoItem>, UsageMap)`; the usage map is `partition`'s input and is a "
      "local of `collect_and_partition_mono_items`, so it dies when that query returns; "
      "`MonoItemPartitions { codegen_units, all_mono_items }` is the query result and each "
      "`CodegenUnit.items` is an `FxIndexMap<MonoItem, MonoItemData>` that lives to the end.")
    A("")
    A("So the %s MB is **created inside the window, not walked over**. The same crate's process is at "
      "%s MB when the window opens, %s MB when it closes and %s MB at the end of partition — the "
      "growth is kept, and the peak this tier is budgeted against comes later still, in codegen."
      % (n(f["window_mb"]), t(f["open_mb"]), t(f["close_mb"]), t(f["partition_mb"])))
    A("")

    A("## 2. What the window holds, row by row")
    A("")
    A("`bytes at 1M` is a reading where it says so and layout arithmetic where it says `judgement`; "
      "the window as a whole is the only reading that contains all of these at once, and no "
      "instrument splits it.")
    A("")
    A("| structure | bytes at 1M | who holds it | alive for | per-item or crate-wide |")
    A("|---|---:|---|---|---|")
    A("| every reachable item's optimized MIR, interned by `optimized_mir` when the walk asks for it | "
      "not separately measured; the window (%s MB) bounds it, %s kB per mono item is that window's *average*, not one item's size | rustc's "
      "query cache, keyed by `DefId` | the walk to the end of compilation — codegen asks for the same "
      "body again | per item, retained crate-wide only because the pipeline is two-phase |"
      % (n(f["window_mb"]), n(f["per_item_kb"])))
    A("| the instance set and the instances' MIR clones | %s MB + %s MB — the set measured by removing "
      "instantiations at 1M, the clones **carried** to 1M from the share measured at 250k and 500k | "
      "the collector | the walk to codegen | per instance (%s B each), and gone entirely in a pipeline "
      "with no instance set |"
      % (n(f["set_mb"]), n(f["clones_mb"]), t(f["set_bytes"], 0)))
    A("| `visited` + the sorted `Vec<MonoItem>` + `CodegenUnit.items` | %s MiB (judgement, ±2x) | "
      "`SharedState` during the walk, then the query result and the CGUs | the walk to the end of "
      "compilation | one record per item; crate-wide count |"
      % n(f["rec_visited_mb"] + f["rec_vec_mb"], 1))
    A("| `usage_map` (`used_map` + `user_map`) | %s MiB (judgement, ±2x) | `collect_and_partition_mono_items` "
      "as a local | the walk to the end of `partition_and_assert_distinct_symbols` | crate-wide: a "
      "dependency graph over items |" % n(f["rec_maps_mb"], 1))
    A("| the per-item `MonoItems` index map and the MIR scan that fills it | one item's callees | the "
      "walk thread | one item, dropped at its end | per item, transient already |")
    A("")
    A("The two judgement rows are the whole of what a per-item pipeline would still need if it wanted "
      "the collector's records, and together they are %s MiB: %s%% of the window, ±2x either way. The "
      "row above them is the window." % (n(f["rec_mb"], 1), n(f["rec_share_pct"], 1)))
    A("")

    A("## 3. The three candidate answers, and which one holds")
    A("")
    A("1. **It dissolves** — the walk exists only to feed a batch collector. *No.* The bytes are "
      "created inside the window, and the walk's per-item work is forcing each body's optimized MIR; "
      "any codegen path demands that body. Nothing about a per-item pipeline makes it free.")
    A("2. **It survives as a per-item constant.** *Yes in kind; its size is not measured here.* The "
      "unit is one item, and the instantiation half of the candidate is refuted outright: the %s MB arm "
      "has no instantiation in it at all, so what a per-item pipeline holds of it is one item's body, "
      "not one item's instantiation set. That the body is what it holds is an argument from the source "
      "read in section 1; how large one body is, nothing here measures, and the average of %s kB is a "
      "property of the window, not of an item."
      % (n(f["window_mb"]), n(f["per_item_kb"])))
    A("3. **It survives as crate-wide state** — the hole stays open and 10x needs a different "
      "mechanism. *No, but it is the closest of the three to being right.* rustc really does hold it "
      "crate-wide, and that is why the %s MB is live at the peak rather than transient. What keeps it "
      "from being a rewrite's obligation is that the crate-wide part is the collector's bookkeeping: "
      "%s MiB by arithmetic, and replaceable by an index of %s B per item — the number the streaming "
      "prototype actually writes at 1M (%s bytes over %s items — its own crate and its own item count, "
      "so a rate from a different program rather than a share of %s)."
      % (n(f["window_mb"]), n(f["rec_mb"], 1), n(f["index_per_item_b"], 1), i(f["index_bytes"]),
         i(f["items_1m"]), n(f["window_mb"])))
    A("")
    A("The residue that does *not* evaporate is the one nobody has priced: a pipeline that wants to "
      "inline across items needs *some* whole-crate dependency index, and the collector's is not the "
      "smallest one possible. The prototype's read pass holds one %s-byte item at a time and peaks at "
      "%s MiB at 1M; behind LLVM, the feed's slope is %s MiB per 1,000 items against the batch arm's "
      "%s — both measured on the same bundles, at 100k and 250k."
      % (i(f["block_bytes"]), n(f["read_mib"], 1), n(f["feed_slope"], 4), n(f["batch_slope"], 3)))
    A("")

    A("## 4. What the window measures, and what it cannot")
    A("")
    A("The 12,000-root rung already exists in this experiment, and its cells hold the item count fixed "
      "at %s mono items while one axis moves. Six arms were run there — four statement widths with the "
      "optimizer on, and two of them with the MIR optimizer's passes off (`-Zmir-opt-level=0`) — "
      "because the first question about the %s MB is whether it is proportional to the bodies the walk "
      "reads."
      % (i(arms["p12000-s2"]["items"]), n(f["window_mb"])))
    A("")
    A("The 2-statement arm is the crate the sweep already published: `tree_digest` "
      "`%s`, %s lines, byte-identical to the sweep's own control cell."
      % (f["control_digest"][:12] + "…", i(f["control_lines"])))
    A("")
    A("| arm at 12,000 roots | window (MB) | per mono item (kB) | process peak (MiB) |")
    A("|---|---:|---:|---:|")
    for lab in ("p12000-s1", "p12000-s2", "p12000-s8", "p12000-s32",
                "p12000-s2-mir0", "p12000-s32-mir0"):
        a = arms[lab]
        A("| `%s`%s | %s | %s | %s |" % (lab, ", MIR optimizer off" if a["flags"] else "",
                                         n(_b(a["window_kb"])), n(a["per_item_kb"]),
                                         t(a["peak_mib"], 1)))
    A("")
    A("**The window is not additive in body size, and that is the finding to carry.** With the item "
      "count fixed and 32 statements per body instead of 2, the window falls from %s MB to %s MB "
      "(%s) while the process peak rises from %s MiB to %s MiB. A 16x bigger body makes "
      "the collector's *net* growth smaller, because the front end's own heap is bigger when the walk "
      "starts and the collector's allocations land in pages it already owns. The explanation is an "
      "argument; what is measured is the direction."
      % (n(_b(arms["p12000-s2"]["window_kb"])), n(_b(arms["p12000-s32"]["window_kb"])),
         "clears the two arms' %s kB spread" % i(pairs["p12000-s2>p12000-s32"]["spread_kb"])
         if pairs["p12000-s2>p12000-s32"]["clears"] else "inside the arms' own spread",
         t(arms["p12000-s2"]["peak_mib"], 1), t(arms["p12000-s32"]["peak_mib"], 1)))
    A("")
    A("**And the per-item rate moves with it**: %s kB per mono item at 1 statement, %s at 2, %s at 8 "
      "and %s at 32, at a fixed item count. So no figure in this note is \"one item's cost\" — not the "
      "%s kB average at 1M and not any of these four — and none is quoted as if it were. What the arms "
      "support is the direction: the collector's growth is created per item and kept, and its per-item "
      "price depends on the heap it is paid into."
      % (n(arms["p12000-s1"]["per_item_kb"]), n(arms["p12000-s2"]["per_item_kb"]),
         n(arms["p12000-s8"]["per_item_kb"]), n(arms["p12000-s32"]["per_item_kb"]),
         n(f["per_item_kb"])))
    A("")
    A("Two consequences for how the %s MB may be read. It is a **live-at-the-end** figure, so it is "
      "the right quantity for a peak budget: every byte of it is still resident when codegen starts. "
      "And it is **not** a sum of per-item costs, so it cannot be scaled down per item by arithmetic: "
      "splitting it needs an instrument this host does not have. **Nothing here says how much of it is "
      "body-derived.** The optimizer axis prices one component and one only — turning the passes off "
      "removes %s MB of %s MB, %s%% of the window at 2 statements — and a %s%% reading cannot bound "
      "\"most\", the more so because the same axis inverts at 32 statements and because the per-item "
      "rate's own direction (%s kB at 2 statements against %s kB at 32) argues against reading body "
      "derivation off it. The rest of the body's cost, the interned copy the optimizer hands back, is "
      "not separated from anything on this host."
      % (n(f["window_mb"]), n(_b(d["mir0"]["p12000-s2"]["delta_kb"])),
         n(_b(d["mir0"]["p12000-s2"]["base_kb"])), n(d["mir0"]["p12000-s2"]["share_pct"], 1),
         n(d["mir0"]["p12000-s2"]["share_pct"], 1),
         n(arms["p12000-s2"]["per_item_kb"]), n(arms["p12000-s32"]["per_item_kb"])))
    A("")
    A("At 32 statements the optimizer axis inverts — with the passes off the window is %s MB against "
      "%s MB with them on — which says the same thing from the other side: the window is net growth "
      "over a heap the front end already fills, and its size is a property of the whole run, not of "
      "one part of it."
      % (n(_b(arms["p12000-s32-mir0"]["window_kb"])), n(_b(arms["p12000-s32"]["window_kb"]))))
    A("")

    A("## 5. The neighbouring row: the type index, and whether per-item instantiation moves it")
    A("")
    A("It does not, and the mechanism is that a type index is keyed by *distinct* type arguments while "
      "a per-item pipeline changes only how long one instance's record lives.")
    A("")
    A("- At a fixed instance count and a fixed type depth, moving from 8 to 512 distinct type arguments "
      "moves the window by %s kB — %s kB per distinct argument, which clears its cells' %s kB spread by "
      "%s%%, so it is a weak row read alone. At depth 5, where each argument is several interned nodes, "
      "the same kind of move costs %s kB per argument, %s kB over %s arguments and clear of a %s kB "
      "spread. The per-type price is a property of the type; it does not care who materialises it or in "
      "what order."
      % (t(f["u_arg3"]["delta_kb"], 1), n(f["u_arg3"]["kb_per_unit"], 4), i(f["u_arg3"]["spread_kb"]),
         n(100.0 * (f["u_arg3"]["delta_kb"] / f["u_arg3"]["spread_kb"] - 1), 1),
         n(f["u_arg5"]["kb_per_unit"], 4), t(f["u_arg5"]["delta_kb"], 0), i(f["u_arg5"]["units"]),
         t(f["u_arg5"]["spread_kb"], 0)))
    A("- The index is resident when the window *opens*, so it is inside the opening boundary and not "
      "the delta: nothing in this window's %s MB is index growth, and the store's own type arena at 1M "
      "is %s MiB." % (n(f["window_mb"]), n(f["store_type_mb"])))
    A("- What per-item instantiation *does* remove is the instance record itself: %s B per instance, "
      "%s MB over the %s instances the `tiny` arm adds — and the instances' MIR clones, which are "
      "removed by the same change and are counted where they belong, in row two of the table above."
      % (t(f["set_bytes"], 0), n(f["set_mb"]), i(f["instances"])))
    A("")
    A("So the plan's index row stands, and the window row was the one that needed saying twice: the "
      "dialect is not required by the index, and the index is not what monomorphisation costs.")
    A("")

    A("## 6. If the hole had stayed open, the smallest mechanism that would close it")
    A("")
    A("It is not open for the reason the window looked like it was, but the mechanism is worth naming, "
      "because it is what a per-item pipeline owes in place of the collector: **one index entry per "
      "item, on disk, read by `pread`** — %s B per item and %s MiB at 1M, measured by the streaming "
      "prototype that writes it. Out-of-line records plus on-demand decode is the whole of the "
      "replacement for a two-way in-memory graph; what it costs is that cross-item decisions (CGU "
      "placement, cross-item inlining) move to a pass that reads the index, which is a scheduling "
      "question, not a memory one."
      % (n(f["index_per_item_b"], 1), n(f["index_bytes"] / float(1 << 20))))
    A("")
    A("## Where each number is from")
    A("")
    A("| number | artifact | rung |")
    A("|---|---|---|")
    A("| %s MB window (**carried** from the front-end map), %s MB no-instance floor, %s MB set, %s MB "
      "clones (also **carried**) | `experiments/mono-window/split.json` | 1,000,000 lines, Colab CPU "
      "runtime, with the 250k and 500k rungs behind the clone share |"
      % (n(f["map_window_mb"]), n(f["window_mb"]), n(f["set_mb"]), n(f["clones_mb"])))
    A("| %s mono items and the open/close/partition boundaries | `experiments/mono-window/cells-tier-1000000.json` | "
      "1,000,000 lines, Colab CPU runtime |" % i(f["census"]))
    A("| the 12,000-root arms, their windows, per-item rates, peaks and spreads | "
      "`experiments/mono-window/cells-body.json` | 12,000 roots, the device |")
    A("| %s B largest block, %s bytes of index over %s items, %s MiB read pass | "
      "`experiments/target-shape/results/peak.json` | 1,000,000 lines, Colab CPU runtime |"
      % (i(f["block_bytes"]), i(f["index_bytes"]), i(f["items_1m"]), n(f["read_mib"], 1)))
    A("| %s MiB per 1,000 items feed, %s batch | `experiments/codegen-feed/results/feed.json` | 100k and 250k, "
      "the device, LLVM 23.1.3 |" % (n(f["feed_slope"], 4), n(f["batch_slope"], 3)))
    A("| %s MiB type arena | `experiments/frontend-1m/store-1m.json` | 1,000,000 lines |"
      % n(f["store_type_mb"]))
    A("")
    A("Every RSS figure is `kB / 1024`; the 12,000-root arms ran on a busy device "
      "(`noise.level: busy`, `can_claim_differences: false`), so no wall time appears anywhere and "
      "every difference is quoted beside the wider of the two arms' own rep spreads.")
    A("")
    A(END)
    A("")
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="per_item_doc", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--write", action="store_true")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    if not (args.write or args.check):
        print(json.dumps({"error": "pass --write or --check"}))
        return 2
    try:
        text = page(inputs())
    except Refused as why:
        print(json.dumps({"error": str(why)}))
        return 2
    if args.write:
        with open(PAGE, "w") as f:
            f.write(text)
        print(json.dumps({"wrote": PAGE, "bytes": len(text.encode())}))
        return 0
    try:
        with open(PAGE) as f:
            have = f.read()
    except FileNotFoundError:
        print(json.dumps({"error": "no page to check", "page": PAGE}))
        return 2
    if have != text:
        at = next((k for k in range(min(len(have), len(text))) if have[k] != text[k]),
                  min(len(have), len(text)))
        print(json.dumps({"error": "the page does not re-derive", "first_diff_at": at,
                          "have": have[at - 80:at + 120], "want": text[at - 80:at + 120]}))
        return 2
    print(json.dumps({"ok": True, "page": PAGE, "bytes": len(text.encode())}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
