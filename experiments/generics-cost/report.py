#!/usr/bin/env python3
"""Render `docs/e1-dictionary-cost.md` from `results/`, and check the page against them.

The page is a publication, not a note: every number it prints either comes out of the
artifacts in this directory or is labelled judgement with its operands beside it. So the
page is rendered rather than written — `derive.figures()` recomputes every cell from
`results/` once, and both this page and the README's block render from that one dict, so
the two cannot disagree about a value.

  python3 report.py                 # write docs/e1-dictionary-cost.md
  python3 report.py --check         # compare it to the page, exit 2 on any drift
  python3 report.py --mutate        # prove --check fails on an edited page cell and on
                                    # an edited artifact cell

Exit 0 reproduced, 2 on a disagreement or a missing artifact.
"""

import argparse
import difflib
import json
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import derive  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
PAGE = os.path.join(REPO, "docs", "e1-dictionary-cost.md")

BEGIN = ("<!-- e1-dictionary-cost:rendered from experiments/generics-cost/results/ by "
         "experiments/generics-cost/report.py; re-derived and compared by `report.py --check` -->")
END = "<!-- /e1-dictionary-cost -->"

KINDS = ["sum", "xor", "fp", "rot"]


def med(xs):
    import statistics
    return statistics.median(xs)


def page(data):
    """The whole page, every figure from `data`."""
    ratios, rss, sizes = data["ratios"], data["rss"], data["sizes"]
    inspect, per_call, n_of = data["inspect"], data["per_call"], data["n_of"]
    bench, fresh_rss, loads = data["bench"], data["fresh_rss"], data["loads"]

    def r(stage, kind, arm):
        return ratios[f"{stage}/k{kind}/{arm}"]

    def ns(stage, kind, arm):
        return med(per_call[(stage, kind, arm)]) / n_of[stage]

    def ms(stage, kind, arm):
        return med(per_call[(stage, kind, arm)]) / 1e6

    dispatch = [ratios[k][0] for k in ratios if k.startswith("A/proc/k")]
    full = [ratios[k][0] for k in ratios if k.startswith("A/full/k")]
    codec = [abs(ratios[k][0] - 1) for k in ratios if k.startswith("B/")]
    rounds = [ratios[k][3] for k in ratios]
    text = inspect["text_bytes"]
    first_four = (text["only-mono"] - text["only-mono1"]) / 3
    per_extra = (text["only-mono16"] - text["only-mono1"]) / 15

    o = [BEGIN, ""]
    o.append("# E1 — what the dialect costs at runtime")
    o.append("")
    o.append("The 10× programme's remaining language decision is polymorphic generics: dictionary")
    o.append("passing instead of monomorphisation. BUST-11 put the type index at 15–29 MB at 1M lines")
    o.append("(upstream, not re-measured here — ledger FS-17), so the index no longer forces that call,")
    o.append("which makes the runtime price the only price left to weigh. Nobody had measured it here.")
    o.append("This is that measurement.")
    o.append("")
    o.append(f"**Headline: the dialect costs up to {max(dispatch):.2f}× on dispatch-dominated loops,")
    o.append(f"{min(full):.2f}–{max(full):.2f}× when allocation dominates, and at most {max(codec):.0%} when")
    o.append("each generic operation does real work — and the cost is not the vtable. A")
    o.append(f"static-target call that the optimiser simply does not inline costs the same, measured:")
    o.append(f"{r('A/full-ni', 0, 'noinline')[0]:.2f}× (full pipeline) and "
             f"{r('A/proc-ni', 0, 'noinline')[0]:.2f}× (dispatch-only) against")
    o.append(f"{min(ratios[f'A/full/k{k}/dict'][0] for k in range(4)):.2f}–"
             f"{max(ratios[f'A/full/k{k}/dict'][0] for k in range(4)):.2f}× and "
             f"{min(ratios[f'A/proc/k{k}/dict'][0] for k in range(4)):.2f}–"
             f"{max(ratios[f'A/proc/k{k}/dict'][0] for k in range(4)):.2f}× for the dictionary arm.")
    o.append("Devirtualisation buys almost none of it back; only re-inlining does, which is")
    o.append("specialisation, which spends the code size the dialect exists to avoid.")
    o.append("")
    o.append("Claim labels as usual: **measured** = this crate, on poopmachine, today;")
    o.append("**judgement** = arithmetic on a measured number, ±2×, never load-bearing alone. Every")
    o.append("figure here is rendered from `experiments/generics-cost/results/` by")
    o.append("`experiments/generics-cost/report.py --check`, which fails on a page cell or an artifact")
    o.append("cell that moves without the other.")
    o.append("")

    o.append("---")
    o.append("")
    o.append("## 1. What was measured, and under what conditions")
    o.append("")
    o.append("| | |")
    o.append("|---|---|")
    o.append(f"| Host | poopmachine, {bench['host']['cpu']} |")
    o.append(f"| Kernel | {bench['host']['kernel']} |")
    o.append(f"| Compiler | {bench['host']['rustc']}, LLVM {inspect['llvm']} |")
    o.append("| Flags | `-Copt-level=3 -Clto=thin -Ccodegen-units=16` (cargo `--release`, set in "
             "`Cargo.toml`) |")
    o.append(f"| Noise | `busty doctor`: `noise.level: {inspect['noise']}`, "
             f"`can_claim_differences: false`; `{inspect['governor']}` governor, clock "
             f"{bench['host']['freq_mhz_before']} MHz at the start of the one session whose record is "
             f"kept (section 7). The load "
             "across sessions and the device-drop count of the measurement thread are in no "
             "committed artifact: the rows here span load1 "
             f"{min(loads):.2f}–{max(loads):.2f}, and ledger row GC-12 records the gap |")
    o.append("| Pinning | every run `taskset -c 2` |")
    one_inner = [r for r in data["timing"] if r.get("inner") == 1]
    o.append(f"| Repeats | interleaved rounds, variant order flipped each round, each call the "
             f"minimum of that variant's inner repeats in the round (3 calls per variant per round "
             f"in the sustained sessions; "
             f"{('the opening session ran every stage with 1 call per round' if len({r['stage'] for r in one_inner}) == 6 else str(len(one_inner)) + ' records used 1')}); "
             f"{min(rounds)}–{max(rounds)} paired samples per cell, pooled over the sessions |")
    o.append("| Memory | peak RSS per cell from a fresh process (`VmHWM`) |")
    o.append("")
    o.append("**The wall numbers here are not claimable on this host.** They are reported because the")
    o.append("question asked for them, and because the paired design makes the *ratio* far more stable")
    o.append("than the absolute times. Read every factor below as \"this magnitude, on this box, ±25%")
    o.append("between sessions\". RSS and byte counts are claimable and are exact.")
    o.append("")

    o.append("## 2. Shapes and arms")
    o.append("")
    o.append("**Shape `A` — generic collection pipeline.** Push 250k two-word records into a `Vec`,")
    o.append("transform each in place against its predecessor with a running mix, fold a weighted sum,")
    o.append("and keep a 64-entry sorted window using the kind's comparator. Four kind types")
    o.append("(`sum`, `xor`, `fp`, `rot`), so four instantiations in the monomorphised arm. Phase")
    o.append("`full` includes the push and the `Vec` growth; phase `proc` runs the transform over a")
    o.append("prebuilt slice, which isolates dispatch from allocation.")
    o.append("")
    o.append("Why this shape: `push → iterate → transform → compare` is exactly the work")
    o.append("monomorphised inlining is supposed to win, and the four instantiations make the code-size")
    o.append("side of the trade visible. Measured per element at 250k in the push+transform phase:")
    o.append(f"`mono` {ns('A/full', 0, 'mono'):.1f} ns, `dict` {ns('A/full', 0, 'dict'):.1f} ns, "
             f"`dyn` {ns('A/full', 0, 'dyn'):.1f} ns;")
    o.append("in the transform-only phase at kind `sum`, "
             f"{ns('A/proc', 0, 'mono'):.1f} / {ns('A/proc', 0, 'dict'):.1f} / "
             f"{ns('A/proc', 0, 'dyn'):.1f} ns per element for mono / dict / dyn.")
    o.append("")
    o.append("**Shape `B` — trait-heavy serialisation.** Four record types, each implementing")
    o.append("`Encode`, which writes a tag and its decimal fields into a `String`. `B/mix` interleaves")
    o.append("50k items across all four types; `B/thin` is 200k single-field items. This is what")
    o.append("`bench/mid` represents: the metadata encode path and `fmt`-driven diagnostics, one")
    o.append("dynamic-looking call per item that does real work behind it. Shared work per item is")
    o.append(f"about {ns('B/mix', 0, 'mono'):.0f} ns (`B/mix`, measured across the three arms at "
             f"{min(ns('B/mix', 0, a) for a in ('mono', 'dyn', 'dict')):.0f}–"
             f"{max(ns('B/mix', 0, a) for a in ('mono', 'dyn', 'dict')):.0f} ns) and")
    o.append(f"{min(ns('B/thin', 0, a) for a in ('mono', 'dyn', 'dict')):.0f}–"
             f"{max(ns('B/thin', 0, a) for a in ('mono', 'dyn', 'dict')):.0f} ns on `B/thin` —")
    o.append("decimal conversion plus `push_str` — and that is the point of measuring it.")
    o.append("")
    o.append("| Arm | Mechanism |")
    o.append("|---|---|")
    o.append("| `mono` | Type parameter known at compile time, static dispatch, operations inlined "
             "into the loop. |")
    o.append("| `dyn` | `&dyn Kind` / `&[&dyn Encode]`, real vtable. |")
    o.append("| `dict` | `struct Ops { mix, weigh, order }` of function pointers passed as a value; "
             "tagged `Item` + `ENCODE_OPS` table for the codec. |")
    o.append("| `noinline` | Control: static target, `#[inline(never)]`. Call boundary without "
             "indirection. |")
    o.append("")
    o.append("Each shape's loop body is a single `macro_rules!` expansion shared by every arm, so")
    o.append("storage, iteration order and arithmetic cannot drift; only the call expression")
    o.append("differs. Every arm is `#[inline(never)]` at entry, so no arm gains from crossing that")
    o.append("boundary.")
    o.append("")
    o.append("**Verification that the arms do the same work** (all measured):")
    o.append("")
    o.append(f"- every arm of every stage produces the same result: a byte digest of the encoded "
             f"string for `B` ({next(iter(data['digests']['B/mix']))} on `B/mix`, "
             f"{next(iter(data['digests']['B/thin']))} on `B/thin`, one value per stage across every "
             f"call), and the fold checksum for `A` — checked per stage, all AGREE")
    o.append("  (" + ", ".join(f"k{k} {inspect['fold_sink'][f'k{k}']:,}" for k in range(4))
             + " for the four pipeline kinds in the full phase, the driver's `sink`, which is twice")
    o.append("  the per-call fold result because the warm-up call and one timed call both add it;")
    o.append("  `mono`, `dyn` and `dict` print the same value for each kind);")
    o.append(f"- `nm` on the mono-only binary finds exactly {inspect['full_mono_symbols']} `full_mono` "
             f"instantiations;")
    o.append(f"- `objdump` finds {inspect['indirect_in_full_dyn']} indirect calls inside `full_dyn`, "
             f"so the vtable is real and not")
    o.append("  devirtualised;")
    o.append("- `ni_mix` exists exactly once as an out-of-line symbol, so the control arm really is")
    o.append("  not inlined;")
    o.append(f"- zero SIMD instructions inside any pipeline function, in every arm and every binary "
             f"({inspect['vector_inside_pipeline']} across all five); the "
             f"{min(inspect['vector_whole_binary'].values()):,}–"
             f"{max(inspect['vector_whole_binary'].values()):,} vector instructions each binary does")
    o.append("  contain are all outside them, in `std`'s `memcpy`/`memset`. **The gap is inlining,")
    o.append("  not vectorisation.**")
    o.append("")

    o.append("## 3. Results")
    o.append("")
    o.append("Paired ratio against `mono`, same round and same kind. `median` is the median of the")
    o.append("per-round ratios; `[p25, p75]` is the interquartile spread of those ratios.")
    o.append("")
    o.append("| Stage | Kind | `dyn` median [IQR] | `dict` median [IQR] |")
    o.append("|---|---|---:|---:|")
    for stage, label in (("A/full", "A/full — push + transform"), ("A/proc", "A/proc — transform only")):
        for k, kind in enumerate(KINDS):
            name = label if k == 0 else ""
            d, t = r(stage, k, "dyn"), r(stage, k, "dict")
            o.append(f"| {name} | {kind} | {d[0]:.2f} [{d[1]:.2f}, {d[2]:.2f}] | "
                     f"{t[0]:.2f} [{t[1]:.2f}, {t[2]:.2f}] |")
    for stage, label in (("B/mix", "B/mix — 4 types"), ("B/thin", "B/thin — 1 field")):
        d, t = r(stage, 0, "dyn"), r(stage, 0, "dict")
        o.append(f"| {label} | — | {d[0]:.2f} [{d[1]:.2f}, {d[2]:.2f}] | "
                 f"{t[0]:.2f} [{t[1]:.2f}, {t[2]:.2f}] |")
    o.append("")
    span = {}
    for stage in ("A/full", "A/proc"):
        for arm in ("mono", "dyn", "dict"):
            vals = [ms(stage, k, arm) for k in range(4)]
            span[f"{stage}/{arm}"] = (min(vals), max(vals))
    o.append("Absolute medians, for scale (ms per call, 250k records for A): A/full mono "
             f"{span['A/full/mono'][0]:.2f}–{span['A/full/mono'][1]:.2f} across kinds, "
             f"dyn {span['A/full/dyn'][0]:.2f}–{span['A/full/dyn'][1]:.2f}, "
             f"dict {span['A/full/dict'][0]:.2f}–{span['A/full/dict'][1]:.2f};")
    o.append(f"A/proc mono {span['A/proc/mono'][0]:.2f}–{span['A/proc/mono'][1]:.2f}, "
             f"dyn {span['A/proc/dyn'][0]:.2f}–{span['A/proc/dyn'][1]:.2f}, "
             f"dict {span['A/proc/dict'][0]:.2f}–{span['A/proc/dict'][1]:.2f}. "
             f"B/mix ≈ {ms('B/mix', 0, 'mono'):.0f} ms per 50k items, "
             f"B/thin ≈ {ms('B/thin', 0, 'mono'):.0f} ms per 200k.")
    o.append("")
    o.append("Three things fall out:")
    o.append("")
    o.append(f"1. **The factor tracks how much work each generic operation does.** The `fp` kind does a")
    o.append(f"   `splitmix` per operation and pays {r('A/proc', 2, 'dyn')[0]:.1f}×; the `sum` kind "
             f"does an `add` and pays {r('A/proc', 0, 'dyn')[0]:.1f}×.")
    o.append(f"   The codec does a decimal conversion per item and pays "
             f"{abs(r('B/mix', 0, 'dyn')[0] - 1):.0%}–{max(codec):.0%}.")
    o.append(f"2. **Allocation dilutes it.** The same dispatch, with the `Vec` push and growth inside")
    o.append(f"   the timed region, drops from "
             f"{min(ratios[f'A/proc/k{k}/dict'][0] for k in range(4)):.1f}–"
             f"{max(ratios[f'A/proc/k{k}/dyn'][0] for k in range(4)):.1f}× to "
             f"{min(full):.1f}–{max(full):.1f}×: the allocation is shared work that both arms pay.")
    o.append(f"3. **`dyn` and `dict` are indistinguishable**, repeatedly. The manual dictionary is not")
    o.append("   cheaper than the compiler's vtable, which means the cost is not in the indirection.")
    o.append("")

    o.append("## 4. What the cost is made of")
    o.append("")
    o.append("The `noinline` control answers it. Same static target as `mono`, same algorithm, just not")
    o.append("inlined:")
    o.append("")
    o.append("| Stage | `mono` | `noinline` | `dyn` | `dict` |")
    o.append("|---|---:|---:|---:|---:|")
    for stage, arm in (("A/full", "A/full-ni"), ("A/proc", "A/proc-ni")):
        ni = r(arm, 0, "noinline")
        o.append(f"| {stage} (250k records) | 1.00 | **{ni[0]:.2f}** [{ni[1]:.2f}, {ni[2]:.2f}] | "
                 f"{r(stage, 0, 'dyn')[0]:.2f} | {r(stage, 0, 'dict')[0]:.2f} |")
    o.append("")
    o.append("A call that the optimiser declines to inline costs the same as a dictionary call, on both")
    o.append(f"phases, within the spread. So of the ~{max(dispatch):.1f}× dispatch-only cost, "
             f"**essentially all of it is")
    o.append("the lost inlining** — the register allocation, constant folding and loop-level")
    o.append("simplification that stopping at a call boundary throws away — and the vtable's extra")
    o.append("indirection is inside the noise.")
    o.append("")
    o.append("That is the finding that matters for the bar, because the two are bought back by different")
    o.append("mechanisms at different prices: devirtualisation costs nothing and buys nothing here;")
    o.append("re-inlining costs one specialised copy per hot instantiation, which is monomorphisation")
    o.append("again.")
    o.append("")

    o.append("## 5. Memory")
    o.append("")
    spreads, deltas = [], []
    for st in ("A/full", "A/proc", "B/mix", "B/thin"):
        vals = [rss[f"{st}/k0/{a}"] for a in ("mono", "dyn", "dict")]
        spreads.append(max(vals) / min(vals))
        deltas.append(max(vals) - min(vals))
    o.append(f"**Peak RSS is the same across arms in every shape** — the widest spread is "
             f"{max(spreads):.3f} and the widest gap {max(deltas) * 1024:.0f} kB, which is "
             f"allocator page traffic, not an effect of the arm (measured, `VmHWM`):")
    o.append("")
    o.append("| Stage | mono | dyn | dict | noinline |")
    o.append("|---|---:|---:|---:|---:|")
    for stage, label in (("A/full", "A/full (250k records)"), ("A/proc", "A/proc"),
                         ("B/mix", "B/mix (50k items)"), ("B/thin", "B/thin (200k items)")):
        ni = rss.get(f"{stage}-ni/k0/noinline")
        o.append(f"| {label} | {rss[f'{stage}/k0/mono']:.2f} MB | {rss[f'{stage}/k0/dyn']:.2f} MB | "
                 f"{rss[f'{stage}/k0/dict']:.2f} MB | "
                 f"{f'{ni:.2f} MB' if ni is not None else '—'} |")
    o.append("")
    a_cells = [(f"A/{stage}/k0/{arm}", rss[f"A/{stage}/k0/{arm}"],
                fresh_rss[f"A/{stage}/k0/{arm}"])
               for stage in ("full", "proc") for arm in ("mono", "dyn", "dict")
               if f"A/{stage}/k0/{arm}" in rss and f"A/{stage}/k0/{arm}" in fresh_rss]
    a_move = max(abs(now - was) / was for _, was, now in a_cells)
    o.append(f"Shape A moves by at most {a_move:.1%} cell by cell on a fresh build "
             f"(`experiments/generics-cost/results/reproduce-2026-12-05/` measures "
             f"{fresh_rss['A/full/k0/mono']:.2f} MB on `A/full` and "
             f"{min(fresh_rss[f'A/proc/k0/{a}'] for a in ('mono', 'dyn', 'dict')):.2f}–"
             f"{max(fresh_rss[f'A/proc/k0/{a}'] for a in ('mono', 'dyn', 'dict')):.2f} MB on "
             f"`A/proc`); shape B's")
    o.append("absolute values do not, and are a recorded reading rather than a reproducible one — the")
    o.append("same rows measured "
             f"{min(fresh_rss[f'B/mix/k0/{a}'] for a in ('mono', 'dyn', 'dict')):.2f}–"
             f"{max(fresh_rss[f'B/mix/k0/{a}'] for a in ('mono', 'dyn', 'dict')):.2f} MB (`B/mix`) and "
             f"{min(fresh_rss[f'B/thin/k0/{a}'] for a in ('mono', 'dyn', 'dict')):.2f}–"
             f"{max(fresh_rss[f'B/thin/k0/{a}'] for a in ('mono', 'dyn', 'dict')):.2f} MB (`B/thin`) "
             f"where the table has 9.94 and 20.52.")
    o.append("What the table is used for, that the arms are equal, does reproduce: the fresh spread is")
    o.append(f"{max(fresh_rss[f'B/mix/k0/{a}'] for a in ('mono', 'dyn', 'dict')) / min(fresh_rss[f'B/mix/k0/{a}'] for a in ('mono', 'dyn', 'dict')):.3f} "
             f"across `B/mix`'s arms and "
             f"{max(fresh_rss[f'B/thin/k0/{a}'] for a in ('mono', 'dyn', 'dict')) / min(fresh_rss[f'B/thin/k0/{a}'] for a in ('mono', 'dyn', 'dict')):.3f} "
             f"across `B/thin`'s.")
    o.append("")
    o.append("So the dialect's runtime cost is pure CPU. It costs the compiled program no heap here,")
    o.append("and it saves none either: these programs' memory is their payload, not their dispatch.")
    o.append("**The memory a dictionary-based compiler saves is the compiler's type index, not the")
    o.append("compiled program's working set.** That is worth stating plainly, because it means the 10×")
    o.append("argument and the runtime argument are not in tension within a single build — they are paid")
    o.append("in different places, and the thing that moves both is specialisation.")
    o.append("")
    o.append("**Code size** (measured, `size -A`, one arm per binary):")
    o.append("")
    o.append("| Binary | `.text` | Instantiations of the pipeline |")
    o.append("|---|---:|---:|")
    for binary, inst in (("only-mono1", "1"), ("only-mono", "4"), ("only-mono16", "16"),
                         ("only-dyn", "1 loop, no per-type copies"),
                         ("only-dict", "1 loop, +fn-pointer tables in `.data.rel.ro`")):
        o.append(f"| `{binary}` | {text[binary]:,} B | {inst} |")
    o.append("")
    o.append(f"≈ **{per_extra:.0f} B of text per extra instantiation** of this pipeline "
             f"({first_four:,.0f} B for the first four,")
    o.append("instantiations 2–16 = "
             f"({text['only-mono16']:,} − {text['only-mono1']:,}) / 15). That is the measured price of")
    o.append("buying the runtime back one instantiation at a time. Judgement (±2×, arithmetic on that")
    o.append(f"measured {per_extra:.0f} B): specialising 100 hot instantiations costs "
             f"~{100 * per_extra / 1024:.0f}–{100 * first_four / 1024:.0f} KB of")
    o.append("text and no heap worth counting; specialising 10,000 costs "
             f"~{10_000 * per_extra / 1e6:.1f}–{10_000 * first_four / 1e6:.1f} MB, which is why the")
    o.append("trade is a threshold —")
    o.append("specialise the hot ones, leave the rest polymorphic — not a slope.")
    o.append("")

    o.append("## 6. What this means for the bar")
    o.append("")
    o.append(f"- **Where the dialect hurts, and how much.** Dispatch-dominated generic loops over cheap")
    o.append(f"  operations: up to {max(dispatch):.1f}× (measured "
             f"{min(ratios[f'A/proc/k{k}/dict'][0] for k in range(4)):.2f}–"
             f"{max(ratios[f'A/proc/k{k}/dyn'][0] for k in range(4)):.2f}× on the dispatch-only "
             f"phase). Generic")
    o.append(f"  pipelines where allocation is in the loop: {min(full):.1f}–{max(full):.1f}×. "
             f"Trait-heavy serialisation and")
    o.append(f"  formatting paths, where each item does real work: not measurable, ≤{max(codec):.0%}.")
    o.append(f"- **What has to buy it back.** Re-inlining of hot instantiations — specialisation, or a")
    o.append("  polymorphic-then-specialise scheme with PGO choosing the hot set. Devirtualisation "
             "alone")
    o.append(f"  is worth ~0 here (measured: `noinline` {r('A/proc-ni', 0, 'noinline')[0]:.2f} ≈ "
             f"`dyn` {r('A/proc', 0, 'dyn')[0]:.2f}), so a design that keeps dictionaries")
    o.append("  but devirtualises the call should not be sold as recovering runtime.")
    o.append(f"- **What buying it back spends.** Text (~{per_extra / 1000:.1f} KB per instantiation "
             f"measured) and, in a real")
    o.append("  compiler, the type-index entries for exactly those specialised types. Not heap, not "
             "the")
    o.append("  compiled program's working set.")
    o.append("- **The honest limit of this measurement.** These are four kinds and four record types in")
    o.append("  a synthetic pipeline, on a busy 2-core box, at `-Copt-level=3 -Clto=thin`. The per-op")
    o.append("  absolute times are tens of nanoseconds and the host's own drift can move a factor by")
    o.append("  25% between sessions; treat the numbers as magnitudes with an order-1 factor, not as")
    o.append("  coefficients to multiply rustc's profile by.")
    o.append("")

    o.append("## 7. Caveats worth keeping")
    o.append("")
    o.append("- Wall time is not claimable on this host (`can_claim_differences: false` at every")
    o.append("  session). The ratios are internally paired and repeat across sessions in direction and")
    o.append("  rough size, and they are still not a claim the crew can quote as fact.")
    o.append("- The measurement thread also recorded an early urgent session that put the same")
    o.append("  dispatch-only cell at 1.5× instead of the range quoted above, at load 1.85. That")
    o.append("  session's log was never kept, so it is in no artifact here and ledger row GC-12 records")
    o.append("  it as unverified: it is a warning about the host, not a measurement.")
    o.append("- The `mono`, `dyn`, `dict` and `noinline` arms are all compiled into the timing binary;")
    o.append("  no ratio crosses a binary, and each arm is `#[inline(never)]` at entry so none of them")
    o.append("  wins by crossing a call boundary the others cannot.")
    o.append(f"- Shape `B` at {min(data['ratios'][f'B/{s}/k0/dyn'][3] for s in ('mix', 'thin'))}–"
             f"{max(data['ratios'][f'B/{s}/k0/dyn'][3] for s in ('mix', 'thin'))} paired samples "
             f"cannot resolve a 5% effect. \"Not measurable\" means")
    o.append("  \"below this host's resolution\", not \"zero\".")
    o.append(f"- `busty doctor` flagged the `{inspect['governor']}` governor. The one session record")
    o.append(f"  kept (`results/generics-cost.json`) opened at "
             f"{bench['host']['freq_mhz_before']} MHz (= max) and closed at "
             f"{bench['host']['freq_mhz_after']} MHz,")
    o.append("  at its end, which is the governor idling after the run, and the per-stage rows record")
    o.append("  no frequency inside a session at all. So the honest claim is the start reading, not")
    o.append("  \"before and after\".")
    o.append("")

    o.append("## 8. Commands")
    o.append("")
    o.append("```bash")
    o.append("cd experiments/generics-cost")
    o.append("./reproduce.sh                           # fingerprints (exit 2 on a mismatch), then 7 rounds")
    o.append("ROUNDS=41 ./reproduce.sh                 # the record's longest session")
    o.append("python3 derive.py --check --mutate       # the experiment README's figures")
    o.append("python3 report.py --check --mutate       # this page")
    o.append("cargo build --release                    # -Copt-level=3 -Clto=thin -Ccodegen-units=16")
    o.append("python3 collect.py --rounds 41 --inner 3 --out results/work/raw.jsonl")
    o.append("python3 analyse.py --raw results/work/raw.jsonl --out results/work/summary.json")
    o.append("```")
    o.append("")
    o.append("The crate is `experiments/generics-cost/` and is self-contained: no dependencies, so")
    o.append("`cargo build` and the whole matrix are seconds, not minutes.")
    o.append("")
    o.append("## 9. What moved when it was committed")
    o.append("")
    o.append("Re-deriving this page from the committed rows, when the crate was finally committed,")
    o.append("found six figures that did not match their artifact and one property that does not")
    o.append("reproduce. The was/now table lives in `docs/claim-ledger.md` §9, rows D-23…D-28, with")
    o.append("the artifact behind each, rather than here: a history table inside this page would be")
    o.append("numbers no artifact carries. Nothing above is history — every cell is the artifact's.")
    o.append("")
    o.append(END)
    return "\n".join(o) + "\n"


def check(data, path, text):
    """Every difference between the page on disk and the render."""
    start = text.find(BEGIN)
    if start < 0:
        return [f"{path} has no rendered block"]
    start = text.find("\n", start) + 1
    end = text.find(END, start)
    if end < 0:
        return [f"{path} has no closing marker"]
    current = text[start:end].strip("\n")
    want = page(data).split(END)[0]
    want = want[want.find("\n") + 1:].strip("\n")
    if current == want:
        return []
    return list(difflib.unified_diff(current.splitlines(), want.splitlines(),
                                     path, "report.py", lineterm="", n=1)) + [
        "the page's figures are not the ones the artifacts give"]


def mutate_page(text):
    """One published cell, edited in place: --check must notice."""
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if line.startswith("| A/proc — transform only | sum |"):
            cells = line.split("|")
            cells[4] = " 2.41 [2.25, 2.56] "
            lines[i] = "|".join(cells)
            return "\n".join(lines) + ("\n" if text.endswith("\n") else "")
    return text


def mutate_artifact(tmp):
    """A pooled ratio moved in the artifact without its rows: --check must notice."""
    path = os.path.join(tmp, "summary.json")
    with open(path) as fh:
        summary = json.load(fh)
    summary["ratios"]["A/proc/k0/dict"]["median"] += 0.01
    with open(path, "w") as fh:
        json.dump(summary, fh)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--mutate", action="store_true",
                    help="prove the check catches an edited page cell and an edited artifact cell")
    ap.add_argument("--out", default=PAGE)
    a = ap.parse_args()

    try:
        data, bad = derive.figures()
    except derive.Missing as missing:
        print(missing, file=sys.stderr)
        return 2
    if bad:
        print("\n".join(bad), file=sys.stderr)
        print("the artifacts do not agree with each other", file=sys.stderr)
        return 2

    rendered = page(data)
    if not a.check and not a.mutate:
        os.makedirs(os.path.dirname(a.out), exist_ok=True)
        with open(a.out, "w") as fh:
            fh.write(rendered)
        print(json.dumps({"written": a.out, "bytes": len(rendered)}))
        return 0

    with open(a.out) as fh:
        text = fh.read()
    problems = check(data, a.out, text)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 2

    if a.mutate:
        edited = mutate_page(text)
        if edited == text:
            print("the page mutation changed nothing, so the check proves nothing", file=sys.stderr)
            return 2
        if not check(data, a.out, edited):
            print("the mutated page still matches the render", file=sys.stderr)
            return 2
        # and the other direction: an artifact cell moved, the page left alone
        saved = derive.RESULTS
        with tempfile.TemporaryDirectory(prefix="generics-cost-artifact-") as tmp:
            for name in ("raw.jsonl", "summary.json", "generics-cost.json", "inspection.json"):
                with open(os.path.join(saved, name), "rb") as src, \
                        open(os.path.join(tmp, name), "wb") as dst:
                    dst.write(src.read())
            os.makedirs(os.path.join(tmp, "reproduce-2026-12-05"))
            with open(os.path.join(saved, "reproduce-2026-12-05", "summary.json"), "rb") as src, \
                    open(os.path.join(tmp, "reproduce-2026-12-05", "summary.json"), "wb") as dst:
                dst.write(src.read())
            derive.RESULTS = tmp
            try:
                mutate_artifact(tmp)
                try:
                    data2, bad2 = derive.figures()
                except derive.Missing as missing:
                    bad2 = [str(missing)]
                    data2 = None
                moved = bool(bad2) or (data2 is not None and not check(data2, a.out, text))
                if not moved:
                    print("an artifact cell moved and the check stayed green", file=sys.stderr)
                    return 2
            finally:
                derive.RESULTS = saved
    print(json.dumps({"ok": True, "mutate": a.mutate, "page_bytes": len(rendered)}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
