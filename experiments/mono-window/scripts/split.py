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
import time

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


# The checkout's own scratch (see `harness/tests/scratch.py`): a transient directory the
# self-checks stage into, gitignored, and gone by the time anyone reads a log.
SCRATCH = os.path.join(ROOT, ".selftest-scratch")


def shown(path):
    """The path as the reader can find it: tree-relative inside the repo, verbatim outside.

    `os.path.relpath` turns a fresh-run artifact in `/tmp` into a run of `../` and hides
    which directory the lookup actually missed. The checkout's scratch is the one
    directory inside the tree that is nobody's file: it is written and removed by one
    suite, so a tree-relative name for it sends a reader to a path that will not be
    there — the same refusal to be unhelpful that `../` earns."""
    if os.path.abspath(path).startswith(SCRATCH + os.sep):
        return path
    rel = os.path.relpath(path, ROOT)
    return path if rel.startswith("..") else rel


def state_of(path):
    """What is actually on disk at `path`, said in the units a reader can act on.

    `cannot read <path>: Expecting value: line 1 column 1` is the same sentence for a
    file that was never written, one written short, and one still being written, and a
    lane that dies on a busy runner has to tell them apart from its log alone. So the
    size is read rather than inferred, a body that is not the whole JSON says so, and
    the free space of the device the file sits on is printed beside it: a tmpfs that
    filled under a concurrent lane is the cause this message exists to expose.
    """
    try:
        size = os.path.getsize(path)
    except OSError:
        size = None
    if size is None:
        return "the file does not exist"
    try:
        with open(path) as f:
            text = f.read()
        json.loads(text)
        whole = True
    except OSError as exc:
        return "%d bytes and it cannot be read: %s" % (size, exc)
    except json.JSONDecodeError as exc:
        whole = False
        why = str(exc)
    free = ""
    try:
        st = os.statvfs(os.path.dirname(path) or ".")
        free = ", %.1f MB free on the device it sits on" % (
            st.f_bavail * st.f_frsize / (1024.0 * 1024.0))
    except OSError:
        pass
    if whole:
        return "%d bytes and it is whole%s" % (size, free)
    return ("%d bytes and it is %s: truncated, or written while it was being read%s"
            % (size, why, free))


def load(path):
    """A missing or unreadable artifact is a failure, never a skip.

    Read twice before refusing: a run that stages a copy beside a lane that is still
    writing it can see one short read where the next one succeeds, and a fixture one
    poll old is not a corrupted artifact. The refusal names the path and the bytes that
    were there, so the reader is not left to guess between "deleted", "truncated" and
    "the disk filled" from a decoder message.
    """
    for attempt in range(2):
        try:
            with open(path) as f:
                return json.load(f)
        except (OSError, json.JSONDecodeError) as exc:
            if attempt:
                print(json.dumps({"error": "cannot read %s: %s"
                                  % (shown(path), state_of(path) or exc)}), file=sys.stderr)
                raise SystemExit(2)
            time.sleep(0.02)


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
                "window_kb": round(avg(cell, "window_kb"), 1),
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


def tier_row(lines, cells=None):
    data = load(os.path.join(EXP if cells is None else cells, "cells-tier-%d.json" % lines))
    arms = data["arms"]
    missing = [a for a in ("generic", "tiny", "nongen") if a not in arms]
    out = {"lines": lines, "arms": {}, "instances": {}, "window_mb": {},
           "window_source": {}, "instances_counted": {}, "rep_spread_kb": {},
           "noise": {}, "claimable": {}, "host": {}, "host_memtotal_mb": {}}
    for name, arm in arms.items():
        window = avg(arm, "window_kb")
        out["arms"][name] = None if window is None else round(kb(window), 2)
        out["window_source"][name] = ("census only: this rung's window is the front-end map's"
                                      if window is None else "this directory's own arm")
        out["instances_counted"][name] = (arm.get("count") or {}).get("mono_items_total")
        out["rep_spread_kb"][name] = (round(spread_kb(arm, "window_kb"), 1)
                                      if window is not None else None)
        out["noise"][name] = (arm.get("runtime_noise") or {}).get("level")
        out.setdefault("claimable", {})[name] = (arm.get("runtime_noise") or {}).get("claimable")
        out["host"][name] = (arm.get("runtime") or {}).get("hostname")
        out.setdefault("host_memtotal_mb", {})[name] = (arm.get("runtime") or {}).get("memtotal_mb")
        out["rustc"] = arm.get("rustc", {}).get("verbose")
    out["missing_arms"] = missing
    return out


def build(cells=None):
    sweeps = sweep_rows([os.path.join(EXP if cells is None else cells, p) for p in SWEEPS])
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

    def unit(what, cell, base, n_units, basis):
        """One per-unit row: the delta, the units it is spread over, and the
        widest rep spread of the two cells it came from. A row whose delta does
        not clear its own spread says so instead of being quoted as a cost."""
        delta_kb = cell["window_kb"] - base["window_kb"]
        spread = max(cell["rep_spread_kb"], base["rep_spread_kb"])
        return {"what": what, "basis": basis, "delta_kb": round(delta_kb, 1),
                "units": n_units, "kb_per_unit": round(delta_kb / n_units, 4),
                "spread_kb": round(spread, 1), "clears": bool(abs(delta_kb) > spread),
                "cells": [cell["label"], base["label"]]}

    units = [
        unit("an instance, in the window", inst6, control, 6000,
             "6,000 instances against 0, at 12,000 roots"),
        unit("an instance, at 12,000 instances", inst12, control, 12000,
             "12,000 instances against 0, at 12,000 roots"),
        unit("a plain root", inst3, roots_half, 6000,
             "12,000 roots against 6,000, at 3,000 instances"),
        unit("a statement of an instance's body", s32, s8, 6000 * 24,
             "32 against 8 statements, at 6,000 instances"),
        unit("a distinct type argument, depth 3 held", t512, t8, 512 - 8,
             "512 against 8 distinct arguments, at 6,000 instances"),
        unit("a distinct type argument, depth 5 held", t5_6000, t5_512, 6000 - 512,
             "6,000 against 512 distinct arguments, at 6,000 instances"),
    ]

    tiers = {}
    for lines in TIERS:
        t = tier_row(lines, cells)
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
        codegen_start = [w for w in rung["ledger"]["windows"]
                         if w["window"] == "codegen_start"][0]
        tiers[lines]["map_pre_codegen"] = {
            "peak_mb": round(float(rung.get("pre_codegen_peak_mb") or 0), 2),
            "resident_mb": round(kb(codegen_start["kb_at_edge"]), 2)}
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
    units.append({"what": "a level of type nesting, at 8 distinct types",
                  "basis": "depth 4 against depth 1, at 6,000 instances",
                  "delta_kb": round((t8_k4["window_mb"] - t8_k1["window_mb"]) * 1024.0, 1),
                  "units": 3,
                  "kb_per_unit": round((t8_k4["window_mb"] - t8_k1["window_mb"]) * 1024.0 / 3, 4),
                  "spread_kb": round(max(t8_k4["rep_spread_kb"], t8_k1["rep_spread_kb"]), 1),
                  "clears": bool(abs(t8_k4["window_mb"] - t8_k1["window_mb"]) * 1024.0
                                 > max(t8_k4["rep_spread_kb"], t8_k1["rep_spread_kb"])),
                  "cells": [t8_k4["label"], t8_k1["label"]]})

    top = tiers[max(tiers)]
    gen = top["window_mb_used"]
    peak = (top.get("map_pre_codegen") or {}).get("peak_mb")
    resident = (top.get("map_pre_codegen") or {}).get("resident_mb")
    top["map_share_of_peak_pct"] = round(gen / peak * 100.0, 1) if peak else None
    top["map_share_of_resident_pct"] = round(gen / resident * 100.0, 1) if resident else None
    top["clones_carried"] = "census only" in (top.get("window_source") or {}).get(
        "generic", "")
    hosts = [h for h in (top.get("host") or {}).values() if h]
    top["host_name"] = hosts[0] if hosts else "--"
    mems = [m for m in (top.get("host_memtotal_mb") or {}).values() if m]
    top["host_mem_mb"] = mems[0] if mems else None

    store = load(STORE)["point"]
    top["store_type_share_pct"] = round(store["type_arena_bytes"] / (1 << 20) / gen * 100.0, 2)
    top["set_bytes_per_instance"] = (round(top["set_mb"] * (1 << 20) / top["instances"]["tiny"], 0)
                                     if top["instances"].get("tiny") else None)
    top["clones_bytes_per_instance"] = (
        round(top["clones_mb"] * (1 << 20) / top["instances"]["generic"], 0)
        if top["instances"].get("generic") and top.get("clones_mb") is not None else None)
    tiers = {str(k): v for k, v in tiers.items()}
    return {"sweep": sweeps, "units": units,
            "artifact_index": [
                {"file": "cells-tier-250000.json", "what": "three arms at 250k: window ledger, every rep, the pass table, the mono-item census"},
                {"file": "cells-tier-500000.json", "what": "the same at 500k"},
                {"file": "cells-tier-1000000.json", "what": "the same at 1M, plus the generic arm's census at that rung"},
                {"file": "cells-12k.json", "what": "the construction sweep at 12,000 roots: %d cells"
                 % len([r for r in sweeps if r["rung"] == "12k"])},
                {"file": "cells-types.json", "what": "the distinct-type axis at fixed type depth: %d cells"
                 % len([r for r in sweeps if r["rung"] == "types"])},
                {"file": "cells-types5.json", "what": "the distinct-type axis at depth 5: %d cells"
                 % len([r for r in sweeps if r["rung"] == "types5"])},
                {"file": "split.json", "what": "the split, the per-unit rows, the store rows and the noise block — this page is rendered from it"},
                {"file": "scripts/gen_cell.py", "what": "one sweep cell: instances, distinct type arguments, plain roots, statements"},
                {"file": "scripts/arms.py", "what": "one cell or arm: the `-Ztime-passes` ledger, `ru_maxrss`, the sampler and the census"},
                {"file": "scripts/sweep.py", "what": "one rung of the construction sweep, reps interleaved across cells"},
                {"file": "scripts/tier_probe.py", "what": "the tier's three arms, interleaved, refusing a crate mismatch"},
                {"file": "scripts/remote.py", "what": "runs `tier_probe.py` on a Colab session with this checkout's own files"},
                {"file": "cells-body.json", "what": "the same rung with only the body axis and the MIR optimizer moving: what the floor is made of, and how much of it is per item"},
                {"file": "scripts/split.py", "what": "reduces everything into `split.json` and renders this page; `--check` re-derives and compares"},
                {"file": "scripts/walk_shape.py", "what": "the body and optimizer arms at 12,000 roots, reps interleaved, refusing an arm with no window"},
                {"file": "reproduce.sh", "what": "renders the tiers, checks parity, re-runs, and checks the fresh run against the record"},
            ], "tiers": {str(k): v for k, v in tiers.items()},
            "inputs": {"map": os.path.relpath(MAP, ROOT), "store": os.path.relpath(STORE, ROOT),
                       "sweeps": SWEEPS,
                       "tiers": ["cells-tier-%d.json" % n for n in TIERS]},
            "store": {"lines": store["lines"], "type_arena_bytes": store["type_arena_bytes"],
                      "preds_bytes": store["preds_bytes"], "bodies": store["bodies"],
                      "hir_nodes_without_paths": store["hir_nodes_without_paths"],
                      "hir_arena_bytes_scaled": store["hir_arena_bytes_scaled"]}}


def n(x, places=2):
    return "--" if x is None else ("{:,.%df}" % places).format(x)


def page(split):
    """The whole document, rendered from `split.json`.

    The whole page and not a section of it: the first version of this check
    compared only the part between the markers, so the opening paragraph's
    window figure and its only share went unchecked — the exact carve-out the
    crew has hit twice. Prose that states a number states one this function
    derives, and `--check` compares every byte of the file.
    """
    u, tiers, store = split["units"], split["tiers"], split["store"]
    top = tiers[max(tiers, key=int)]
    gen = top["window_mb_used"]
    mapped = top.get("map_pre_codegen") or {}
    feed_mb = (top.get("set_mb") or 0) + (top.get("clones_mb") or 0)
    feed_share = (top.get("set_share_pct") or 0) + (top.get("clones_share_pct") or 0)
    out = [BEGIN, ""]
    out.append("# mono-window — what monomorphisation collection's window holds at 1M lines")
    out.append("")
    out.append("The front-end map's `monomorphization_collector_graph_walk` window — its end "
               "boundary minus `misc_checking_3`'s — is **%s MB** at %s lines: **%s%%** of the "
               "%s MB pre-codegen peak, which the map reaches at the end of the CGU partition, and "
               "**%s%%** of the %s MB resident when `codegen_crate` starts (%s)."
               % (n(gen), format(int(top["lines"]), ","), n(top.get("map_share_of_peak_pct"), 1),
                  n(mapped.get("peak_mb"), 1), n(top.get("map_share_of_resident_pct"), 1),
                  n(mapped.get("resident_mb"), 1), "`experiments/frontend-1m/map.json`"))
    out.append("")
    out.append("The plan's central worry is a global type-level index that coherence and trait "
               "selection need to keep resident; the plan also carries a judgement table that "
               "priced that index at ~194 MB and a later measurement that put it at 15-29 MB "
               "(`docs/claim-ledger.md`, FS-17). Neither is this window. What the window is made "
               "of had not been measured, so a rewrite that streams instances to codegen could "
               "not be told which part of it that removes.")
    out.append("")
    out.append("### Method: the same crate three times")
    out.append("")
    out.append("No instrument on rustc 1.96.1 splits the window by object class: there is no "
               "arena counter for the collector's instance set and no flag that reports MIR built "
               "per instance. So the split is by construction, on the crate the map measured. "
               "`harness/core/fixture.py` renders a tier; `generic=False` renders the same tier "
               "with every instantiation replaced by a call to a non-generic helper of the same "
               "shape at the same call site, and `generic=\"tiny\"` renders it with every call "
               "site still instantiating a generic helper whose body is one statement. The item "
               "template keeps its line count in all three, each twinned prelude is padded to the "
               "full prelude's line count, and `tier_probe.py` refuses a run whose arms differ in "
               "line count, leaf count or item count. `generic - tiny` is therefore what the "
               "instances' MIR clones cost and `tiny - nongen` is what merely holding the "
               "instances costs.")
    out.append("")
    out.append("A second measurement prices the units on a crate built for the purpose: cells of "
               "`gen_cell.py` hold the root count and the crate's line count fixed and move one "
               "thing — instance count, distinct type arguments (nested tuples of a fixed marker "
               "pool, so distinctness can move with no extra line of source), type depth, body "
               "statements, or root count.")
    out.append("")
    out.append("Every window quoted is one rep's `monomorphization_collector_graph_walk` end "
               "reading minus the same rep's `misc_checking_3` end reading, and every tier figure "
               "is the mean of that window over two reps, each rep its own process. Instance "
               "counts are each arm's own `-Zprint-mono-items=true` census less the no-instance "
               "arm's. No wall time is quoted anywhere.")
    out.append("")
    out.append("### The window at each rung, with one thing removed")
    out.append("")
    out.append("MB (kB/1024). `generic` is the tier as published, `tiny` the same crate with "
               "every instance's body cut to one statement, `nongen` the same crate with no "
               "instance at all. `instances` is each arm's census less the no-instance arm's, so "
               "it counts the instantiations that arm added; a `carried` window is the front-end "
               "map's own reading of this edge at that rung, and its census is this directory's "
               "arm on the same crate.")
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
            else n(t.get("map_vs_probe_pct"), 3) + "%"))
    out.append("")
    out.append("### What the window is made of, at %s lines" % format(int(top["lines"]), ","))
    out.append("")
    out.append("| part | MB | share of the window | removed by a per-item feed | basis |")
    out.append("|---|---:|---:|---|---|")
    out.append("| the collector walking the crate's own roots, no instance at all | %s | %s%% | no | "
               "measured: the `nongen` arm |" % (n(top.get("floor_mb")), n(top.get("floor_share_pct"))))
    out.append("| the instance set: one record per (generic fn, type argument) pair | %s | %s%% | yes | "
               "measured: `tiny` - `nongen` |" % (n(top.get("set_mb")), n(top.get("set_share_pct"))))
    out.append("| the instances' MIR clones | %s | %s%% | yes | %s |"
               % (n(top.get("clones_mb")), n(top.get("clones_share_pct")),
                  "carried generic window less the measured `tiny` arm"
                  if top.get("clones_carried") else "measured: `generic` - `tiny`"))
    out.append("| the store's type arena, for comparison (`type_arena_bytes`) | %s | %s%% | no, and "
               "not in this window at all | measured: `experiments/frontend-1m/store-1m.json` |"
               % (n(store["type_arena_bytes"] / (1 << 20)), n(top.get("store_type_share_pct"))))
    out.append("")
    out.append("Per instance: the set is **%s B over %s instances** and the clones are **%s B over "
               "%s instances** — different denominators, because `tiny` instantiates fewer helpers "
               "per item than the crate does."
               % (n(top.get("set_bytes_per_instance"), 0),
                  format(top["instances"]["tiny"], ",") if top["instances"].get("tiny") else "n/a",
                  n(top.get("clones_bytes_per_instance"), 0),
                  format(top["instances"]["generic"], ",") if top["instances"].get("generic") else "n/a"))
    out.append("")
    others = sorted((k for k in tiers if k != max(tiers, key=int)), key=int, reverse=True)
    out.append("The three shares hold across rungs - %s - which is why the split of the "
               "carried 1M window is read as a split of that window and not as an "
               "extrapolation from the smaller ones."
               % "; ".join("%s lines: %s/%s/%s" % (
                   format(int(k), ","), n(tiers[k].get("floor_share_pct"), 1),
                   n(tiers[k].get("set_share_pct"), 1), n(tiers[k].get("clones_share_pct"), 1))
                   for k in others))
    out.append("")
    out.append("### What a per-item feed removes, in the window's own bytes")
    out.append("")
    out.append("A per-item feed never holds the pending instance list and never holds every "
               "instance's MIR at once, so it removes both parts this directory measures as the "
               "instance set and the clones: **%s MB of %s MB, %s%% of the window**. The floor "
               "(%s MB, %s%%) is not removed but is not paid the same way either: it is the walk's "
               "own per-item work — the collector forces every reachable item's optimized MIR when "
               "it visits it (`instance_mir` to `optimized_mir`) and holds it to codegen — so a "
               "pipeline that visits items one at a time pays one item's body where this one pays "
               "every item's (the two axes are priced at 12,000 roots in `cells-body.json`, and the "
               "reading is `docs/mono-per-item.md`), and it does not touch the type index, because "
               "the type index is not in this window's delta: it is resident when the window opens, "
               "inside the opening boundary, and the store's own row for it at this rung is %s MB."
               % (n(feed_mb), n(gen), n(feed_share, 1), n(top.get("floor_mb")),
                  n(top.get("floor_share_pct"), 1), n(store["type_arena_bytes"] / (1 << 20))))
    out.append("")
    out.append("### What one instance, one root and one type argument cost")
    out.append("")
    out.append("Each row is a difference between two cells of the construction sweep, and carries "
               "the widest rep spread of those two cells. A row whose difference does not clear its "
               "own spread is marked `inside spread` and is not quoted as a cost anywhere above.")
    out.append("")
    out.append("| what moves | kB per unit | difference kB | cells' widest spread kB | clears it | basis |")
    out.append("|---|---:|---:|---:|---|---|")
    for row in u:
        out.append("| %s | %s | %s | %s | %s | %s |" % (
            row["what"], n(row["kb_per_unit"], 4), n(row["delta_kb"], 1),
            n(row["spread_kb"], 1), "yes" if row["clears"] else "inside spread", row["basis"]))
    out.append("")
    d3 = next(r for r in u if r["what"].endswith("depth 3 held"))
    d5 = next(r for r in u if r["what"].endswith("depth 5 held"))
    out.append("The distinct-type rows are the index's own axis, and they price the *type*, not the "
               "count of them: at a fixed instance count and a fixed type depth, the whole move from "
               "8 to 512 distinct arguments is %s kB (%s kB each, and it clears its cells' spread by "
               "a hair), while at depth 5 — where each argument is several interned nodes — the same "
               "kind of move costs %s kB per argument, %s times more. What cost the memory in this "
               "window is not the number of distinct types either: it is the number of instances and "
               "the size of the bodies they clone, the two rows at the top of that table."
               % (n(d3["delta_kb"], 1), n(d3["kb_per_unit"], 3), n(d5["kb_per_unit"], 3),
                  n(d5["kb_per_unit"] / d3["kb_per_unit"], 1)))
    out.append("")
    out.append("### Where each rung was measured, and what may be claimed from it")
    out.append("")
    out.append("| lines | host (container) | noise.level | can_claim_differences | "
               "widest rep spread, any arm (kB) |")
    out.append("|---|---|---|---|---:|")
    for lines in sorted(tiers, key=int):
        t = tiers[lines]
        spreads = [v for v in (t.get("rep_spread_kb") or {}).values() if v is not None]
        noise = sorted({v for v in (t.get("noise") or {}).values() if v})
        host = sorted({v for v in (t.get("host") or {}).values() if v})
        out.append("| %s | %s | %s | %s | %s |" % (
            format(int(lines), ","), host[0] if host else "--",
            "/".join(noise) if noise else "--",
            "false" if not any(v for v in (t.get("claimable") or {}).values()) else "true",
            n(max(spreads), 0) if spreads else "n/a"))
    out.append("")
    out.append("Every tier rung ran on the free Colab CPU runtime (%s, 2 cores, %s MB of RAM) — the "
               "host shape the front-end map was measured on, so the windows are comparable — and "
               "the construction sweeps ran on the device. RSS and bytes only: on a busy host these "
               "are claimable and wall time is not, which is why no wall time appears."
               % ("container " + str(top.get("host_name") or "--"), n(top.get("host_mem_mb"), 0)))
    out.append("")
    out.append("### Artifacts")
    out.append("")
    out.append("| file | what it is |")
    out.append("|---|---|")
    for entry in split["artifact_index"]:
        out.append("| `%s` | %s |" % (entry["file"], entry["what"]))
    out.append("")
    out.append("### Reproducing it")
    out.append("")
    out.append("`./reproduce.sh` renders the tiers, re-runs the construction sweep and the tier "
               "probe, checks every tree's line/leaf/item parity, and only then compares — it builds "
               "the split from the *fresh* cells and fails if the committed `split.json` or this "
               "page differ, before anything is copied. `./busty selftest` re-derives `split.json` "
               "and this page from the committed cells. The 1M twin arms are measured with "
               "`scripts/remote.py` on a Colab session and committed as `cells-tier-1000000.json`.")
    out.append("")
    out.append("### Not here")
    out.append("")
    out.append("Codegen and everything after `partition_and_assert_distinct_symbols` "
               "(`experiments/codegen-1m`), the store's own process peak "
               "(`experiments/store-peak`), what a per-item feed would cost to build, and any "
               "feasibility claim beyond the measured split.")
    out.append("")
    out.append(END)
    return "\n".join(out) + "\n"


def agree(fresh_dir, record, rungs, rel_tol=0.01):
    """The fresh run against the record, at the tolerance the host can hold.

    A re-run is not a re-render: two reps of one arm differ by up to their own
    spread, so an exact comparison would fail every honest reproduction. Each
    value must instead sit within the larger of (a) the widest rep spread either
    copy recorded for the arms involved and (b) `rel_tol` of the recorded value.
    A window that moved by more than its own noise fails, and so does a missing
    rung.
    """
    out = {"checked": [], "failed": []}
    for lines in rungs:
        key = str(lines)
        if key not in record.get("tiers", {}):
            out["failed"].append({"tier": key, "error": "not in the record"})
            continue
        try:
            fresh = tier_row(lines, fresh_dir)
        except SystemExit:
            out["failed"].append({"tier": key, "error": "no fresh artifact"})
            continue
        rec = record["tiers"][key]
        for name in ("generic", "tiny", "nongen"):
            f, r = fresh["arms"].get(name), rec["arms"].get(name)
            if f is None or r is None:
                continue  # a carried window has no fresh measurement to compare
            spread = max(fresh["rep_spread_kb"].get(name) or 0,
                         rec["rep_spread_kb"].get(name) or 0) / 1024.0
            tol = max(spread, abs(r) * rel_tol)
            row = {"tier": key, "field": "window %s" % name, "fresh": f, "record": r,
                   "delta_mb": round(f - r, 3), "tolerance_mb": round(tol, 3),
                   "agrees": abs(f - r) <= tol}
            out["checked"].append(row)
            if not row["agrees"]:
                out["failed"].append(row)
        for name in ("generic", "tiny"):
            f, r = fresh["instances"].get(name), rec["instances"].get(name)
            if f is None or r is None:
                continue
            tol = max(1, int(abs(r) * 0.005))
            row = {"tier": key, "field": "instances %s" % name, "fresh": f, "record": r,
                   "delta": f - r, "tolerance": tol, "agrees": abs(f - r) <= tol}
            out["checked"].append(row)
            if not row["agrees"]:
                out["failed"].append(row)
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(prog="split", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=EXP,
                    help="where split.json and README.md are read from and written to")
    ap.add_argument("--cells", help="where the cell artifacts are read from (default: the "
                    "committed experiments/mono-window; required with --agrees)")
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--agrees", metavar="RECORD",
                    help="compare the cells in --cells with a recorded split.json, within each "
                         "value's own noise; needs --cells and --rungs, and a --cells naming the "
                         "record's own directory compares it with itself")
    ap.add_argument("--rungs", help="comma separated tiers for --agrees")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)
    if args.cells is not None and not args.cells.strip():
        print(json.dumps({"error": "--cells needs a directory"}))
        return 2
    if args.agrees:
        if not args.rungs:
            print(json.dumps({"error": "--agrees needs --rungs"}))
            return 2
        if not args.cells:
            print(json.dumps({"error": "--agrees needs --cells: a fresh run to compare "
                                       "with the record, not the record again"}))
            return 2
        rungs = [int(r) for r in args.rungs.split(",") if r.strip()]
        with open(args.agrees) as f:
            record = json.load(f)
        result = agree(args.cells or EXP, record, rungs)
        print(json.dumps(result))
        if result["failed"]:
            print(json.dumps({"error": "the fresh run does not agree with the record",
                              "failed": result["failed"]}), file=sys.stderr)
            return 2
        return 0

    split = build(args.cells or EXP)
    rendered = page(split)
    if args.check:
        committed_path = os.path.join(args.out, "split.json")
        try:
            with open(committed_path) as f:
                committed = json.load(f)
            with open(os.path.join(args.out, "README.md")) as f:
                text = f.read()
        except OSError as exc:
            print(json.dumps({"error": "cannot read %s" % exc}))
            return 2
        if committed != json.loads(json.dumps(split)):
            moved = sorted(k for k in set(committed.get("tiers", {})) | set(split.get("tiers", {}))
                           if committed.get("tiers", {}).get(k) != split.get("tiers", {}).get(k))
            print(json.dumps({"error": "split.json does not re-derive from the cells it names",
                              "tiers_that_moved": moved}))
            return 2
        if text != rendered:
            have, want = text.splitlines(), rendered.splitlines()
            first = next((i for i, (x, y) in enumerate(zip(have, want)) if x != y), min(len(have), len(want)))
            print(json.dumps({"error": "the page does not re-render from split.json",
                              "line": first + 1,
                              "have": have[first] if first < len(have) else None,
                              "want": want[first] if first < len(want) else None}))
            return 2
        print(json.dumps({"check": "ok", "tiers": sorted(split["tiers"]),
                          "cells": len(split["sweep"])}))
        return 0

    with open(os.path.join(args.out, "split.json"), "w") as f:
        json.dump(split, f, indent=1)
        f.write("\n")
    with open(os.path.join(args.out, "README.md"), "w") as f:
        f.write(rendered)
    print(json.dumps({"wrote": os.path.join(args.out, "split.json"), "page": rendered.count("\n"),
                      "tiers": sorted(split["tiers"])}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
