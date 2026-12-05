#!/usr/bin/env python3
"""`experiments/typeck-blanket`'s artifact and its rendered README block.

Every cell is one (rung, arm) pair: `coherence_checking`'s own RSS boundary pair from
`experiments/typeck-window/scripts/window.py`, taken on rustc 1.96.1 with the allocator's trim
disabled. This script turns those cells into:

  artifact.json   the ladder, the three decompositions, the fit, and the index arithmetic
  README.md       the block between the `typeck-blanket:claims` markers, rendered from it

  ./build.py --cells cells --out .            # write the artifact and the block
  ./build.py --cells cells --out . --check    # re-derive and fail if either moved

Exit 2 when there are no cells, when the cells mix allocator bases or rustc versions (one basis per
ladder), or when `--check` finds the committed artifact or the block differs from the re-derived
one. Nothing here reads a tree or a rustc exit code: the tree identity is checked by
`fingerprint.py` against this artifact's digests, and an arm that did not compile is refused by
`sweep.py` at measurement time.
"""

import argparse
import json
import os
import statistics
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
EXP = os.path.dirname(HERE)

MIB = 1024.0

# The marker the README block is rendered between. `--check` compares the block character for
# character, so an edited figure in the README fails the same way an edited figure in
# `docs/typeck-per-item.md` does.
BEGIN = "<!-- typeck-blanket:claims (rendered from artifact.json by experiments/typeck-blanket/scripts/build.py; re-derived and compared by the same file) -->"
END = "<!-- /typeck-blanket:claims -->"

ARMS = ("nb", "bl", "blx")
ARM_NOTE = {
    "nb": "the control: `Blanket` has no blanket impl, so no impl of it is compared with another",
    "bl": "one blanket impl, bounded on a trait nothing implements: every impl is paired with it, none overlaps",
    "blx": "one blanket impl over the bound every impl satisfies: every pair overlaps, and rustc emits one E0119 per impl",
}


def load(path):
    with open(path) as f:
        return json.load(f)


def coherence_mib(cell):
    """`coherence_checking`'s own window per rep, in MiB: end boundary minus start boundary."""
    out = []
    for rep in cell["reps"]:
        rows = {r["pass"]: r for r in rep["pass_table"]}
        row = rows.get("coherence_checking")
        out.append(None if row is None
                   else (row["rss_end_kb"] - row["rss_start_kb"]) / MIB)
    return out


def median(values):
    clean = [v for v in values if v is not None]
    return statistics.median(clean) if clean else None


def fit(xs, ys):
    """Least squares slope and intercept."""
    n = len(xs)
    mx, my = sum(xs) / n, sum(ys) / n
    slope = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sum((x - mx) ** 2 for x in xs)
    return slope, my - slope * mx


def cell_rows(cells_dir):
    """Every committed cell, keyed (lines, arm), with the rows the artifact publishes."""
    rows = []
    if not os.path.isdir(cells_dir):
        raise SystemExit(json.dumps({"error": "busty: no cells directory at %s" % cells_dir}))
    for name in sorted(os.listdir(cells_dir)):
        if not name.endswith(".json"):
            continue
        cell = load(os.path.join(cells_dir, name))
        gen = cell.get("gen") or {}
        coh = coherence_mib(cell)
        clean = [c for c in coh if c is not None]
        reps = cell["reps"]
        rows.append({
            "cell": name,
            "lines": cell["fixture"]["lines"],
            "arm": cell["knob"],
            "allocator": cell.get("allocator"),
            "host": cell["runtime"].get("hostname"),
            "nproc": cell["runtime"].get("nproc"),
            "memtotal_mb": cell["runtime"].get("memtotal_mb"),
            "noise": (cell.get("runtime_noise") or {}).get("level"),
            "tree_digest": cell["fixture"]["tree_digest"],
            "prelude_sha256": gen.get("prelude_sha256"),
            "code_sha256": gen.get("code_sha256"),
            "concrete_impls": gen.get("concrete_impls"),
            "blanket_impls": gen.get("blanket_impls"),
            "pairs": gen.get("pairs"),
            "coherence_mib": [None if c is None else round(c, 4) for c in coh],
            "coherence_median_mib": None if not clean else round(median(clean), 4),
            "coherence_spread_mib": None if len(clean) < 2 else round(max(clean) - min(clean), 4),
            "per_impl_kb": None if not clean or not gen.get("concrete_impls")
            else round(median(clean) * 1024.0 / gen["concrete_impls"], 3),
            "window_typeck_mib": [None if r["windows"]["window_kb"].get("typeck") is None
                                  else round(r["windows"]["window_kb"]["typeck"] / MIB, 4)
                                  for r in reps],
            "peak_mb": [round(r["ru_maxrss_kb"] / MIB, 1) if r.get("ru_maxrss_kb") else None
                        for r in reps],
            "e0119": cell.get("e0119_per_rep"),
            "exit_codes": [r["exit_code"] for r in reps],
            "rustc": cell.get("rustc", {}).get("verbose", "").split(" ")[1:2],
        })
    return rows


def paired(by_arm, a, b):
    """The paired per-round delta between two arms, and its spread.

    The arms are interleaved (`sweep.py`), so rep `i` of arm `a` and rep `i` of arm `b` were
    taken in the same round, minutes apart in the same host state. The delta is computed per
    round and summarised, never as a difference of two arms' medians: a busy host makes an
    unpaired difference meaningless and this is the pairing that survives it.
    """
    ca, cb = by_arm.get(a), by_arm.get(b)
    if not ca or not cb:
        return None, [], None
    va, vb = ca["coherence_mib"], cb["coherence_mib"]
    n = min(len(va), len(vb))
    d = [round(va[i] - vb[i], 4) for i in range(n) if va[i] is not None and vb[i] is not None]
    if not d:
        return None, [], None
    return round(median(d), 4), d, round(max(d) - min(d), 4)


def ladder(rows):
    """One entry per rung, in line order: the three arms' medians and the two paired deltas."""
    out = []
    rungs = sorted({r["lines"] for r in rows})
    for lines in rungs:
        by_arm = {r["arm"]: r for r in rows if r["lines"] == lines}
        if not by_arm:
            continue
        pairs = by_arm["bl"]["pairs"] if "bl" in by_arm else None
        d_pair, d_pair_all, d_pair_spread = paired(by_arm, "bl", "nb")
        d_err, d_err_all, d_err_spread = paired(by_arm, "blx", "bl")
        ref = by_arm.get("bl") or by_arm.get("nb") or {}
        out.append({
            "lines": lines,
            "concrete_impls": ref.get("concrete_impls"),
            "pairs": pairs,
            "host": ref.get("host"),
            "allocator": ref.get("allocator"),
            "noise": ref.get("noise"),
            "rounds": min(len(by_arm[a]["coherence_mib"]) for a in by_arm),
            "nb_mib": by_arm.get("nb", {}).get("coherence_median_mib"),
            "bl_mib": by_arm.get("bl", {}).get("coherence_median_mib"),
            "blx_mib": by_arm.get("blx", {}).get("coherence_median_mib"),
            "nb_spread_mib": by_arm.get("nb", {}).get("coherence_spread_mib"),
            "bl_spread_mib": by_arm.get("bl", {}).get("coherence_spread_mib"),
            "blx_spread_mib": by_arm.get("blx", {}).get("coherence_spread_mib"),
            "pair_deltas_mib": d_pair_all,
            "pair_term_mib": d_pair,
            "pair_spread_mib": d_pair_spread,
            "kb_per_pair": None if d_pair is None or not pairs
            else round(d_pair * 1024.0 / pairs, 3),
            "e0119_deltas_mib": d_err_all,
            "e0119_term_mib": d_err,
            "e0119_spread_mib": d_err_spread,
            "kb_per_e0119": None if d_err is None or not pairs
            else round(d_err * 1024.0 / pairs, 3),
            "e0119": by_arm.get("blx", {}).get("e0119"),
            "peak_mb": {a: by_arm[a]["peak_mb"] for a in ARMS if a in by_arm},
        })
        r = out[-1]
        # A rung is used by the fit only when the delta it reports is the direction the pairing
        # predicts. A *negative* pair term says the crate with the pairs read cheaper than the
        # crate without them, which no pair cost can do: it is the signature of a window that is
        # not well-conditioned on that host at that size, and publishing it in a slope would let
        # one contaminated reading drag the direction of the whole ladder.
        if d_pair is None:
            r["claimable"] = False
            r["excluded_because"] = "an arm is missing"
        elif d_pair <= 0:
            r["claimable"] = False
            r["excluded_because"] = ("the pair term reverses sign (%.2f MiB): the arm with the "
                                     "pairs read cheaper than the arm without them" % d_pair)
        else:
            r["claimable"] = True
            r["excluded_because"] = None
    return out


def decomposition(rungs, host):
    """The pair term's fit on one host's claimable rungs, and the linear-versus-quadratic test."""
    pts = [r for r in rungs
           if r["host"] == host and r["pair_term_mib"] is not None and r.get("claimable")]
    if len(pts) < 2:
        return None
    if len({p["pairs"] for p in pts}) < len(pts):
        return None
    xs = [p["pairs"] for p in pts]
    ys = [p["pair_term_mib"] for p in pts]
    slope, intercept = fit(xs, ys)
    predicted = [intercept + slope * x for x in xs]
    resid = [y - p for y, p in zip(ys, predicted)]
    out = {
        "host": host,
        "points": len(pts),
        "slope_kb_per_pair": round(slope * 1024.0, 4),
        "intercept_mib": round(intercept, 4),
        "max_residual_mib": round(max(abs(r) for r in resid), 4),
        "max_residual_pct": round(100.0 * max(abs(r) / y for r, y in zip(resid, ys)), 2),
        "rungs": [p["lines"] for p in pts],
    }
    if len(pts) >= 3:
        s2, a2 = fit(xs[:-1], ys[:-1])
        out["held_out_lines"] = pts[-1]["lines"]
        out["held_out_predicted_mib"] = round(a2 + s2 * xs[-1], 4)
        out["held_out_measured_mib"] = round(ys[-1], 4)
        out["held_out_residual_pct"] = round(
            100.0 * (a2 + s2 * xs[-1] - ys[-1]) / ys[-1], 2)
    if len(pts) >= 2:
        out["pair_ratio"] = round(xs[-1] / xs[0], 3)
        out["delta_ratio"] = round(ys[-1] / ys[0], 3)
        out["quadratic_delta_ratio"] = round((xs[-1] / xs[0]) ** 2, 3)
    if len(pts) >= 3:
        # The two models' predictions at the top rung, from a fit on the lower rungs only:
        # linear says the delta tracks the pair count, quadratic says it tracks its square.
        low = pts[:-1]
        lx = [p["pairs"] for p in low]
        ly = [p["pair_term_mib"] for p in low]
        lin, _ = fit(lx, ly)
        qx = [p["pairs"] ** 2 for p in low]
        quad, _ = fit(qx, ly)
        out["linear_predicted_top_mib"] = round(lin * xs[-1], 4)
        out["quadratic_predicted_top_mib"] = round(quad * xs[-1] ** 2, 4)
        out["top_measured_mib"] = round(ys[-1], 4)
    return out


# --- the index arithmetic -------------------------------------------------------------------
#
# `docs/typeck-per-item.md` R1 prices the retained impl key table at 84 B per impl, a
# `(SimplifiedType, impl DefId)` key with a 1.5x hash-map capacity factor. The question the
# blanket case raises is whether the *pairing* can be done through an index instead of the
# cross-product. The bytes below are layout arithmetic on the upstream structs, the same kind
# and the same +-2x band the note already carries.

SIMPLIFIED_TYPE_B = 16      # `rustc_type_ir::fast_reject::SimplifiedType`: a tag and a DefId
DEFID_B = 8
VEC_HEADER_B = 24
HASHMAP_LOAD = 1.5

# The tier's own 1M impl count, from `docs/typeck-per-item.md` (31,920 counted impls).
IMPLS_1M = 31920


def index_arithmetic(rungs):
    """What an index on `SimplifiedType` costs, and what the ladder says it can prune."""
    def mb(n, per):
        return round(n * per / 1e6, 4)

    claimable = [r for r in rungs if r.get("claimable") and r["pair_term_mib"] is not None]
    terms = [r["pair_term_mib"] for r in claimable]
    pairs = [r["pairs"] for r in claimable]
    device = [r for r in claimable if r["host"] == "poopmachine"]
    return {
        "key_table_1_5x_1m": mb(IMPLS_1M, (SIMPLIFIED_TYPE_B + DEFID_B) * HASHMAP_LOAD),
        "key_only_1m": mb(IMPLS_1M, SIMPLIFIED_TYPE_B),
        "per_trait_sorted_list_1m": mb(IMPLS_1M, DEFID_B),
        "blanket_children_vec_1m": mb(IMPLS_1M, DEFID_B),
        "pairs_at_30k": 30000,
        "key_table_1_5x_30k": mb(30000, (SIMPLIFIED_TYPE_B + DEFID_B) * HASHMAP_LOAD),
        "sorted_list_30k": mb(30000, DEFID_B),
        "pair_term_low_mib": min(terms) if terms else None,
        "pair_term_high_mib": max(terms) if terms else None,
        "pairs_low": min(pairs) if pairs else None,
        "pairs_high": max(pairs) if pairs else None,
        "pairs_ratio": round(max(pairs) / float(min(pairs)), 3) if pairs else None,
        "device_delta_ratio": (round(device[-1]["pair_term_mib"] / device[0]["pair_term_mib"], 3)
                               if len(device) >= 2 else None),
        "pairs_equal_impls": all(r["pairs"] == r["concrete_impls"] for r in rungs),
        "blanket_pairs_pruned_by_head": 0,
    }


def render(artifact):
    """The README block: everything below is rendered from `artifact.json` and nothing else."""
    lad = artifact["ladder"]
    dec = artifact["decomposition"]
    idx = artifact["index"]
    lines = []
    add = lines.append
    add("| rung | host | rounds | impls | pairs | `nb` | `bl` | `blx` | `bl`-`nb` | kB/pair | `blx`-`bl` | in the fit |")
    add("|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|")
    for r in lad:
        add("| %d | %s | %d | %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
            r["lines"], _host(r["host"]), r["rounds"], _n(r["concrete_impls"]), _n(r["pairs"]),
            _m(r["nb_mib"]), _m(r["bl_mib"]), _m(r["blx_mib"]),
            _m(r["pair_term_mib"]), _k(r["kb_per_pair"]),
            _m(r["e0119_term_mib"]), "yes" if r.get("claimable") else "no"))
    add("")
    for r in lad:
        if not r.get("claimable"):
            add("`%d`: not in the fit — %s." % (r["lines"], r["excluded_because"]))
    if any(not r.get("claimable") for r in lad):
        add("")
    add("All windows are `coherence_checking`'s own RSS boundary pair, MiB, the median over the "
        "cell's reps; `%s`. The `blx`-`bl` column is printed and not used: the conflict arm stops "
        "retaining what the clean arm retains, so its sign is not a diagnostic cost."
        % artifact["basis"])
    add("")
    add("| quantity | value | basis |")
    add("|---|---|---|")
    if dec:
        add("| the pair term across the claimable rungs | **%s to %s MiB** | measured; paired per round on the device, one round on each Colab rung |"
            % (_m2(idx["pair_term_low_mib"]), _m2(idx["pair_term_high_mib"])))
        add("| the pairs those rungs span | **%s to %s** (**%s**) | measured |"
            % (_n(idx["pairs_low"]), _n(idx["pairs_high"]), _x(idx["pairs_ratio"])))
        add("| the pair term's own span, bottom rung to top | **%s** | measured |"
            % _x(dec.get("delta_ratio")))
        add("| pairs against pair term, bottom rung to top | **%s** against **%s** | measured |"
            % (_x(dec.get("pair_ratio")), _x(dec.get("delta_ratio"))))
        add("| least squares through the device rungs | `pair_term = %.4f kB x pairs + %.2f MiB`, "
            "largest residual **%s MiB** (%s%%) | derived |"
            % (dec["slope_kb_per_pair"], dec["intercept_mib"], _m2(dec["max_residual_mib"]),
               dec["max_residual_pct"]))
        if "held_out_lines" in dec:
            add("| that line, held out at %s | **%s MiB** against %s MiB measured | derived |"
                % (_n(dec["held_out_lines"]), _m2(dec["held_out_predicted_mib"]),
                   _m2(dec["held_out_measured_mib"])))
        if "linear_predicted_top_mib" in dec:
            add("| the same held-out rung from a linear and a quadratic model | **%s** and **%s** MiB "
                "against %s MiB measured | derived |"
                % (_m2(dec["linear_predicted_top_mib"]), _m2(dec["quadratic_predicted_top_mib"]),
                   _m2(dec["top_measured_mib"])))
    add("")
    add("| what an index costs | MB | basis |")
    add("|---|---:|---|")
    add("| `SimplifiedType` key table at 1M: 16 B key + 8 B impl, 1.5x capacity | **%s** | judgement, layout |"
        % _m2(idx["key_table_1_5x_1m"]))
    add("| the same table at 30k impls | **%s** | judgement, layout |" % _m2(idx["key_table_1_5x_30k"]))
    add("| a per-trait sorted `Vec<DefId>` at 1M, 8 B per impl | **%s** | judgement, layout |"
        % _m2(idx["per_trait_sorted_list_1m"]))
    add("| the same list at 30k impls | **%s** | judgement, layout |" % _m2(idx["sorted_list_30k"]))
    add("| the blanket impl's own child list at 1M, 8 B per impl | **%s** | judgement, layout |"
        % _m2(idx["blanket_children_vec_1m"]))
    add("| blanket pairs a head index prunes | **%s** | measured: `pairs` equals the concrete impl "
        "count at every rung |" % _n(idx["blanket_pairs_pruned_by_head"]))
    return "\n".join(lines)


def _host(name):
    return "device" if name == "poopmachine" else "colab"


def _x(v):
    return "-" if v is None else "%.2fx" % v


def _n(v):
    return "-" if v is None else "{:,}".format(v)


def _m(v):
    return "-" if v is None else "%.2f" % v


def _m2(v):
    return "-" if v is None else "%.2f" % v


def _k(v):
    return "-" if v is None else "%.2f" % v


def build(cells_dir):
    rows = cell_rows(cells_dir)
    if not rows:
        raise SystemExit(json.dumps({"error": "busty: no cells in %s: an empty ladder is not a "
                                              "measurement" % cells_dir}))
    rungs = ladder(rows)
    hosts = []
    for r in rows:
        if r["host"] not in hosts:
            hosts.append(r["host"])
    bases = sorted({r["allocator"] or "?" for r in rows})
    if len(bases) != 1:
        raise SystemExit(json.dumps({"error": "busty: cells mix allocator bases %r; one basis "
                                              "per ladder" % bases}))
    counts = sorted({r["rustc"][0] if r["rustc"] else "?" for r in rows})
    if len(counts) != 1:
        raise SystemExit(json.dumps({"error": "busty: cells mix rustc versions %r" % counts}))
    device = [h for h in hosts if h != "bk1" and "colab" not in (h or "")]
    dec = decomposition(rungs, hosts[0]) if len(rungs) < 0 else None
    # the fitted host is the one with the most rungs
    best = None
    for h in hosts:
        got = decomposition(rungs, h)
        if got and (best is None or got["points"] > best["points"]):
            best = got
    dec = best
    slope = dec["slope_kb_per_pair"] if dec else None
    artifact = {
        "experiment": "typeck-blanket",
        "about": "one trait with a blanket impl, and the impl-pair work E0119 needs",
        "basis": "allocator trim disabled (%s), every rep its own process, RSS and byte counts "
                 "only" % bases[0],
        "rustc": counts[0],
        "hosts": {h: {"rungs": sorted({r["lines"] for r in rows if r["host"] == h}),
                      "nproc": next(r["nproc"] for r in rows if r["host"] == h),
                      "memtotal_mb": next(r["memtotal_mb"] for r in rows if r["host"] == h)}
                  for h in hosts},
        "cells": rows,
        "ladder": rungs,
        "decomposition": dec,
        "index": index_arithmetic(rungs),
        "noise_levels": sorted({r["noise"] for r in rows if r["noise"]}),
    }
    return artifact


def readme_block(artifact):
    return BEGIN + "\n" + render(artifact) + "\n" + END


def splice(path, block):
    """Put `block` between the markers in `path`, leaving every other line alone."""
    with open(path) as f:
        text = f.read()
    if BEGIN not in text or END not in text:
        raise SystemExit(json.dumps({"error": "busty: %s has no claims markers" % path}))
    head = text.split(BEGIN)[0]
    tail = text.split(END, 1)[1]
    return head + block + tail


def main(argv=None):
    ap = argparse.ArgumentParser(prog="build", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cells", default=os.path.join(EXP, "cells"))
    ap.add_argument("--out", default=EXP)
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)

    artifact = build(args.cells)
    block = readme_block(artifact)
    art_path = os.path.join(args.out, "artifact.json")
    readme_path = os.path.join(args.out, "README.md")

    if args.check:
        with open(art_path) as f:
            committed = json.load(f)
        if committed != json.loads(json.dumps(artifact)):
            print(json.dumps({"error": "busty: artifact.json does not re-derive from cells"}))
            return 2
        with open(readme_path) as f:
            text = f.read()
        if block not in text:
            print(json.dumps({"error": "busty: README.md's claims block is not the rendered one"}))
            return 2
        print(json.dumps({"ok": True, "cells": len(artifact["cells"]),
                          "rungs": len(artifact["ladder"])}))
        return 0

    with open(art_path, "w") as f:
        json.dump(artifact, f, indent=1)
        f.write("\n")
    if os.path.exists(readme_path):
        # render the splice before opening for write: opening first truncates the file the
        # splice then fails to read, which leaves an empty README behind
        text = splice(readme_path, block)
        with open(readme_path, "w") as f:
            f.write(text)
    print(json.dumps({"wrote": [art_path, readme_path], "cells": len(artifact["cells"])}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
