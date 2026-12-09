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
              "| group | variant | n | median | p25–p75 | range | peak MB | tree pss MB | out | drift |",
              "|---|---|---:|---:|---|---|---:|---:|---:|---:|"]
    for group in sorted(summary):
        if group == "vs_baseline":
            continue
        for variant, e in sorted(summary[group].items()):
            w = e.get("wall_ms") or {}
            lines.append("| {g} | {v} | {n} | {med} | {p25}–{p75} | {lo}–{hi} | {rss} | {pss} | {out} | {drift} |".format(
                g=group, v=variant, n=e.get("n"),
                med=_fmt_ms(w.get("median")), p25=_fmt_ms(w.get("p25")), p75=_fmt_ms(w.get("p75")),
                lo=_fmt_ms(w.get("min")), hi=_fmt_ms(w.get("max")),
                rss=f"{e['rss_mb']['median']:.1f}" if e.get("rss_mb") else "-",
                pss=f"{e['tree_pss_mb']['median']:.1f}" if e.get("tree_pss_mb") else "-",
                out=util.human_bytes(e.get("out_bytes")) if e.get("out_bytes") else "-",
                drift=_pct(e.get("drift_pct")) if e.get("n", 0) >= 5 else "-",
            ))
    lines += ["",
              "peak is the process's own VmHWM, sampled from exec to exit; tree pss is the",
              "sampled process-tree peak, shared pages split by mapping. No peak is a mean.",
              "`maxrss_mb` in the JSON is the same question through `wait4`, and carries this",
              "harness's own resident set as its floor.", ""]

    sized = [(g, v, e) for g in sorted(summary) if g != "vs_baseline"
             for v, e in sorted(summary[g].items()) if e.get("sizes")]
    if sized:
        lines += ["## artifacts", "",
                  "| group | variant | glob | bytes | files |", "|---|---|---|---:|---:|"]
        for g, v, e in sized:
            for pattern, sz in sorted(e["sizes"].items()):
                lines.append(f"| {g} | {v} | `{pattern}` | "
                             f"{util.human_bytes((sz.get('bytes') or {}).get('median'))} | "
                             f"{(sz.get('files') or {}).get('median')} |")
        lines.append("")

    incr = [(g, v, e) for g in sorted(summary) if g != "vs_baseline"
            for v, e in sorted(summary[g].items()) if e.get("incremental")]
    if incr:
        lines += ["## incremental cache", "",
                  "| group | variant | median wall | cache bytes | dep-graph bytes |",
                  "|---|---|---:|---:|---:|"]
        for g, v, e in incr:
            i = e["incremental"]
            lines.append(f"| {g} | {v} | {_fmt_ms((i.get('wall_ms') or {}).get('median'))} | "
                         f"{util.human_bytes(((i.get('cache_bytes') or {}).get('median')))} | "
                         f"{util.human_bytes(((i.get('dep_graph_bytes') or {}).get('median')))} |")
        lines.append(f"one cache across the reps: `{incr[0][2]['incremental'].get('dir')}`. "
                     "This is the dev-loop floor, not a cold build.")
        lines.append("")

    numbers = util.read_json(run.p("numbers.json"), {}) or {}
    tp = (numbers.get("probes") or {}).get("time_passes")
    if tp:
        lines += ["## compiler phases", "", "| pass | s |", "|---|---:|"]
        for p in tp["passes"][:15]:
            lines.append(f"| {p['pass']} | {p['seconds']:.3f} |")
        lines.append("")

    images = (numbers.get("probes") or {}).get("meta_stats") or {}
    if images:
        lines += ["## metadata image", "",
                  "| crate / variant | .rmeta bytes | section total | `mir` bytes | index bytes | `mir` % | sections |",
                  "|---|---:|---:|---:|---:|---:|---:|"]
        for group in sorted(images):
            t = images[group]
            lines.append(f"| `{group}` | {util.human_bytes(t.get('rmeta_bytes'))} | "
                         f"{util.human_bytes(t.get('total_bytes'))} | "
                         f"{util.human_bytes(t.get('mir_bytes'))} | "
                         f"{util.human_bytes(t.get('index_bytes'))} | "
                         f"{t.get('mir_share_pct')} | {t.get('section_count')} |")
        lines.append("")
        widest = max(images.values(), key=lambda t: t.get("total_bytes") or 0)
        if widest.get("sections"):
            lines += ["| section | bytes |", "|---|---:|"]
            for name, size in sorted(widest["sections"].items(), key=lambda kv: -kv[1]):
                lines.append(f"| `{name}` | {size} |")
            lines.append(f"section names and bytes as `-Zmeta-stats` printed them, "
                         f"for the widest image measured ({widest.get('rmeta_bytes')} B). "
                         f"`mir` is bodies; the rest is the index a dependent walks. "
                         f"-Zprint-codegen-stats-json is absent on stable 1.96, so no "
                         f"codegen-side split is recorded.")
            lines.append("")

    sp = (numbers.get("probes") or {}).get("self_profile")
    if sp and sp.get("queries"):
        lines += ["## self-profile, ranked by self time", "",
                  # The argument actually passed, not the directory it sits in.
                  f"`summarize summarize {sp.get('input', sp['dir'])}` "
                  f"({sp.get('input_kind', 'file')}) · {sp['count']} queries · {sp['output']}",
                  "", "| query | self s | % total | count |", "|---|---:|---:|---:|"]
        for q in sp["queries"][:15]:
            lines.append(f"| `{q['query']}` | {q['self_s']:.3f} | {q.get('pct') or 0:.1f} | "
                         f"{q.get('count') or '-'} |")
        lines.append("")
    elif sp and sp.get("error"):
        lines += ["## self-profile", "", f"not recorded: {sp['error']}", ""]

    failed = [r for r in run.samples
              if r.get("exit") not in (0, None) or r.get("status") in ("expect_failed", "probe_failed")]
    if failed:
        lines += ["## failures", ""]
        for r in failed[:20]:
            if r.get("fail"):
                lines.append(f"- {r['case']} rep {r['rep']}: {r['fail']}")
                continue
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
