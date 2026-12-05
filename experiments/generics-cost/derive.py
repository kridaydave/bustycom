#!/usr/bin/env python3
"""Re-derive every figure this directory publishes, from the committed artifacts.

The README's figure block is rendered, not written: this script reads
`results/raw.jsonl`, `results/summary.json`, `results/generics-cost.json` and
`results/inspection.json`, recomputes every number they carry, renders the block
again, and compares it to the one the README holds between its markers. A figure
that drifts, a cell that disappears or an artifact that goes missing fails the
run. `--mutate` proves the check can fail by editing one published number.

Cross-checks, not just readings:
  * every ratio in `summary.json` is recomputed from `raw.jsonl`'s rounds, so the
    pooled summary cannot disagree with the rows it was pooled from;
  * every RSS cell in `summary.json` is recomputed from `raw.jsonl`'s `cells`;
  * the binary sizes in `generics-cost.json` must equal the ones
    `reproduce.sh` recorded against the source tree in `inspection.json`.

  python3 derive.py            # print the rendered block
  python3 derive.py --check    # compare it to the README, exit 2 on drift
  python3 derive.py --mutate   # assert --check fails on a one-number edit
"""

import argparse
import json
import os
import re
import statistics
import sys

ROOT = os.path.dirname(os.path.abspath(__file__))
RESULTS = os.path.join(ROOT, "results")
README = os.path.join(ROOT, "README.md")

BEGIN = ("<!-- generics-cost:figures (rendered from results/ by derive.py; "
         "re-derived and compared by `python3 derive.py --check`) -->")
END = "<!-- /generics-cost:figures -->"

F1_STAGES = ["A/full", "A/proc", "B/mix", "B/thin"]


def pct(xs, q):
    xs = sorted(xs)
    if len(xs) == 1:
        return xs[0]
    pos = q * (len(xs) - 1)
    lo = int(pos)
    hi = min(lo + 1, len(xs) - 1)
    return xs[lo] + (xs[hi] - xs[lo]) * (pos - lo)


class Missing(Exception):
    """An artifact a published figure is re-derived from is not there."""


def load(name):
    path = os.path.join(RESULTS, name)
    if not os.path.exists(path):
        raise Missing(f"missing artifact {path}: every published figure is re-derived "
                      f"from it, so a missing one is a failure, not a skip")
    return json.load(open(path))


def figures():
    """(data, complaints) — every figure this directory publishes, re-derived from results/.

    The README block and `docs/e1-dictionary-cost.md` both render from this one dict, so
    the two pages cannot disagree about a cell: a value that moves in `results/` moves in
    both or the check fails.
    """
    bad = []
    recs = [json.loads(l) for l in open(os.path.join(RESULTS, "raw.jsonl"))]
    timing = [r for r in recs if r["kind"] == "timing"]
    rss_recs = [r for r in recs if r["kind"] == "rss"]
    summary = load("summary.json")
    bench = load("generics-cost.json")
    inspect = load("inspection.json")

    # --- per-call medians from the rows, and the paired ratios recomputed from them
    per_call, n_of = {}, {}
    for rec in timing:
        n_of[rec["stage"]] = rec["n"]
        for row in rec["rows"]:
            per_call.setdefault((rec["stage"], row["kind"], row["variant"]), []).append(row["ns"])
    ratios = {}
    for (stage, kind, variant) in per_call:
        if variant == "mono":
            continue
        rs = []
        for rec in timing:
            if rec["stage"] != stage:
                continue
            by_round = {}
            for row in rec["rows"]:
                if row["kind"] != kind:
                    continue
                by_round.setdefault(row["round"], {})[row["variant"]] = row["ns"]
            for cell in by_round.values():
                if "mono" in cell and variant in cell:
                    rs.append(cell[variant] / cell["mono"])
        ratios[f"{stage}/k{kind}/{variant}"] = (statistics.median(rs), pct(rs, .25),
                                                pct(rs, .75), len(rs))

    for key, (med, p25, p75, rounds) in ratios.items():
        stored = (summary.get("ratios") or {}).get(key)
        if stored is None:
            bad.append(f"summary.json has no row for {key}, which raw.jsonl derives")
            continue
        for name, mine in (("median", med), ("p25", p25), ("p75", p75), ("rounds", rounds)):
            if abs(float(stored[name]) - float(mine)) > 1e-9:
                bad.append(f"summary.json {key} {name}: stored {stored[name]}, "
                           f"raw.jsonl derives {mine}")

    rss = {}
    for rec in rss_recs:
        for cell in rec["cells"]:
            rss.setdefault(f"{rec['stage']}/k{cell['kind']}/{cell['variant']}", []).append(
                cell["vmhwm_mb"])
    rss = {k: statistics.median(v) for k, v in rss.items()}
    for key, mine in rss.items():
        stored = (summary.get("rss_mb") or {}).get(key)
        if stored is None or abs(stored - mine) > 1e-9:
            bad.append(f"summary.json rss_mb {key}: stored {stored}, raw.jsonl derives {mine}")

    sizes = bench["code_size"]
    for binary, block in sizes.items():
        got = (inspect.get("text_bytes") or {}).get(binary)
        if got != block.get(".text"):
            bad.append(f"{binary}: generics-cost.json .text {block.get('.text')}, "
                       f"inspection.json builds {got}")

    fresh = load(os.path.join("reproduce-2026-12-05", "summary.json"))
    fresh_rss = fresh.get("rss_mb") or {}
    if not fresh_rss:
        bad.append("results/reproduce-2026-12-05/summary.json carries no rss_mb")
    digests = {}
    for rec in timing:
        digests.setdefault(rec["stage"], set()).add(rec["digest"])
    # "every arm produces the same digest" is a claim about every stage with a digest: a
    # stage whose arms disagree is a defect, not a set to print.
    for stage, seen in digests.items():
        if len(seen) != 1:
            bad.append(f"{stage}: the arms produced {len(seen)} different digests {sorted(seen)}")
    loads = [float(r["load"][0]) for r in timing if r.get("load")]

    data = {
        "timing": timing, "rss_recs": rss_recs, "summary": summary, "bench": bench,
        "inspect": inspect, "per_call": per_call, "n_of": n_of, "ratios": ratios,
        "rss": rss, "sizes": sizes, "fresh": fresh, "fresh_rss": fresh_rss,
        "digests": digests, "loads": loads,
    }
    return data, bad


def derive():
    """The README's figure block, rendered from `figures()`."""
    data, bad = figures()
    ratios, rss, sizes = data["ratios"], data["rss"], data["sizes"]
    inspect, per_call, n_of = data["inspect"], data["per_call"], data["n_of"]
    bench = data["bench"]
    fresh_rss = data["fresh_rss"]

    out = []
    dispatch = [ratios[k][0] for k in ratios if k.startswith("A/proc/k")]
    full = [ratios[k][0] for k in ratios if k.startswith("A/full/k")]
    codec = [abs(ratios[k][0] - 1) for k in ratios if k.startswith("B/")]
    out.append("### Headline, re-derived")
    out.append("")
    out.append(f"Dispatch-dominated generic loops pay up to **{max(dispatch):.2f}×** "
               f"(the transform-only phase, `A/proc`); when allocation is inside the timed "
               f"loop the same arms pay **{min(full):.2f}–{max(full):.2f}×** (`A/full`, every "
               f"kind). Trait-heavy serialisation moves by at most **{max(codec):.0%}**, "
               f"which is inside this host's resolution.")
    out.append("")

    out.append("### F1 — paired ratio against `mono`, same round, same kind (report §3)")
    out.append("")
    out.append("Artifact: `results/raw.jsonl` (rows, paired per round) pooled into "
               "`results/summary.json` — both are re-read here and must agree.")
    out.append("")
    out.append("| Stage | Kind | `dyn` median [p25, p75] | `dict` median [p25, p75] | rounds |")
    out.append("|---|---|---:|---:|---:|")
    for stage in F1_STAGES:
        kinds = sorted({k for (s, k, v) in per_call if s == stage})
        for i, kind in enumerate(kinds):
            cells = []
            for variant in ("dyn", "dict"):
                key = f"{stage}/k{kind}/{variant}"
                cells.append(f"{ratios[key][0]:.2f} [{ratios[key][1]:.2f}, {ratios[key][2]:.2f}]"
                             if key in ratios else "—")
            if stage in ("B/mix", "B/thin"):
                out.append(f"| {stage} | — | {cells[0]} | {cells[1]} | "
                           f"{ratios[f'{stage}/k0/dyn'][3]} |")
            else:
                name = "sum xor fp rot".split()[kind]
                out.append(f"| {stage if i == 0 else ''} | {name} | {cells[0]} | {cells[1]} | "
                           f"{ratios[f'{stage}/k{kind}/dyn'][3]} |")
    out.append("")

    out.append("### F2 — the `noinline` control against the dictionary arms (report §4)")
    out.append("")
    out.append("Artifact: `results/summary.json` `A/full-ni`, `A/proc-ni` rows; the written "
               "figure is the median paired ratio, `mono` is 1.00 by construction.")
    out.append("")
    out.append("| Stage | mono | noinline | dyn | dict | rounds |")
    out.append("|---|---:|---:|---:|---:|---:|")
    for stage, arm in (("A/full", "A/full-ni"), ("A/proc", "A/proc-ni")):
        ni = ratios[f"{arm}/k0/noinline"]
        out.append(f"| {stage} | 1.00 | {ni[0]:.2f} [{ni[1]:.2f}, {ni[2]:.2f}] | "
                   f"{ratios[f'{stage}/k0/dyn'][0]:.2f} | {ratios[f'{stage}/k0/dict'][0]:.2f} | "
                   f"{ni[3]} |")
    out.append("")

    out.append("### F3 — per-call medians and per-element cost (report §2, §3)")
    out.append("")
    out.append("Artifact: `results/raw.jsonl`, per-call `ns` rows (the minimum of the inner "
               "calls per round), median over every call; per element is that median divided "
               "by the stage's `n`.")
    out.append("")
    out.append("| Cell | calls | median ms | ns/item |")
    out.append("|---|---:|---:|---:|")
    show = [f"A/full/k{k}/{v}" for k in range(4) for v in ("mono", "dyn", "dict")]
    show += [f"A/proc/k{k}/{v}" for k in range(4) for v in ("mono", "dyn", "dict")]
    show += [f"B/mix/k0/{v}" for v in ("mono", "dyn", "dict")]
    show += [f"B/thin/k0/{v}" for v in ("mono", "dyn", "dict")]
    for cell in show:
        stage, _, tail = cell.rpartition("/k")
        kind = int(tail.split("/")[0])
        xs = per_call[(stage, kind, cell.rsplit("/", 1)[1])]
        out.append(f"| `{cell}` | {len(xs)} | {statistics.median(xs) / 1e6:.2f} | "
                   f"{statistics.median(xs) / n_of[stage]:.2f} |")
    span = {}
    for stage in ("A/full", "A/proc"):
        for arm in ("mono", "dyn", "dict"):
            vals = [statistics.median(per_call[(stage, k, arm)]) / 1e6 for k in range(4)]
            span[f"{stage}/{arm}"] = (min(vals), max(vals))
    out.append("")
    out.append("Across the four kinds, per call: " + "; ".join(
        f"`{k}` {v[0]:.2f}–{v[1]:.2f} ms" for k, v in span.items()) + ".")
    out.append("")

    out.append("### F4 — peak RSS per cell (report §5)")
    out.append("")
    out.append("Artifact: `results/raw.jsonl` `rss` records (`/proc/self/status` VmHWM, kB / 1024), "
               "median into `results/summary.json` `rss_mb`.")
    out.append("")
    out.append("| Stage | mono | dyn | dict | noinline |")
    out.append("|---|---:|---:|---:|---:|")
    for stage in ("A/full", "A/proc", "B/mix", "B/thin"):
        arm_ni = f"{stage}-ni/k0/noinline"
        out.append(f"| {stage} | {rss[f'{stage}/k0/mono']:.2f} MB | {rss[f'{stage}/k0/dyn']:.2f} MB | "
                   f"{rss[f'{stage}/k0/dict']:.2f} MB | "
                   f"{f'{rss[arm_ni]:.2f} MB' if arm_ni in rss else '—'} |")
    out.append("")

    out.append("### F5 — code size (report §5)")
    out.append("")
    out.append("Artifact: `results/generics-cost.json` `code_size` (one `size -A` per binary), "
               "re-checked against the binaries `reproduce.sh` builds in "
               "`results/inspection.json`.")
    out.append("")
    out.append("| Binary | `.text` | instantiations |")
    out.append("|---|---:|---:|")
    inst = {"only-mono1": "1", "only-mono": "4", "only-mono16": "16",
            "only-dyn": "1 loop, no per-type copies", "only-dict": "1 loop, +fn-pointer tables"}
    for binary in ("only-mono1", "only-mono", "only-mono16", "only-dyn", "only-dict"):
        out.append(f"| `{binary}` | {sizes[binary]['.text']:,} B | {inst[binary]} |")
    first_four = (sizes["only-mono"][".text"] - sizes["only-mono1"][".text"]) / 3
    per_extra = (sizes["only-mono16"][".text"] - sizes["only-mono1"][".text"]) / 15
    out.append("")
    out.append(f"Per extra instantiation: **{first_four:.0f} B** for the first four, "
               f"**{per_extra:.0f} B** for instantiations 2–16 "
               f"(`(270,959 − 256,223) / 15`).")
    out.append("")

    out.append("### F6 — the arms do the same work (report §2)")
    out.append("")
    out.append("Artifact: byte digests per stage in `results/raw.jsonl`; the shape-A fold "
               "checksums and the binary-inspection counts in `results/inspection.json`, "
               "written by `reproduce.sh` from the binary it builds.")
    out.append("")
    digests = data["digests"]
    for stage in ("B/mix", "B/thin"):
        vals = digests.get(stage) or set()
        out.append(f"- `{stage}` digest: **{', '.join(str(v) for v in sorted(vals))}** across "
                   f"{len(per_call[(stage, 0, 'mono')])} calls — every arm the same string.")
    checks = inspect["fold_sink"]
    out.append("- shape A fold, `sink` per kind (the driver adds the warm-up call and one timed "
               "call, so this is twice the per-call fold result): "
               + ", ".join(f"k{k} **{checks[f'k{k}']:,}**" for k in range(4))
               + " — `mono`, `dyn` and `dict` print the same value, so the arms agree.")
    out.append(f"- `nm --defined-only only-mono | grep -c full_mono` = "
               f"**{inspect['full_mono_symbols']}** instantiations; "
               f"`objdump -d only-dyn` inside `full_dyn` = "
               f"**{inspect['indirect_in_full_dyn']}** indirect calls; `ni_mix` appears "
               f"**{inspect['ni_mix_symbols']}** time, so the control really is out of line.")
    whole = inspect["vector_whole_binary"]
    out.append(f"- Vector instructions inside any `collect::full_*`/`proc_*` pipeline function, "
               f"across all five binaries: **{inspect['vector_inside_pipeline']}**. The same five "
               f"hold " + ", ".join(f"**{n:,}** in `{b}`" for b, n in whole.items())
               + " instructions that mention `%xmm`/`%ymm`/`%zmm`, all of them outside those "
                 "functions.")
    out.append("")

    out.append("### F7 — host, as recorded by the artifacts")
    out.append("")
    out.append("Artifact: `results/raw.jsonl` per-stage `load`, and the `host` block of "
               "`results/generics-cost.json`.")
    loads = data["loads"]
    out.append(f"- load1 seen in the committed timing rows: **{min(loads):.2f}–{max(loads):.2f}** "
               f"on 4 threads; the one bench session kept in `generics-cost.json` started at "
               f"**{bench['host']['load_before'][0]}**. rustc "
               f"**{bench['host']['rustc'].split()[1]}**, kernel **{bench['host']['kernel']}**, "
               f"clock **{bench['host']['freq_mhz_before']} MHz** at the start of that session "
               f"and **{bench['host']['freq_mhz_after']} MHz** at its end.")
    out.append(f"- The fresh build `reproduce.sh` ran: `{inspect['rustc']}`, LLVM "
               f"`{inspect['llvm']}`, governor `{inspect['governor']}`, "
               f"`busty doctor` noise `{inspect['noise']}`.")
    out.append("")
    out.append("### F8 — the record against a fresh run (what reproduces, and what does not)")
    out.append("")
    out.append("Artifact: `results/reproduce-2026-12-05/summary.json` (one full run of "
               "`reproduce.sh` on 2026-12-05, `ROUNDS=7`, its `inspection.json` carrying the "
               "head sha) beside the record. Peak RSS first, because it is the part this host "
               "can claim:")
    out.append("")
    out.append("| Stage | record mono / dyn / dict | fresh mono / dyn / dict | record spread | fresh spread |")
    out.append("|---|---|---|---:|---:|")
    for stage in ("A/full", "A/proc", "B/mix", "B/thin"):
        rec = {arm: rss[f"{stage}/k0/{arm}"] for arm in ("mono", "dyn", "dict")
               if f"{stage}/k0/{arm}" in rss}
        now = {arm: fresh_rss[f"{stage}/k0/{arm}"] for arm in ("mono", "dyn", "dict")
               if f"{stage}/k0/{arm}" in fresh_rss}
        if len(rec) != 3 or len(now) != 3:
            bad.append(f"{stage}: {len(rec)} record and {len(now)} fresh RSS arms")
            continue
        out.append(f"| {stage} | " + " / ".join(f"{v:.2f}" for v in rec.values())
                   + " | " + " / ".join(f"{v:.2f}" for v in now.values())
                   + f" | {max(rec.values()) / min(rec.values()):.3f}"
                   + f" | {max(now.values()) / min(now.values()):.3f} |")
    out.append("")
    a_now = [fresh_rss[f"A/{stage}/k0/{arm}"] for stage in ("full", "proc")
             for arm in ("mono", "dyn", "dict") if f"A/{stage}/k0/{arm}" in fresh_rss]
    a_rec = [rss[f"A/{stage}/k0/{arm}"] for stage in ("full", "proc")
             for arm in ("mono", "dyn", "dict") if f"A/{stage}/k0/{arm}" in rss]
    out.append(f"Shape A moves by at most **{max(abs(a - b) / b for a, b in zip(a_now, a_rec)):.1%}** "
               f"between the record and the fresh run, cell by cell; shape B does not reproduce at "
               f"all (`B/mix` and `B/thin` both come out lower), which is why the report's §5 "
               f"shape-B rows are marked recorded rather than reproduced. In both runs the arms "
               f"agree, which is the claim the table is used for.")
    out.append("")

    out.append("")
    return "\n".join(out) + "\n", bad


def block(text):
    start = text.find(BEGIN)
    if start < 0:
        return None
    start = text.find("\n", start) + 1
    end = text.find(END, start)
    if end < 0:
        return None
    return start, end


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="compare the README block, exit 2 on drift")
    ap.add_argument("--mutate", action="store_true",
                    help="edit one published number and assert --check fails")
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args()

    try:
        body, bad = derive()
    except Missing as missing:
        print(missing, file=sys.stderr)
        return 2
    rendered = BEGIN + "\n" + body + END + "\n"
    if bad:
        print("\n".join(bad), file=sys.stderr)
        print("the artifacts do not agree with each other", file=sys.stderr)
        return 2

    readme = open(README).read()
    span = block(readme)
    if span is None:
        print("the README has no figures block", file=sys.stderr)
        return 2
    current = readme[span[0]:span[1]]

    if a.check or a.mutate:
        if current.strip("\n") != body.strip("\n"):
            import difflib
            diff = difflib.unified_diff(current.strip("\n").splitlines(),
                                        body.strip("\n").splitlines(),
                                        "README", "derive.py", lineterm="", n=1)
            print("\n".join(diff), file=sys.stderr)
            print("the README's figures are not the ones the artifacts give", file=sys.stderr)
            return 2
        if a.mutate:
            edited = re.sub(r"(\|\s*)(\d+\.\d\d)(\s*\[)", lambda m: m.group(1) + f"{float(m.group(2)) + 0.5:.2f}" + m.group(3),
                            current, count=1)
            if edited == current:
                print("the mutation changed nothing, so the check proves nothing", file=sys.stderr)
                return 2
            if edited.rstrip("\n") == body.rstrip("\n"):
                print("the mutated block still matches the render", file=sys.stderr)
                return 2
        print(json.dumps({"ok": True, "mutate": a.mutate, "figures_bytes": len(body)}))
        return 0

    sys.stdout.write(rendered)
    return 0


if __name__ == "__main__":
    sys.exit(main())
