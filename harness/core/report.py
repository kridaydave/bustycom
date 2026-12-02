"""The Markdown a run leaves behind. Short, cites the noise flags next to the numbers."""

import os

from . import util


def _fmt_ms(v):
    return "-" if v is None else util.human_ms(v)


def _pct(v):
    return "-" if v is None else f"{v:+.1f}%"


def write_report(run, summary: dict, plan) -> str:
    meta = run.meta
    lines = [
        f"# {run.name}",
        "",
        f"plan `{plan.name}` ({plan.source}) · status **{meta.get('status')}** · "
        f"{meta.get('elapsed_s', 0)} s · {meta.get('counts', {}).get('measured', 0)} measured, "
        f"{meta.get('counts', {}).get('failed', 0)} failed, "
        f"{meta.get('counts', {}).get('skipped', 0)} skipped",
        "",
    ]
    host = meta.get("host", {})
    noise = meta.get("noise_end") or meta.get("noise_start") or {}
    load = noise.get("load", {})
    lines += [
        f"host: {host.get('cpu', {}).get('Model name', '?')} · {host.get('threads')} threads · "
        f"{host.get('rustc', '?')} · kernel {host.get('kernel')}",
        f"noise: **{noise.get('level', '?')}** (load {load.get('load1')} on {load.get('threads')} threads"
        f"{', claimable' if noise.get('claimable') else ', not claimable'})",
    ]
    for flag in noise.get("flags", []):
        lines.append(f"- {flag}")
    lines.append("")

    if summary.get("vs_baseline"):
        vb = summary["vs_baseline"]
        lines += [f"## vs baseline `{vb.get('baseline')}` ({vb.get('run')})", ""]
        for key, cmp in (vb.get("deltas") or {}).items():
            lines.append(f"- `{key}`: **{cmp.get('verdict')}** {_pct(cmp.get('delta_pct'))}, "
                         f"ratio {cmp.get('ratio')}, ci95 {cmp.get('ci95')}")
        lines.append("")

    lines += ["## numbers", "",
              "| group | variant | n | median | p25–p75 | range | rss MB | out | drift |",
              "|---|---|---:|---:|---|---|---:|---:|---:|"]
    for group in sorted(summary):
        if group == "vs_baseline":
            continue
        for variant, e in sorted(summary[group].items()):
            w = e.get("wall_ms") or {}
            lines.append("| {g} | {v} | {n} | {med} | {p25}–{p75} | {lo}–{hi} | {rss} | {out} | {drift} |".format(
                g=group, v=variant, n=e.get("n"),
                med=_fmt_ms(w.get("median")), p25=_fmt_ms(w.get("p25")), p75=_fmt_ms(w.get("p75")),
                lo=_fmt_ms(w.get("min")), hi=_fmt_ms(w.get("max")),
                rss=f"{e['rss_mb']['median']:.1f}" if e.get("rss_mb") else "-",
                out=util.human_bytes(e.get("out_bytes")) if e.get("out_bytes") else "-",
                drift=_pct(e.get("drift_pct")) if e.get("n", 0) >= 5 else "-",
            ))
    lines.append("")

    numbers = util.read_json(run.p("numbers.json"), {}) or {}
    tp = (numbers.get("probes") or {}).get("time_passes")
    if tp:
        lines += ["## compiler phases", "", "| pass | s |", "|---|---:|"]
        for p in tp["passes"][:15]:
            lines.append(f"| {p['pass']} | {p['seconds']:.3f} |")
        lines.append("")

    failed = [r for r in run.samples if r.get("exit") not in (0, None)]
    if failed:
        lines += ["## failures", ""]
        for r in failed[:20]:
            lines.append(f"- {r['case']} rep {r['rep']}: exit {r['exit']}"
                         f"{' (timeout)' if r.get('timed_out') else ''}")
            if r.get("err_head"):
                lines.append(f"  `{r['err_head'].splitlines()[0][:160]}`")
        lines.append("")

    lines += ["## reproduce", "",
              f"    ./busty run --plan {str(meta.get('plan_source', '')).replace('builtin:', '')} --json",
              "", f"artifacts: {run.p('artifacts')}", ""]
    text = "\n".join(lines)
    with open(run.p("report.md"), "w") as f:
        f.write(text + "\n")
    return text
