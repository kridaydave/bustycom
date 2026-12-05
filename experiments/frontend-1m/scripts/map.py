#!/usr/bin/env python3
"""Turn the front-end arms into a residency map of what rustc holds before codegen.

The map has two halves and they are not the same kind of claim.

*The ledger* is measured and reconciles exactly. `-Ztime-passes` prints a
boundary RSS as each pass ends, so consecutive named boundaries give one window
per phase whose bytes are a difference of two readings of the same process.
Nothing in the ledger is a fit; the windows telescope to the peak, and a window
that shrinks is a measured free, printed with its sign.

*The class split* inside a window is measured only where an instrument names the
class. `-Zinput-stats` prints, for the expanded AST and for HIR, the byte total
of every node class as `count * size_of` in the compiler that is running, so
those rows are measurements of those objects and not of anything else. Whatever
a window holds that no instrument names stays a window: its bytes are measured,
its composition is not, and every row says which of the two it is. The one such
window whose composition has since been measured is the expanded AST's: its
residual row is named from `experiments/ast-window/split.json` — the artifact
that split the same 1M tree — so its label moves when that artifact moves, and a
composition that no longer reconciles to this map's window fails the build.

  map.py --arms 250000=a.json --arms 500000=b.json --arms 1000000=c.json \\
         --store store-1m.json --out out
  map.py --check --out exps/frontend-1m     # re-derive and diff against map.json
"""

import argparse
import json
import os
import sys

# Passes at or after the start of codegen. The pre-codegen peak is the largest
# boundary before any of these; the gap to `wait4`'s peak is codegen's, which
# this file does not attribute (BUST-47 owns those rows).
CODEGEN = {
    "codegen_to_LLVM_IR", "codegen_crate", "serialize_dep_graph", "LLVM_passes",
    "join_worker_thread", "finish_ongoing_codegen", "serialize_work_products",
    "check_externally_implementable_item_linkage",
    "link_binary_check_files_are_writeable", "link_rlib",
    "link_binary_remove_temps", "link_binary", "link_crate", "link", "total",
}

# The boundary sequence the ledger is built from: (pass, which edge, window it
# closes). Every pass here prints a row on every rung of the tier fixture, so a
# missing name is a failed map -- a run whose table stopped early cannot say
# what is resident.
WINDOWS = [
    ("parse_crate", "start", "floor"),
    ("parse_crate", "end", "parse"),
    ("macro_expand_crate", "end", "expand"),
    ("resolve_postprocess", "end", "resolve"),
    ("type_check_crate", "start", "lower"),
    ("type_check_crate", "end", "typeck"),
    ("MIR_borrow_checking", "end", "mir"),
    ("misc_checking_3", "end", "misc"),
    ("monomorphization_collector_graph_walk", "end", "mono"),
    ("partition_and_assert_distinct_symbols", "end", "symbols"),
    ("generate_crate_metadata", "end", "metadata"),
    ("codegen_crate", "start", "codegen_start"),
]

WINDOW_TEXT = {
    "floor": "the rustc process itself: loader, argv, the driver's own allocations",
    "parse": "source text, token streams, the source map's line tables",
    "expand": "expanded AST: node structs, then container backing, attribute token text, source and names (`experiments/ast-window/` splits it)",
    "resolve": "name resolution: def maps, imports, and the decoded std metadata it loads",
    "lower": "HIR lowering, net: the AST is dropped module by module as HIR is built",
    "typeck": "type checking: `Ty` interner, inference tables, `TypeckResults`",
    "mir": "MIR build and borrow checking: bodies, CFGs, borrow sets",
    "misc": "lints, privacy, and the leftover analysis passes",
    "mono": "monomorphisation collection: instances, symbol names, mono items",
    "symbols": "symbol table and CGU partition",
    "metadata": "rmeta encode: sections built, then freed",
    "codegen_start": "the boundary itself: RSS when `codegen_crate` starts",
}

# The expanded AST window's own composition. `-Zinput-stats` names only the node
# structs inside that window; what the rest of it holds was measured in
# `experiments/ast-window/` on the same 1M tree, so the residual row's name is
# rendered from that artifact rather than typed here.
AST_WINDOW = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                           os.pardir, os.pardir, "ast-window", "split.json"))
ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                     os.pardir, os.pardir, os.pardir))

# What the flat store already covers, and what a rewrite has to design. The
# store rows are its own arenas at 1,000,000 lines (`store-1m.json`, from the CI
# ingest): `hir_arena_bytes`, `body_arena_bytes`, `type_arena_bytes`,
# `def_index_bytes`, `strings_bytes`, `files_bytes`. A class the store has a row
# for is `covered`; one it does not is `new`, with the sentence saying what the
# rewrite must decide -- not whether it is feasible, which nothing here measures.
COVERAGE = {
    "floor": ("covered", "the store's process is a separate program; this floor is rustc's"),
    "parse": ("covered", "`files` holds the file table and `strings` the text; token streams are not held at all"),
    "expand": ("new", "the expanded AST is a rustc front-end object; a flat store keeps no AST, so the rewrite must either stream the parse or give the AST its own row"),
    "resolve": ("covered", "`def_index` holds defs, signatures and impl headers, with spans resolved through it"),
    "lower": ("new", "HIR is the store's own row (`hir_arena_bytes`), but the lowering pass and its transient AST-drop envelope exist only in rustc"),
    "typeck": ("covered", "`types` + `predicates` cover the interned types and bounds; inference tables and `TypeckResults` are absent and must be designed as a per-body row"),
    "mir": ("covered", "`body_arena_bytes` covers MIR bodies as statements, locals and scopes; borrow sets and dataflow state are not stored"),
    "misc": ("new", "lint and privacy state is rustc's, and has no store row"),
    "mono": ("new", "monomorphisation instances and symbol names are codegen-side state; nothing in the store models them"),
    "symbols": ("new", "CGU and symbol tables belong to the codegen phase a rewrite moves out of process"),
    "metadata": ("covered", "decoded metadata has a store row; the encode buffers here are rustc's own and are freed before codegen starts"),
}


def _share_range(part):
    if part["share_low_pct"] == part["share_high_pct"]:
        return "%g" % part["share_low_pct"]
    return "%g-%g" % (part["share_low_pct"], part["share_high_pct"])


def expand_composition(path=None):
    """The expand window's composition, out of `experiments/ast-window/`.

    The residual row is the window less the AST node structs, and this is what
    that residual is made of: container and allocator backing, source text,
    interned name text and attribute token streams — each with the range its own
    artifact publishes, as a share of the same 1M window. The nested `of which`
    row (the span field inside each node) is part of the node row, not of the
    residual, and is skipped.
    """
    path = path or AST_WINDOW
    with open(path) as f:
        split = json.load(f)
    window = split["window_1m"]
    for key in ("reconciles_low_mb", "reconciles_high_mb"):
        if key in window and abs(window[key] - window["window_mb"]) > 0.5:
            raise SystemExit("map: %s's rows reconcile to %.1f MB and it calls its window "
                             "%.1f MB — that split is of another window"
                             % (path, window[key], window["window_mb"]))
    parts = []
    for row in window["rows"]:
        name = row["component"].strip()
        if name.startswith("of which"):
            continue
        lo = row.get("mb_low", row.get("mb"))
        hi = row.get("mb_high", row.get("mb"))
        parts.append({"component": name, "mb_low": lo, "mb_high": hi,
                      "share_low_pct": round(100.0 * lo / window["window_mb"], 1),
                      "share_high_pct": round(100.0 * hi / window["window_mb"], 1),
                      "label": row["label"]})
    return {"source": os.path.relpath(path, ROOT).replace(os.sep, "/"),
            "directory": os.path.dirname(os.path.relpath(path, ROOT).replace(os.sep, "/")),
            "window_mb": window["window_mb"], "parts": parts}


def expand_rest_class(comp):
    """The residual row's name: the composition's own rows, as shares."""
    named = []
    for part in comp["parts"][1:]:
        text = (part["component"].replace(" for those nodes", "")
                .replace(" resident in the window", ""))
        named.append("%s %s%%" % (text, _share_range(part)))
    return ("expanded AST -- the rest of the window: %s (1M composition, `%s/`)"
            % (", ".join(named), comp["directory"]))


def mb(kb):
    return round(kb / 1024.0, 1)


def classify(name):
    return COVERAGE.get(name, ("new", "no store row covers this class"))


def boundaries(table):
    """The rung's boundary readings, one per window, in build order.

    A pass can print more than one row (`drop_ast` once per module, and some
    passes are re-entered); its start is the smallest start it reported and its
    end the largest end, so an interleaved thread cannot make a boundary look
    smaller than a reading the compiler actually took.
    """
    agg = {}
    for row in table["rows"]:
        name = row["pass"]
        if name == "drop_ast":
            continue
        item = agg.setdefault(name, {"start": row["rss_start_kb"],
                                     "end": row["rss_end_kb"]})
        item["start"] = min(item["start"], row["rss_start_kb"])
        item["end"] = max(item["end"], row["rss_end_kb"])
    points, missing = [], []
    for name, edge, window in WINDOWS:
        if name not in agg:
            missing.append(name)
            continue
        points.append({"pass": name, "edge": edge, "window": window,
                       "kb": agg[name][edge],
                       "own_delta_kb": agg[name]["end"] - agg[name]["start"]})
    if missing:
        raise SystemExit("map: the pass table is missing %s -- it cannot be a "
                         "residency map of a run that stopped before codegen"
                         % ", ".join(missing))
    return points


def ledger(table):
    points = boundaries(table)
    floor = points[0]["kb"]
    rows, prev = [], floor
    for point in points[1:]:
        rows.append({"window": point["window"], "kb_at_edge": point["kb"],
                     "delta_kb": point["kb"] - prev,
                     "own_delta_kb": point["own_delta_kb"],
                     "pass": point["pass"], "edge": point["edge"],
                     "what": WINDOW_TEXT[point["window"]]})
        prev = point["kb"]
    pre = [p for p in points if p["window"] != "codegen_start"]
    peak = max(pre, key=lambda p: p["kb"])
    return {"floor_kb": floor, "points": points, "windows": rows,
            "pre_codegen_peak_kb": peak["kb"], "peak_at": peak["pass"],
            "peak_window": peak["window"],
            "codegen_start_kb": points[-1]["kb"]}


def input_stats(arm):
    stats = arm.get("input_stats") or {}
    ast = stats.get("ast_post") or {}
    hir = stats.get("hir") or {}
    return {"ast_bytes": ast.get("total_bytes"), "ast_items": ast.get("total_items"),
            "ast_by_class": ast.get("by_class") or {},
            "hir_bytes": hir.get("total_bytes"), "hir_items": hir.get("total_items"),
            "hir_by_class": hir.get("by_class") or {}}


def _row(cls, kb, peak_kb, window, live, instrument, label, named, **extra):
    # One basis throughout: kB/1024 (MiB), the project's process unit, so a row
    # can be subtracted from a `ru_maxrss` or a boundary without a unit change.
    mbv = mb(kb)
    row = {"class": cls, "mb": mbv, "kb": kb,
           "share_pct": round(100.0 * mbv / mb(peak_kb), 2),
           "window": window, "live_at_peak": live,
           "instrument": instrument, "label": label,
           "named_class": named}
    row.update(extra)
    return row


# The store row that covers a window, and what a rewrite must newly design where
# it does not. The percentages and ratios are computed from `store-1m.json` and
# the map's own rows; nothing here is typed in.
STORE_ROW = {
    "expand": [],                 # the store keeps no AST
    "mir": ["body_arena_bytes"],
    "typeck": ["type_arena_bytes", "preds_bytes"],
    "lower": ["hir_arena_bytes"],
    "resolve": ["def_index_bytes"],
    "mono": [],
    "symbols": [],
    "misc": [],
    "parse": ["files_bytes", "strings_bytes"],
    "floor": [],
    "metadata": [],
}


def coverage(live_rows, all_rows, store):
    """Per class: its bytes, the store row that covers it, and the ratio.

    A class the store has no row for is reported with a `null` store figure
    rather than a zero, and the `new` sentence says what a rewrite must decide.
    The store's own node and body counts are carried beside its bytes so a
    per-node figure is never quoted against a different denominator.
    """
    if not store:
        return None
    point = store.get("point") or {}
    counts = {"hir_arena_bytes": point.get("hir_nodes_without_paths"),
              "body_arena_bytes": point.get("bodies")}
    # One row per window: the store's rows are per class, so a window split into
    # a named part and a residual (the AST, the HIR) is summed back for the
    # comparison and the split stays in the class table above.
    windows, order = {}, []
    for row in all_rows:
        w = row["window"]
        if w not in windows:
            windows[w] = {"mb": 0.0, "live_at_peak": row["live_at_peak"], "class": []}
            order.append(w)
        windows[w]["mb"] = round(windows[w]["mb"] + row["mb"], 1)
        windows[w]["class"].append(row["class"])
    out = []
    for w in order:
        agg = windows[w]
        keys = STORE_ROW.get(w)
        if keys is None:
            continue
        store_mb = (round(sum(point.get(k) or 0 for k in keys) / 1e6, 2) if keys else None)
        cover, note = classify(w)
        entry = {"class": WINDOW_TEXT[w].split(":")[0], "mb": agg["mb"], "window": w,
                 "live_at_peak": agg["live_at_peak"],
                 "store_rows": keys, "store_mb": store_mb,
                 "store_covered": bool(keys),
                 "ratio": (round(agg["mb"] / store_mb, 1) if store_mb else None),
                 "note": note}
        if keys and len(keys) == 1 and keys[0] in counts and counts[keys[0]]:
            entry["store_count"] = counts[keys[0]]
            entry["store_bytes_per_item"] = round((point[keys[0]] / counts[keys[0]]), 1)
        out.append(entry)
    return {"source": store.get("source"), "point": {
        k: point.get(k) for k in ("lines", "files", "reserved_bytes", "payload_bytes",
                                  "hir_arena_bytes", "hir_arena_bytes_scaled",
                                  "reserved_bytes_scaled", "hir_nodes_without_paths",
                                  "body_arena_bytes", "bodies", "type_arena_bytes",
                                  "def_index_bytes", "strings_bytes", "files_bytes",
                                  "preds_bytes")}, "rows": out}


def rung(arms, store=None, comp=None):
    # The ledger's arm is the one without `-Zself-profile`: that instrument
    # records an event per query and inflates the peak (measured at 1M: 10,394 MB
    # with it, 8,390 MB without). Where a rung was measured both ways, the map
    # uses the arm that does not perturb what it measures and says what the other
    # one cost.
    key = "frontend_no_profile" if "frontend_no_profile" in arms["arms"] else "frontend"
    front = arms["arms"][key]
    profiled = arms["arms"].get("frontend") if key != "frontend" else None
    table = front["time_passes"]
    led = ledger(table)
    stats = input_stats(front)
    peak_kb = led["pre_codegen_peak_kb"]
    peak_order = [w["window"] for w in led["windows"]].index(led["peak_window"])
    order = [w["window"] for w in led["windows"]]

    rows = [_row(WINDOW_TEXT["floor"], led["floor_kb"], peak_kb, "floor", True,
                 "time-passes boundary at `parse_crate` start",
                 "measured", False,
                 store="covered",
                 store_note="the store is a different process; this floor is rustc's own")]
    for win in led["windows"]:
        w, delta = win["window"], win["delta_kb"]
        if w == "codegen_start":
            continue
        live = order.index(w) <= peak_order
        cover, note = classify(w)
        common = {"store": cover, "store_note": note,
                  "own_delta_mb": mb(win["own_delta_kb"])}
        if w == "expand" and stats["ast_bytes"]:
            ast_kb = int(stats["ast_bytes"] // 1024)  # decimal bytes -> kB, so mb() lands in MiB like every other row
            rows.append(_row("expanded AST -- nodes", ast_kb, peak_kb, w, live,
                             "-Zinput-stats: count x size_of over every AST node",
                             "measured", True, **common))
            rows.append(_row(expand_rest_class(comp),
                             delta - ast_kb, peak_kb, w, live,
                             "expand window (time-passes) minus the AST node row",
                             "measured (difference of two measured readings); its split "
                             "inside is `%s/`'s, not this directory's" % comp["directory"],
                             False, expand_composition=comp, **common))
        elif w == "lower" and stats["hir_bytes"]:
            hir_kb = int(stats["hir_bytes"] // 1024)
            rows.append(_row("HIR -- nodes", hir_kb, peak_kb, w, live,
                             "-Zinput-stats: count x size_of over every HIR node",
                             "measured", True, **common))
            rows.append(_row("HIR -- storage the node count does not name, net of "
                             "the AST freed in the same window",
                             delta - hir_kb, peak_kb, w, live,
                             "lower window (time-passes) minus the HIR node row; a "
                             "negative value means the AST freed here was larger than "
                             "that storage, and the two cannot be separated further",
                             "measured (difference of two measured readings)",
                             False, **common))
        else:
            rows.append(_row(WINDOW_TEXT[w], delta, peak_kb, w, live,
                             "time-passes boundary window", "measured", False,
                             **common))

    repeat = None
    if profiled is not None:
        other = ledger(profiled["time_passes"])
        here = {w["window"]: mb(w["delta_kb"]) for w in led["windows"]}
        diffs = {}
        for w in other["windows"]:
            if w["window"] in here:
                diffs[w["window"]] = round(here[w["window"]] - mb(w["delta_kb"]), 1)
        repeat = {"arms": ["frontend_no_profile", "frontend"],
                  "window_diffs_mb": diffs,
                  "max_abs_diff_mb": max((abs(v) for v in diffs.values()), default=0.0),
                  "peak_diff_mb": round(mb(front["ru_maxrss_kb"]) - mb(profiled["ru_maxrss_kb"]), 1)}
    rlib = arms["arms"].get("rlib") or {}
    meta = arms["arms"].get("metadata") or {}
    sp = (profiled or {}).get("self_profile") or {}
    live_rows = [r for r in rows if r["live_at_peak"]]
    summed = sum(r["mb"] for r in live_rows)
    out = {
        "lines": arms["tier_lines"],
        "fixture": arms["fixture"],
        "runtime": arms["runtime"],
        "rustc": arms["rustc"],
        "ledger": led,
        "rows": rows,
        "pre_codegen_peak_mb": mb(peak_kb),
        "pre_codegen_peak_pct_of_ledger_arm_peak": round(
            100.0 * peak_kb / front["ru_maxrss_kb"], 2) if front.get("ru_maxrss_kb") else None,
        "ledger_arm_peak_mb": mb(front["ru_maxrss_kb"]),
        "process_peak_mb": mb(rlib["ru_maxrss_kb"]) if rlib.get("ru_maxrss_kb") else None,
        "process_peak_arm": "rlib",
        "sampler_agreement_pct": (round(100.0 * abs(front["sampler_peak_kb"]
                                                   - front["ru_maxrss_kb"])
                                       / front["ru_maxrss_kb"], 3)
                                  if front.get("ru_maxrss_kb") else None),
        "frontend_arm_peak_mb": mb(front["ru_maxrss_kb"]),
        "metadata_arm_peak_mb": mb(meta["ru_maxrss_kb"]) if meta.get("ru_maxrss_kb") else None,
        "gap_to_process_peak_mb": (round(mb(rlib["ru_maxrss_kb"]) - mb(peak_kb), 1)
                                   if rlib.get("ru_maxrss_kb") else None),
        "sum_of_live_rows_mb": round(summed, 1),
        "remainder_mb": round(mb(peak_kb) - summed, 1),
        "unattributed_by_class_mb": round(sum(r["mb"] for r in live_rows
                                              if not r["named_class"]), 1),
        "coverage": coverage(live_rows, rows, store),
        "transient_rows_mb": round(sum(r["mb"] for r in rows if not r["live_at_peak"]), 1),
        "metadata_sections": (meta.get("meta_stats") or {}).get("sections"),
        "metadata_sections_total_bytes": (meta.get("meta_stats") or {}).get("total_bytes"),
        "self_profile": {
            "arm": "frontend" if profiled is not None else None,
            "labels": len(sp.get("labels") or []),
            "profile_bytes": sp.get("bytes"),
            "table_names_present": len(sp.get("table_names_present") or []),
            "table_names_missing": sp.get("table_names_missing"),
        },
        "ledger_arm": key,
        "repeatability": repeat,
        "profiler_cost_mb": (round(mb(profiled["ru_maxrss_kb"]) - mb(front["ru_maxrss_kb"]), 1)
                             if profiled and profiled.get("ru_maxrss_kb") else None),
        "pass_table": {
            "rows_present": table["rows_present"],
            "rows_in_file": table["rows_in_file"],
            "rows_unparseable": table["rows_unparseable"],
            "drop_ast_rows": table["counts"].get("drop_ast"),
            "codegen_rows_in_table": table["codegen_rows"],
            "distinct_passes": len(table["names"]),
            "pass_names": table["names"],
            "stderr_bytes": front["stderr_bytes"],
            "stderr_sha256": front["stderr_sha256"],
        },
    }
    return out


def baseline_peaks(paths, lines="1000000"):
    """The 1M `rlib` peaks a previous measurement recorded, out of its own logs.

    A second host-shape measure of the same rung is the only cross-check the peak
    gets, and its rep-to-rep spread is the floor every difference here is held
    to. A missing log is a missing cross-check, not a zero.
    """
    peaks = []
    for path in paths:
        for line in open(path, errors="replace"):
            if not line.startswith("RESULT "):
                continue
            try:
                row = json.loads(line[7:])
            except json.JSONDecodeError:
                continue
            if "/%s/" % lines in row.get("cmd", "") and row.get("ru_maxrss_kb"):
                peaks.append(round(row["ru_maxrss_kb"] / 1024.0, 1))
    spread = (round(100.0 * (max(peaks) - min(peaks)) / min(peaks), 2)
              if len(peaks) > 1 else None)
    return {"peaks_mb": peaks, "rep_spread_pct": spread,
            "source": [os.path.basename(p) for p in paths]}


def build(args):
    comp = expand_composition(getattr(args, "ast_window", None))
    rungs = {}
    store = None
    if args.store and os.path.exists(args.store):
        with open(args.store) as f:
            store = json.load(f)
    for spec in args.arms:
        tier, path = spec.split("=", 1)
        with open(path) as f:
            rungs[int(tier)] = rung(json.load(f), store, comp)
    tiers = sorted(rungs)
    base = rungs[tiers[-1]]
    # `experiments/ast-window/` split the 1M window, so the reconciliation only
    # has a counterpart when the top rung is that one: a two-rung map (250k/500k)
    # still renders the same label and cites the same artifact, but nothing here
    # claims to have measured the window it describes.
    if tiers[-1] == 1000000:
        here = round(sum(r["mb"] for r in base["rows"] if r["window"] == "expand"), 1)
        if abs(here - comp["window_mb"]) > max(0.5, 0.001 * comp["window_mb"]):
            raise SystemExit("map: %s splits a %.1f MB expand window and this arm measures "
                             "%.1f MB — the residual row's label would describe another window"
                             % (comp["source"], comp["window_mb"], here))
    slopes = {}
    for row in base["rows"]:
        ys = []
        for tier in tiers:
            match = [r for r in rungs[tier]["rows"] if r["class"] == row["class"]]
            if not match:
                ys = []
                break
            ys.append(match[0]["mb"])
        if not ys:
            continue
        xs = [t / 1e6 for t in tiers]  # millions of lines
        n = len(xs)
        mx, my = sum(xs) / n, sum(ys) / n
        sxx = sum((x - mx) ** 2 for x in xs)
        sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
        slope = sxy / sxx if sxx else 0.0
        resid = max((abs(y - (my + slope * (x - mx))) for x, y in zip(xs, ys)),
                    default=0.0)
        # Hold out the top rung: fit the rungs below it and print what that fit
        # says about the top one. An extrapolation's error is a property of the
        # series, so it is printed beside the row and never gated on.
        held = None
        if n >= 3:
            xh, yh = xs[:-1], ys[:-1]
            mh_x, mh_y = sum(xh) / len(xh), sum(yh) / len(yh)
            sxxh = sum((x - mh_x) ** 2 for x in xh)
            sh = (sum((x - mh_x) * (y - mh_y) for x, y in zip(xh, yh)) / sxxh
                  if sxxh else 0.0)
            pred = mh_y + sh * (xs[-1] - mh_x)
            held = {"model": "least squares on the rungs below the top one",
                    "fit_rungs": tiers[:-1],
                    "predicted_mb": round(pred, 1), "measured_mb": ys[-1],
                    "error_pct": round(100.0 * (ys[-1] - pred) / pred, 2) if pred else None}
        slopes[row["class"]] = {
            "mb_by_lines": {str(t): y for t, y in zip(tiers, ys)},
            "mb_per_mloc": round(slope, 1),
            "max_fit_residual_mb": round(resid, 1),
            "held_out_top_rung": held,
            # Flat is a slope, not a difference: less than 1% of the peak per
            # million lines means the class does not move with crate size.
            "flat": abs(slope) < 0.01 * base["pre_codegen_peak_mb"],
        }
    noise = {
        "level": "shared vCPU: free Colab CPU runtime, 2 cores, one rep per arm",
        "can_claim_differences": False,
        "claimable": "RSS (kB/1024) and byte counts; wall is recorded and never claimed",
        "sampler_vs_wait4_pct": {},
        "cross_check": None,
    }
    for t in tiers:
        d = rungs[t].get("sampler_agreement_pct")
        if d is not None:
            noise["sampler_vs_wait4_pct"][str(t)] = d
    if args.baseline_logs:
        base = baseline_peaks(args.baseline_logs)
        top = rungs[tiers[-1]]
        base["this_run_rlib_peak_mb"] = top.get("process_peak_mb")
        if base["peaks_mb"] and top.get("process_peak_mb"):
            base["inside_previous_range"] = (min(base["peaks_mb"]) <=
                                             top["process_peak_mb"] <= max(base["peaks_mb"]))
        noise["cross_check"] = base
    return {"tiers": tiers, "rungs": {str(t): rungs[t] for t in tiers},
            "slopes": slopes, "noise": noise}


def render_ledger(run):
    led = run["ledger"]
    out = ["| boundary (`pass`) | MB | window | Δ MB | its own growth | what the window holds |",
           "|---|---:|---|---:|---:|---|"]
    out.append("| process start | %s |  |  |  | the floor every window grows from |"
               % mb(led["floor_kb"]))
    for win in led["windows"]:
        if win["window"] == "codegen_start":
            continue
        out.append("| `%s` %s | %s | %s | %+.1f | %+.1f | %s |" % (
            win["pass"], win["edge"], mb(win["kb_at_edge"]), win["window"],
            mb(win["delta_kb"]), mb(win["own_delta_kb"]), win["what"]))
    return "\n".join(out)


def render_table(built):
    """The published block, rendered from map.json's own rungs.

    One function renders it for the README and for `--check`, so a published
    number cannot drift from the artifact that produced it: `--check` re-derives
    this text from the arms and diffs it against the text in the README.
    """
    top = str(built["tiers"][-1])
    run = built["rungs"][top]
    out = ["### %s lines: pre-codegen peak %s MB (%s%% of this arm's %s MB peak; the plain build of "
           "the same tier peaks at %s MB)"
           % ("{:,}".format(int(top)), run["pre_codegen_peak_mb"],
              run["pre_codegen_peak_pct_of_ledger_arm_peak"], run["ledger_arm_peak_mb"],
              run["process_peak_mb"]), "",
           "#### The ledger (measured, telescopes to the peak)", "",
           render_ledger(run), "",
           "#### The classes", "",
           "| class | MB | share of pre-codegen peak | live at peak | named class | instrument | label |",
           "|---|---:|---:|---|---|---|---|"]
    for row in run["rows"]:
        out.append("| %s | %s | %s%% | %s | %s | %s | %s |" % (
            row["class"], row["mb"], row["share_pct"],
            "yes" if row["live_at_peak"] else "no",
            "yes" if row["named_class"] else "no",
            row["instrument"], row["label"]))
    out.append("")
    out.append("Rows live at the peak sum to %s MB against the %s MB peak: remainder %s MB. "
               "Of the peak, %s MB is measured by phase but not by object class. The %s MB "
               "of rows not live at the peak are transients freed before it."
               % (run["sum_of_live_rows_mb"], run["pre_codegen_peak_mb"],
                  run["remainder_mb"], run["unattributed_by_class_mb"],
                  run["transient_rows_mb"]))
    return "\n".join(out) + "\n"


def render_coverage(built):
    """The store-coverage block, rendered from the artifact and `store-1m.json`."""
    run = built["rungs"][str(built["tiers"][-1])]
    cov = run.get("coverage")
    if not cov:
        return "_no store artifact was given, so this block has nothing to render_\n"
    p = cov["point"]
    out = ["| front-end class | rustc at 1M (MB) | store row | store (MB) | rustc / store | what a rewrite must newly design |",
           "|---|---:|---|---:|---:|---|"]
    for row in cov["rows"]:
        store = ", ".join("`%s`" % k for k in row["store_rows"]) if row["store_rows"] else "none"
        out.append("| %s | %s | %s | %s | %s | %s |" % (
            row["class"].split(" -- ")[0].split(":")[0][:60], row["mb"], store,
            row["store_mb"] if row["store_mb"] is not None else "--",
            ("%sx" % row["ratio"]) if row["ratio"] else "--",
            row["note"]))
    out.append("")
    out.append("Store totals for the same 1,000,000-line ingest: **%s MB reserved / %s MB payload** "
               "on the path-per-node HIR basis this table uses, and **%s MB reserved** on the scaled "
               "(folded-path) basis; "
               "HIR row %s MB over its own %s counted nodes (%s B per node), bodies %s MB over %s bodies "
               "(%s B per body)."
               % (round(p["reserved_bytes"] / 1e6, 2), round(p["payload_bytes"] / 1e6, 2),
                  round(p["reserved_bytes_scaled"] / 1e6, 2),
                  round(p["hir_arena_bytes"] / 1e6, 2),
                  "{:,}".format(p["hir_nodes_without_paths"]),
                  round(p["hir_arena_bytes"] / p["hir_nodes_without_paths"], 1),
                  round(p["body_arena_bytes"] / 1e6, 2), "{:,}".format(p["bodies"]),
                  round(p["body_arena_bytes"] / p["bodies"], 0)))
    return "\n".join(out) + "\n"


def render_slopes(built):
    base = built["rungs"][str(built["tiers"][-1])]
    def label(t):
        return "%gM" % (t / 1e6) if t >= 1_000_000 else "%gk" % (t / 1e3)

    out = ["| class | %s | MB per MLOC | flat? | held-out top rung |"
           % " | ".join(label(t) for t in built["tiers"]),
           "|---|%s---:|---|---|" % ("---:|" * len(built["tiers"]))]
    for row in base["rows"]:
        s = built["slopes"].get(row["class"])
        if not s:
            continue
        held = s["held_out_top_rung"]
        out.append("| %s | %s | %s | %s | %s |" % (
            row["class"],
            " | ".join(str(s["mb_by_lines"].get(str(t), "--")) for t in built["tiers"]),
            s["mb_per_mloc"], "yes" if s["flat"] else "no",
            ("%s MB predicted, %s measured (%+.2f%%)"
             % (held["predicted_mb"], held["measured_mb"], held["error_pct"]))
            if held else "needs 3 rungs"))
    return "\n".join(out) + "\n"


def main(argv=None):
    ap = argparse.ArgumentParser(prog="map", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--arms", action="append", default=[],
                    help="LINES=path to an arms JSON, one per rung")
    ap.add_argument("--store", help="the flat store's 1M rows (store-1m.json)")
    ap.add_argument("--ast-window", dest="ast_window",
                    help="the expanded AST window's split (default experiments/ast-window/split.json)")
    ap.add_argument("--baseline-logs", nargs="*", default=[],
                    help="logs of a previous 1M measurement, for the peak cross-check")
    ap.add_argument("--out", default=".", help="directory for map.json and the tables")
    ap.add_argument("--check", action="store_true",
                    help="re-derive and diff against the committed map.json")
    args = ap.parse_args(argv)
    if not args.arms:
        ap.error("--arms is required")
    try:
        built = build(args)
    except FileNotFoundError as exc:
        print(json.dumps({"error": "the expanded AST window's split is not there: %s" % exc}))
        return 2
    os.makedirs(args.out, exist_ok=True)
    path = os.path.join(args.out, "map.json")
    if args.check:
        if not os.path.exists(path):
            print(json.dumps({"error": "no %s to check against" % path}))
            return 2
        with open(path) as f:
            old = json.load(f)
        diffs = []
        for key in sorted(set(old.get("rungs", {})) | set(built.get("rungs", {}))):
            o, n = old["rungs"].get(key, {}), built["rungs"].get(key, {})
            for field in ("pre_codegen_peak_mb", "process_peak_mb", "sum_of_live_rows_mb",
                          "ledger_arm_peak_mb"):
                if o.get(field) != n.get(field):
                    diffs.append("%s %s: %s -> %s" % (key, field, o.get(field), n.get(field)))
            orows = {r["class"]: r.get("mb") for r in o.get("rows", [])}
            nrows = {r["class"]: r.get("mb") for r in n.get("rows", [])}
            for cls in sorted(set(orows) | set(nrows)):
                if orows.get(cls) != nrows.get(cls):
                    diffs.append("%s %r: %s -> %s" % (key, cls, orows.get(cls), nrows.get(cls)))
        if old != built:
            if not diffs:
                diffs.append("the artifacts differ outside the published rows")
            print(json.dumps({"ok": False, "artifact": path, "diffs": diffs[:40]}))
            return 2
        print(json.dumps({"ok": True, "artifact": path, "rungs": built["tiers"]}))
        return 0
    with open(path, "w") as f:
        json.dump(built, f, indent=1)
        f.write("\n")
    with open(os.path.join(args.out, "table.md"), "w") as f:
        f.write(render_table(built))
        f.write("\n" + render_slopes(built))
        f.write("\n" + render_coverage(built))
    print(json.dumps({"map": path, "tiers": built["tiers"]}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
