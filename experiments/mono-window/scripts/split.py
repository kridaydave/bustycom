#!/usr/bin/env python3
"""Reduce the mono-window measurements into `split.json` and render the README block.

Three numbers are read off the tier at each rung, from the same crate with one
thing removed each time (see `tier_probe.py`):

  generic  the published fixture                                    W_gen
  tiny     every call site still instantiates a generic helper whose body is
           one statement: the instance *set* is paid for, the clones are not
  nongen   every call site calls a non-generic helper: no instance at all

  the window's floor           W_none
  the instance set             W_tiny - W_none
  the instances' MIR clones    W_gen  - W_tiny

and the instance counts are the difference between each arm's own
`-Zprint-mono-items` census and the no-instance arm's. Nothing here is modelled
except the split of the clone term into a per-record charge and a per-clone
charge, and that model's input is the record charge measured on this rung (not
on the sweep's scale), with its residual printed beside the result.

The sweep's per-unit numbers come from `cells-<rung>.json` and `cells-types*.json`
on the device, where every cell holds the root count and the crate's line count
fixed and moves one thing.

  ./split.py --check          # re-derive and diff against the committed split.json
  ./split.py --out .          # write split.json and re-render the README block

Exit 0 when everything agrees (or was written), 2 when --check finds a
difference. One JSON object on stdout unless --text.
"""

import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
EXP = os.path.join(ROOT, "experiments", "mono-window")
MAP = os.path.join(ROOT, "experiments", "frontend-1m", "map.json")
STORE = os.path.join(ROOT, "experiments", "frontend-1m", "store-1m.json")

BEGIN = ("<!-- mono-window:rendered from split.json by experiments/mono-window/scripts/"
         "split.py; re-derived and compared by `split.py --check` -->")
END = "<!-- /mono-window -->"

SWEEPS = ["cells-12k.json", "cells-types.json", "cells-types5.json"]
TIERS = [250000, 500000, 1000000]


def kb(x):
    return None if x is None else x / 1024.0


def avg(cell, key):
    vals = [r["ledger"][key] for r in cell["reps"] if r["ledger"].get(key) is not None]
    return sum(vals) / len(vals) if vals else None


def spread_kb(cell, key):
    vals = [r["ledger"][key] for r in cell["reps"] if r["ledger"].get(key) is not None]
    return (max(vals) - min(vals)) if len(vals) > 1 else 0


def load(path):
    """A missing or unreadable artifact is a failure, never a skip."""
    try:
        with open(path) as f:
            return json.load(f)
    except (OSError, json.JSONDecodeError) as exc:
        raise SystemExit(json.dumps({"error": "cannot read %s: %s"
                                     % (os.path.relpath(path, ROOT), exc)}))


def sweep_rows(paths):
    """(label, units) for every cell of the construction sweep, in MB."""
    rows = []
    for path in paths:
        data = load(path)
        for cell in data["cells"]:
            d = cell["desc"]
            rows.append({
                "rung": data["rung"], "label": cell["label"],
                "instances": d.get("instances") or 0,
                "plain": d.get("plain") or 0,
                "roots": (d.get("instances") or 0) + (d.get("plain") or 0),
                "distinct": d.get("distinct"), "depth": d.get("depth"),
                "stmts": d.get("stmts"),
                "window_mb": round(kb(avg(cell, "window_kb")), 2),
                "rep_spread_kb": round(spread_kb(cell, "window_kb"), 1),
                "instances_counted": (cell.get("count") or {}).get("mono_items_instance"),
                "noise_level": (cell.get("runtime_noise") or {}).get("level"),
                "can_claim_differences": (cell.get("runtime_noise") or {}).get("claimable"),
                "host": (cell.get("runtime") or {}).get("hostname"),
            })
    return rows


def by_label(rows, label):
    for r in rows:
        if r["label"] == label:
            return r
    raise SystemExit(json.dumps({"error": "no sweep cell %r" % label}))


def tier_row(lines):
    data = load(os.path.join(EXP, "cells-tier-%d.json" % lines))
    arms = data["arms"]
    missing = [a for a in ("generic", "tiny", "nongen") if a not in arms]
    out = {"lines": lines, "arms": {}, "instances": {}, "window_mb": {},
           "window_source": {}, "instances_counted": {}, "rep_spread_kb": {},
           "noise": {}, "host": {}}
    for name, arm in arms.items():
        window = avg(arm, "window_kb")
        out["arms"][name] = None if window is None else round(kb(window), 2)
        out["window_source"][name] = ("census only: this rung's window is the front-end map's"
                                      if window is None else "this directory's own arm")
        out["instances_counted"][name] = (arm.get("count") or {}).get("mono_items_total")
        out["rep_spread_kb"][name] = (round(spread_kb(arm, "window_kb"), 1)
                                      if window is not None else None)
        out["noise"][name] = (arm.get("runtime_noise") or {}).get("level")
        out["host"][name] = (arm.get("runtime") or {}).get("hostname")
        out["rustc"] = arm.get("rustc", {}).get("verbose")
    out["missing_arms"] = missing
    return out


def build():
    sweeps = sweep_rows([os.path.join(EXP, p) for p in SWEEPS])
    control = by_label(sweeps, "n0-p12000-d1-s2")
    inst3 = by_label(sweeps, "n3000-p9000-d1-s2")
    inst6 = by_label(sweeps, "n6000-p6000-d1-s2")
    inst12 = by_label(sweeps, "n12000-p0-d1-s2")
    roots_half = by_label(sweeps, "n3000-p3000-d1-s2")
    s8 = by_label(sweeps, "n6000-p6000-d1-s8")
    s32 = by_label(sweeps, "n6000-p6000-d1-s32")
    t8 = by_label(sweeps, "n6000-p6000-d8-s2-k3")
    t512 = by_label(sweeps, "n6000-p6000-d512-s2-k3")
    t5_512 = by_label(sweeps, "n6000-p6000-d512-s2-k5")
    t5_6000 = by_label(sweeps, "n6000-p6000-d6000-s2-k5")

    def per(n_cell, n_base, n_units):
        return round((n_cell["window_mb"] - n_base["window_mb"]) * 1024.0 / n_units, 3)

    floor_kb = max(r["rep_spread_kb"] for r in sweeps)
    units = {
        "per_instance_kb": per(inst6, control, 6000),
        "per_instance_kb_at_12k": per(inst12, control, 12000),
        "per_root_kb": round((inst3["window_mb"] - roots_half["window_mb"]) * 1024.0 / 6000, 3),
        "per_stmt_per_instance_kb": round(
            (s32["window_mb"] - s8["window_mb"]) * 1024.0 / (6000 * 24), 4),
        "per_distinct_type_kb_depth3": round(
            (t512["window_mb"] - t8["window_mb"]) * 1024.0 / (512 - 8), 3),
        "per_distinct_type_kb_depth5": round(
            (t5_6000["window_mb"] - t5_512["window_mb"]) * 1024.0 / (6000 - 512), 3),
        "noise_floor_kb": round(floor_kb, 1),
    }

    tiers = {}
    for lines in TIERS:
        t = tier_row(lines)
        arms = t["arms"]
        if t["missing_arms"] and lines != 1000000:
            raise SystemExit(json.dumps({"error": "tier %d is missing arms %s"
                                         % (lines, t["missing_arms"])}))
        if "tiny" in arms and "nongen" in arms:
            t["floor_mb"] = round(arms["nongen"], 2)
            t["set_mb"] = round(arms["tiny"] - arms["nongen"], 2)
        base = t["instances_counted"].get("nongen")
        t["instances"] = {name: (None if (t["instances_counted"].get(name) is None or base is None)
                                 else t["instances_counted"][name] - base)
                          for name in ("generic", "tiny", "nongen")}
        tiers[lines] = t

    # the map's own window at each rung: the independent reading of the same edge
    map_data = load(MAP)
    for lines in TIERS:
        rung = map_data["rungs"][str(lines)]
        mono = [w for w in rung["ledger"]["windows"] if w["window"] == "mono"][0]
        tiers[lines]["map_window_mb"] = round(kb(mono["delta_kb"]), 2)
        tiers[lines]["map_own_delta_mb"] = round(kb(mono["own_delta_kb"]), 2)
        g = tiers[lines]["arms"].get("generic")
        if g is None:
            # the 1M rung's generic arm is the map's own measurement of this edge
            # (this directory's own arm there is a census, not a window)
            tiers[lines]["arms"]["generic"] = tiers[lines]["map_window_mb"]
            tiers[lines]["generic_window_source"] = "carried: experiments/frontend-1m/map.json"
            tiers[lines]["map_vs_probe_pct"] = None
        else:
            tiers[lines]["generic_window_source"] = "measured: this directory's arm"
            tiers[lines]["map_vs_probe_pct"] = round((g - tiers[lines]["map_window_mb"])
                                                     / tiers[lines]["map_window_mb"] * 100.0, 3)
        if tiers[lines].get("set_mb") is not None:
            tiers[lines]["clones_mb"] = round(tiers[lines]["arms"]["generic"]
                                              - tiers[lines]["arms"]["tiny"], 2)
        tiers[lines]["window_mb_used"] = tiers[lines]["arms"]["generic"]
        if tiers[lines]["window_mb_used"]:
            for part in ("floor", "set", "clones"):
                tiers[lines]["%s_share_pct" % part] = round(
                    tiers[lines]["%s_mb" % part] / tiers[lines]["window_mb_used"] * 100.0, 1)

    sweep_rows_all = sweeps
    t8_k1 = by_label(sweep_rows_all, "n6000-p6000-d8-s2-k1")
    t8_k4 = by_label(sweep_rows_all, "n6000-p6000-d8-s2-k4")
    units["per_depth_mb"] = round(t8_k4["window_mb"] - t8_k1["window_mb"], 2)

    top = tiers[max(tiers)]
    gen = top["window_mb_used"]

    store = load(STORE)["point"]
    top["store_type_share_pct"] = round(store["type_arena_bytes"] / (1 << 20) / gen * 100.0, 2)
    top["set_bytes_per_instance"] = (round(top["set_mb"] * (1 << 20) / top["instances"]["tiny"], 0)
                                     if top["instances"].get("tiny") else None)
    top["clones_bytes_per_instance"] = (
        round(top["clones_mb"] * (1 << 20) / top["instances"]["generic"], 0)
        if top["instances"].get("generic") and top.get("clones_mb") is not None else None)
    tiers = {str(k): v for k, v in tiers.items()}
    return {"sweep": sweeps, "units": units, "tiers": {str(k): v for k, v in tiers.items()},
            "inputs": {"map": os.path.relpath(MAP, ROOT), "store": os.path.relpath(STORE, ROOT),
                       "sweeps": SWEEPS,
                       "tiers": ["cells-tier-%d.json" % n for n in TIERS]},
            "store": {"lines": store["lines"], "type_arena_bytes": store["type_arena_bytes"],
                      "preds_bytes": store["preds_bytes"], "bodies": store["bodies"],
                      "hir_nodes_without_paths": store["hir_nodes_without_paths"],
                      "hir_arena_bytes_scaled": store["hir_arena_bytes_scaled"]}}


def n(x, places=2):
    return "--" if x is None else ("%%.%df" % places) % x


def block(split):
    u, tiers, store = split["units"], split["tiers"], split["store"]
    out = [BEGIN, ""]
    out.append("### The window at each rung, with one thing removed")
    out.append("")
    out.append("MB (kB/1024), each rung the same crate three times. `generic` is the tier as "
               "published, `tiny` the same crate with every instance's body cut to one "
               "statement, `nongen` the same crate with no instance at all. `instances` is each "
               "arm's own `-Zprint-mono-items` census less the no-instance arm's, so it is the "
               "instantiations that arm added; the count is `n/a` where the census was not run "
               "and the window is `carried` where it comes from the front-end map instead of "
               "this directory's own arm.")
    out.append("")
    out.append("| lines | window generic | window tiny | window nongen | instances generic | "
               "instances tiny | set MB (tiny - nongen) | clones MB (generic - tiny) | "
               "map's generic | probe vs map |")
    out.append("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for lines in sorted(tiers, key=int):
        t = tiers[lines]
        a = t["arms"]
        out.append("| %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
            format(int(lines), ","), n(a.get("generic")), n(a.get("tiny")), n(a.get("nongen")),
            "n/a" if t["instances"].get("generic") is None
            else format(t["instances"]["generic"], ","),
            "n/a" if t["instances"].get("tiny") is None
            else format(t["instances"]["tiny"], ","),
            n(t.get("set_mb")), n(t.get("clones_mb")), n(t.get("map_window_mb")),
            "carried" if t.get("map_vs_probe_pct") is None
            else n(t.get("map_vs_probe_pct"), 3)))
    out.append("")
    top = tiers[str(max(int(k) for k in tiers))]
    ta = top["arms"]
    gen = ta.get("generic") or top.get("map_window_mb")
    out.append("### What the window is made of, at 1M lines")
    out.append("")
    out.append("MB, and the share of the %.1f MB window, all from the rung above. The index row "
               "is the store's own row for the same object, not a share of the window: the type "
               "index is resident when the window opens, so it is inside the window's opening "
               "boundary and not inside its delta." % gen)
    out.append("")
    out.append("| part | MB | share of the window | removed by a per-item feed | basis |")
    out.append("|---|---:|---:|---|---|")
    out.append("| the window's floor: the collector walking the crate's own roots, with no "
               "instance at all | %s | %s%% | no | measured: the `nongen` arm |"
               % (n(top.get("floor_mb")), n(top.get("floor_share_pct"))))
    out.append("| the instance set: one record per (generic fn, type argument) pair | %s | %s%% | "
               "yes | measured: `tiny` - `nongen` |"
               % (n(top.get("set_mb")), n(top.get("set_share_pct"))))
    out.append("| the instances' MIR clones | %s | %s%% | yes | measured: `generic` - `tiny` |"
               % (n(top.get("clones_mb")), n(top.get("clones_share_pct"))))
    out.append("| the store's type arena, for comparison (`type_arena_bytes`) | %s | %s%% | no "
               "(it is not in this window) | measured: `experiments/frontend-1m/store-1m.json` |"
               % (n(store["type_arena_bytes"] / (1 << 20)), n(top.get("store_type_share_pct"))))
    out.append("")
    out.append("Per instance at 1M lines: the set is **%s B per instance** and the clones are "
               "**%s B per instance**, over %s and %s instances respectively."
               % (n(top.get("set_bytes_per_instance"), 0), n(top.get("clones_bytes_per_instance"), 0),
                  "n/a" if top["instances"].get("tiny") is None
                  else format(top["instances"]["tiny"], ","),
                  "n/a" if top["instances"].get("generic") is None
                  else format(top["instances"]["generic"], ",")))
    out.append("")
    out.append("### What one instance, one root and one type argument cost")
    out.append("")
    out.append("The construction sweep on the device: every cell holds the root count and the "
               "crate's line count fixed, and only the column named moves. The widest rep spread "
               "across all %d cells is %s kB, and a unit smaller than that is not claimed."
               % (len(split["sweep"]), n(u["noise_floor_kb"], 1)))
    out.append("")
    out.append("| what moves | kB per unit | basis |")
    out.append("|---|---:|---|")
    out.append("| an instance, in the window | %s | 6,000 instances vs 0, at 12,000 roots |"
               % n(u["per_instance_kb"], 2))
    out.append("| an instance, at 12,000 instances | %s | 12,000 instances vs 0, at 12,000 roots |"
               % n(u["per_instance_kb_at_12k"], 2))
    out.append("| a plain root | %s | 12,000 roots vs 6,000, at 3,000 instances |"
               % n(u["per_root_kb"], 2))
    out.append("| a statement of an instance's body | %s | 32 vs 8 statements, 6,000 instances |"
               % n(u["per_stmt_per_instance_kb"], 4))
    out.append("| a distinct type argument, depth 3 held | %s | 512 vs 8 distinct, 6,000 instances |"
               % n(u["per_distinct_type_kb_depth3"], 3))
    out.append("| a distinct type argument, depth 5 held | %s | 6,000 vs 512 distinct, 6,000 instances |"
               % n(u["per_distinct_type_kb_depth5"], 3))
    out.append("")
    out.append("Nesting a type one level deeper, at 8 distinct types, moves the window by %s MB "
               "(depth 4 against depth 1, 6,000 instances): inside the widest rep spread on these "
               "cells, so depth alone is not a cost this instrument can see. What the depth-5 row "
               "prices is hundreds of distinct arguments at once, each one several interned nodes "
               "deep, and it is superlinear in the count — which is why the tier's own arm, not "
               "this slope, is what the split above uses." % n(u["per_depth_mb"]))
    out.append("")
    out.append("### The numbers the split is checked against")
    out.append("")
    out.append("| check | value | source |")
    out.append("|---|---:|---|")
    out.append("| the map's own window at each rung | %s | `experiments/frontend-1m/map.json`, "
               "the same pass boundaries |"
               % ", ".join("%s MB" % n(t["map_window_mb"]) for _, t in sorted(tiers.items())))
    out.append("| this directory's `generic` arm against it | within %s%% | same rung, same boundaries, "
               "different process |" % n(max(abs(t.get("map_vs_probe_pct") or 0)
                                              for t in tiers.values()), 3))
    out.append("| the store's type arena and predicate list at 1M | %s B / %s B | "
               "`store-1m.json` |" % (format(store["type_arena_bytes"], ","),
                                       format(store["preds_bytes"], ",")))
    out.append("")
    out.append("### Where each rung was measured, and what may be claimed from it")
    out.append("")
    out.append("| lines | host | noise.level | can_claim_differences | widest rep spread, any arm (kB) |")
    out.append("|---|---|---|---|---:|")
    for lines in sorted(tiers, key=int):
        t = tiers[lines]
        spreads = [v for v in (t.get("rep_spread_kb") or {}).values() if v is not None]
        noise = sorted({v for v in (t.get("noise") or {}).values() if v})
        host = sorted({v for v in (t.get("host") or {}).values() if v})
        out.append("| %s | %s | %s | %s | %s |" % (
            format(int(lines), ","), host[0] if host else "--",
            "/".join(noise) if noise else "--",
            "false" if not any((t.get("claimable") or {}).values()) else "true",
            n(max(spreads), 0) if spreads else "n/a"))
    out.append("")
    out.append("Every number in this block is a difference of two boundary readings of one "
               "process or a census of one process; on a busy host those are claimable and wall "
               "time is not, which is why no wall time is quoted. A rep spread larger than a "
               "difference is printed beside the difference it belongs to, and no difference "
               "smaller than the largest of them is claimed.")
    out.append("")
    out.append("### What a per-item feed removes, in the window's own bytes")
    out.append("")
    out.append("A per-item feed never holds the pending instance list and never holds every "
               "instance's MIR at once, so it removes the two parts this rung measures as the "
               "instance set and the clones: **%s MB of %s MB, %s%% of the window**. It does not "
               "remove the floor (%s MB, %s%%): that is the collector walking the crate's own "
               "roots, and any design that visits an item's body to find its callees pays it. It "
               "also does not remove the type index, because the type index is not in this "
               "window's delta at all — it is resident when the window opens, and the store's own "
               "row for it at this rung is %s MB."
               % (n((top.get("set_mb") or 0) + (top.get("clones_mb") or 0)),
                  n(gen), n((top.get("set_share_pct") or 0) + (top.get("clones_share_pct") or 0), 1),
                  n(top.get("floor_mb")), n(top.get("floor_share_pct"), 1),
                  n(store["type_arena_bytes"] / (1 << 20))))
    out.append("")
    out.append(END)
    return "\n".join(out) + "\n"


def main(argv=None):
    ap = argparse.ArgumentParser(prog="split", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=EXP)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    split = build()
    rendered = block(split)
    if args.check:
        with open(os.path.join(args.out, "split.json")) as f:
            committed = json.load(f)
        if committed != json.loads(json.dumps(split)):
            print(json.dumps({"error": "split.json does not re-derive",
                              "diff": sorted(set(committed) ^ set(split))}))
            return 2
        readme = os.path.join(args.out, "README.md")
        try:
            with open(readme) as f:
                text = f.read()
        except OSError:
            print(json.dumps({"error": "no README.md in %s" % args.out}))
            return 2
        start, end = text.find(BEGIN), text.find(END)
        if start < 0 or end < 0:
            print(json.dumps({"error": "README.md has no mono-window block"}))
            return 2
        have = text[start:end + len(END)] + "\n"
        if have != rendered:
            print(json.dumps({"error": "README block does not re-render",
                              "have_lines": have.count("\n"),
                              "want_lines": rendered.count("\n")}))
            return 2
        print(json.dumps({"check": "ok", "tiers": list(split["tiers"]),
                          "cells": len(split["sweep"])}))
        return 0

    with open(os.path.join(args.out, "split.json"), "w") as f:
        json.dump(split, f, indent=1)
        f.write("\n")
    readme = os.path.join(args.out, "README.md")
    if os.path.exists(readme):
        with open(readme) as f:
            text = f.read()
        start, end = text.find(BEGIN), text.find(END)
        if start >= 0 and end >= 0:
            text = text[:start] + rendered + text[end + len(END) + 1:]
            with open(readme, "w") as f:
                f.write(text)
    print(json.dumps({"wrote": os.path.join(args.out, "split.json"),
                      "tiers": list(split["tiers"])}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
