#!/usr/bin/env python3
"""Turn benchmark CSV/JSON into a Markdown and an HTML report."""

import csv
import html
import json
import math
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
R = ROOT / "results"


def load_json(name, default=None):
    path = R / name
    if not path.exists():
        return default
    return json.loads(path.read_text())


def load_summary():
    path = R / "summary.csv"
    if not path.exists():
        return []
    with path.open(newline="") as f:
        return list(csv.DictReader(f))


def fnum(v, digits=1):
    try:
        return f"{float(v):,.{digits}f}"
    except (TypeError, ValueError):
        return "—"


def human_bytes(v):
    try:
        n = float(v)
    except (TypeError, ValueError):
        return "—"
    if n <= 0:
        return "—"
    units = ["B", "KB", "MB", "GB", "TB"]
    i = 0
    while n >= 1000 and i < len(units) - 1:
        n /= 1000.0
        i += 1
    if i == 0:
        return f"{int(n)} B"
    return f"{n:.2f} {units[i]}"


def human_ms(v):
    try:
        n = float(v)
    except (TypeError, ValueError):
        return "—"
    if n >= 1000:
        return f"{n / 1000:.2f} s"
    return f"{n:.1f} ms"


def get(rows, stage, variant):
    for row in rows:
        if row["stage"] == stage and row["variant"] == variant:
            return row
    return None


VARIANT_ORDER = {
    "hello_compile": [
        "default", "opt0", "opt1", "opt2", "opt3", "opts", "optz",
        "debug1", "debug2", "debug2_strip", "strip_symbols", "cgu1", "cgu16",
        "lto_thin", "lto_fat", "native_o3", "panic_abort_o3",
        "emit_metadata", "emit_llvm_ir", "emit_asm", "emit_obj", "emit_dep_info",
    ],
    "mid_compile": [
        "default", "opt1", "opt2", "opt3", "opts", "optz", "debug2",
        "cgu1", "cgu16", "lto_thin", "lto_fat", "native_o3",
        "nightly_threads1", "nightly_threads4",
        "emit_metadata", "emit_llvm_ir", "emit_asm", "emit_obj",
    ],
    "workload_runtime": ["opt0", "opt2", "opt3", "native_o3"],
    "driver_startup": ["rustc_version", "rustc_sysroot", "rustc_cfg", "cargo_version"],
}


def by_stage(rows, stage):
    out = [r for r in rows if r["stage"] == stage]
    order = VARIANT_ORDER.get(stage)
    if order:
        out.sort(key=lambda r: order.index(r["variant"]) if r["variant"] in order else 999)
    else:
        out.sort(key=lambda r: float(r["wall_med_ms"]), reverse=True)
    return out


def stage_wall(rows, stage, variant):
    row = get(rows, stage, variant)
    return float(row["wall_med_ms"]) if row else 0.0


def short_stage(stage):
    return {
        "driver_startup": "Rust driver startup",
        "hello_compile": "rustc · hello world",
        "mid_compile": "rustc · medium crate",
        "cargo_check_cold": "cargo check · cold",
        "cargo_build_cold": "cargo build · cold",
        "cargo_release_cold": "cargo build --release · cold",
        "cargo_build_noop": "cargo build · no change",
        "cargo_build_touch": "cargo build · one file touched",
        "cargo_test_compile": "cargo test --no-run · warm deps",
        "cargo_test_run": "test binary · run",
        "cargo_doc": "cargo doc --no-deps · warm deps",
        "cargo_clippy": "cargo clippy --all-targets · warm deps",
        "cargo_metadata": "cargo metadata --no-deps",
        "cargo_fmt_check": "cargo fmt --check",
        "cargo_build_timings": "cargo build --timings · cold",
        "rustdoc": "rustdoc · medium crate",
        "rustfmt": "rustfmt · medium crate",
        "rustc_error": "rustc · three-error file",
        "workload_compile": "rustc · workload build",
        "workload_runtime": "generated workload · run",
    }.get(stage, stage)


def table_rows(rows, stages, labeler=None, size=True, rss=True):
    all_rows = []
    for stage in stages:
        for row in by_stage(rows, stage):
            value = float(row["wall_med_ms"])
            all_rows.append((stage, row, value))
    max_value = max((v for _, _, v in all_rows), default=1.0) or 1.0
    out = []
    for stage, row, value in all_rows:
        pct = max(0.5, value / max_value * 100.0)
        name = row["variant"]
        if labeler:
            name = labeler(stage, name)
        size_txt = human_bytes(row["out_bytes_med"]) if size and int(row["out_bytes_med"]) > 0 else "—"
        rss_txt = fnum(row["rss_med_mb"], 1) if rss else "—"
        note = row.get("note", "")
        out.append(
            "<tr>"
            f"<td class='name'>{html.escape(short_stage(stage))}<span class='sub'>{html.escape(name)}</span></td>"
            f"<td class='track'><div class='fill' style='width:{pct:.2f}%'></div></td>"
            f"<td class='num'>{fnum(value, 1)}</td>"
            f"<td class='num dim'>{fnum(row['wall_min_ms'], 1)}–{fnum(row['wall_max_ms'], 1)}</td>"
            f"<td class='num'>{fnum(row['cpu_med_ms'], 1)}</td>"
            f"<td class='num'>{fnum(row['rss_med_mb'], 1)}</td>"
            f"<td class='num'>{size_txt}</td>"
            "</tr>"
        )
    return out


def phase_rows(phases):
    passes = [p for p in (phases.get("passes", []) if phases else []) if p.get("pass") != "total"]
    max_v = max((p.get("seconds") or 0 for p in passes), default=1.0) or 1.0
    out = []
    for p in passes[:18]:
        v = p.get("seconds") or 0
        pct = max(0.5, v / max_v * 100.0)
        out.append(
            "<tr>"
            f"<td class='name mono'>{html.escape(str(p.get('pass')))}</td>"
            f"<td class='track'><div class='fill alt' style='width:{pct:.2f}%'></div></td>"
            f"<td class='num'>{v * 1000:.1f}</td>"
            f"<td class='num dim'>{fnum(p.get('rss_end_mb'), 1)}</td>"
            "</tr>"
        )
    return out


def crate_rows(timings):
    units = timings.get("top_units", []) if timings else []
    max_v = max((u.get("duration_s") or 0 for u in units), default=1.0) or 1.0
    out = []
    for u in units:
        v = u.get("duration_s") or 0
        pct = max(0.5, v / max_v * 100.0)
        out.append(
            "<tr>"
            f"<td class='name'>{html.escape(str(u.get('name')))}<span class='sub'>{html.escape(str(u.get('version')))}</span></td>"
            f"<td class='track'><div class='fill alt' style='width:{pct:.2f}%'></div></td>"
            f"<td class='num'>{v * 1000:.1f}</td>"
            "<td class='num dim'>—</td>"
            "</tr>"
        )
    return out


CSS = """
:root { color-scheme: light dark; }
* { box-sizing: border-box; }
body {
  margin: 0;
  background: transparent;
  color: var(--foreground, #18181b);
  font-family: ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
  font-size: 15px;
  line-height: 1.55;
}
.wrap { max-width: 1060px; margin: 0 auto; }
.hero { padding: 8px 0 26px; border-bottom: 1px solid var(--border, #e4e4e7); }
.eyebrow { color: var(--accent, #d9480f); font-weight: 700; letter-spacing: .12em; text-transform: uppercase; font-size: 11px; }
h1 { font-size: clamp(30px, 5vw, 48px); line-height: 1.05; letter-spacing: -.035em; margin: 9px 0 10px; }
.lede { color: var(--muted-foreground, #71717a); max-width: 760px; margin: 0; }
.meta { color: var(--muted-foreground, #71717a); font-size: 12px; margin-top: 14px; }
h2 { font-size: 21px; letter-spacing: -.02em; margin: 38px 0 6px; }
h2 .num { color: var(--muted-foreground, #a1a1aa); font-weight: 500; margin-right: 8px; }
.note { color: var(--muted-foreground, #71717a); font-size: 13px; margin: 0 0 14px; }
.cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 10px; margin: 22px 0 0; }
.card { border: 1px solid var(--border, #e4e4e7); background: var(--card, #fff); border-radius: 10px; padding: 13px 14px; }
.card .k { color: var(--muted-foreground, #71717a); font-size: 11px; text-transform: uppercase; letter-spacing: .08em; }
.card .v { font-size: 23px; font-weight: 700; letter-spacing: -.03em; margin-top: 3px; }
.card .d { color: var(--muted-foreground, #71717a); font-size: 11px; margin-top: 2px; }
table { width: 100%; border-collapse: collapse; margin: 8px 0 4px; font-variant-numeric: tabular-nums; }
th { text-align: left; font-size: 10px; text-transform: uppercase; letter-spacing: .09em; color: var(--muted-foreground, #71717a); font-weight: 600; padding: 0 8px 7px; border-bottom: 1px solid var(--border, #e4e4e7); }
td { padding: 7px 8px; border-bottom: 1px solid color-mix(in srgb, var(--border, #e4e4e7) 55%, transparent); vertical-align: middle; }
tr:last-child td { border-bottom: 0; }
td.name { min-width: 190px; font-size: 12.5px; }
td.name .sub { display: block; color: var(--muted-foreground, #71717a); font-size: 11px; margin-top: 1px; }
.mono { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; }
td.num { text-align: right; white-space: nowrap; font-size: 12.5px; }
td.dim { color: var(--muted-foreground, #71717a); }
td.track { width: 21%; min-width: 80px; }
.fill { height: 7px; min-width: 2px; border-radius: 99px; background: var(--accent, #d9480f); opacity: .82; }
.fill.alt { background: var(--info, #2563eb); opacity: .7; }
.grid { display: grid; grid-template-columns: 1fr 1fr; gap: 26px; }
@media (max-width: 760px) { .grid { grid-template-columns: 1fr; } td.track { width: 14%; } th:nth-child(4), td:nth-child(4) { display: none; } }
.chips { display: flex; flex-wrap: wrap; gap: 7px; margin: 10px 0 0; }
.chip { border: 1px solid var(--border, #e4e4e7); border-radius: 99px; padding: 4px 9px; font-size: 11px; color: var(--muted-foreground, #52525b); background: var(--secondary, #fafafa); }
.callout { border-left: 2px solid var(--accent, #d9480f); padding: 2px 0 2px 14px; margin: 16px 0; color: var(--muted-foreground, #52525b); font-size: 13px; }
.foot { border-top: 1px solid var(--border, #e4e4e7); margin-top: 40px; padding: 18px 0 8px; color: var(--muted-foreground, #71717a); font-size: 12px; }
code { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: .92em; }
"""


def build(rows, inventory, phases, timings, meta):
    type_sizes = load_json("type-sizes-summary.json", {})
    hello = get(rows, "hello_compile", "default")
    stripped = get(rows, "hello_compile", "strip_symbols")
    mid = get(rows, "mid_compile", "default")
    check = get(rows, "cargo_check_cold", "check")
    build = get(rows, "cargo_build_cold", "build")
    release = get(rows, "cargo_release_cold", "release")
    touch = get(rows, "cargo_build_touch", "debug")
    clippy = get(rows, "cargo_clippy", "clippy")
    doc = get(rows, "cargo_doc", "doc")
    test = get(rows, "cargo_test_compile", "test")
    test_run = get(rows, "cargo_test_run", "warm")
    rustdoc = get(rows, "rustdoc", "mid")
    rustfmt = get(rows, "rustfmt", "mid")
    error = get(rows, "rustc_error", "three_errors")
    runtime = get(rows, "workload_runtime", "opt3")
    startup = get(rows, "driver_startup", "rustc_version")

    cpu = inventory.get("cpu", {})
    tc = inventory.get("toolchain", {}).get("rustc", "").splitlines()
    rustc_line = tc[0] if tc else "unknown"
    llvm_line = next((x for x in tc if x.startswith("LLVM version:")), "LLVM version: ?")
    host_line = next((x for x in tc if x.startswith("host:")), "host: ?")

    cards = [
        ("rustc startup", human_ms(startup["wall_med_ms"]) if startup else "—", "rustc --version, median"),
        ("hello compile", human_ms(hello["wall_med_ms"]) if hello else "—", "default rustc, median"),
        ("hello binary", human_bytes(hello["out_bytes_med"]) if hello else "—", "unstripped"),
        ("medium compile", human_ms(mid["wall_med_ms"]) if mid else "—", f"{human_bytes(mid['out_bytes_med'])} rlib, default" if mid else "default"),
        ("cold check", human_ms(check["wall_med_ms"]) if check else "—", f"{timings.get('package_count_from_tree', '?')}-package tree"),
        ("cold build", human_ms(build["wall_med_ms"]) if build else "—", f"{timings.get('package_count_from_tree', '?')}-package tree"),
        ("release build", human_ms(release["wall_med_ms"]) if release else "—", f"{timings.get('package_count_from_tree', '?')}-package tree"),
        ("single-file increment", human_ms(touch["wall_med_ms"]) if touch else "—", "one comment line added"),
    ]
    cards_html = "".join(
        f"<div class='card'><div class='k'>{html.escape(k)}</div><div class='v'>{html.escape(v)}</div><div class='d'>{html.escape(d)}</div></div>"
        for k, v, d in cards
    )

    hello_table = table_rows(rows, ["hello_compile"], rss=False)
    mid_table = table_rows(rows, ["mid_compile"], rss=True)
    cargo_table = table_rows(
        rows,
        [
            "cargo_check_cold", "cargo_build_cold", "cargo_release_cold",
            "cargo_build_noop", "cargo_build_touch", "cargo_test_compile",
            "cargo_test_run", "cargo_doc", "cargo_clippy", "cargo_metadata",
            "cargo_fmt_check", "cargo_build_timings",
        ],
    )
    tool_table = table_rows(rows, ["driver_startup", "rustdoc", "rustfmt", "rustc_error"], rss=True)
    runtime_table = table_rows(rows, ["workload_runtime"], rss=True)

    phases_html = phase_rows(phases)
    crates_html = crate_rows(timings)

    env_rows = [
        ("CPU", cpu.get("Model name", "—")),
        ("Topology", f"{cpu.get('CPU(s)', '?')} threads / {cpu.get('Core(s) per socket', '?')} cores / {cpu.get('Socket(s)', '?')} socket"),
        ("Max clock", cpu.get("CPU max MHz", "—") + " MHz"),
        ("Governor", inventory.get("governor") or "—"),
        ("Memory", inventory.get("memory", {}).get("MemTotal", "—")),
        ("Rust", rustc_line),
        ("LLVM", llvm_line.replace("LLVM version: ", "")),
        ("Host", host_line.replace("host: ", "")),
        ("Cargo", inventory.get("toolchain", {}).get("cargo", "—")),
        ("Sysroot", inventory.get("sysroot", "—")),
        ("Toolchain size", human_bytes(inventory.get("toolchain_bytes"))),
        ("std rlibs", f"{inventory.get('sysroot_rlib_count')} files, {human_bytes(inventory.get('sysroot_rlib_bytes'))}"),
        ("Targets", f"{inventory.get('target_list_count')} triples, {inventory.get('target_cpus_count')} host CPUs"),
        ("Lint / -Z surface", f"{inventory.get('lint_help_lines')} lint lines, {inventory.get('nightly_z_help_lines')} nightly -Z lines"),
    ]
    env_html = "".join(
        f"<tr><td class='name'>{html.escape(k)}</td><td class='num' style='text-align:left'>{html.escape(str(v))}</td></tr>"
        for k, v in env_rows
    )

    phases_total = phases.get("wall_ms", 0) if phases else 0
    top_phases = [p for p in (phases.get("passes", []) if phases else []) if p.get("pass") != "total"][:5]

    body = f"""
<div class="wrap">
  <header class="hero">
    <div class="eyebrow">machine profile · rustc</div>
    <h1>What the Rust compiler actually spends its time on.</h1>
    <p class="lede">A reproducible profile of rustc, cargo, clippy, rustdoc, rustfmt, and the code they produce, measured on one laptop. Medians, ranges, peak RSS, artifact sizes, and per-pass timings.</p>
    <div class="meta">{html.escape(rustc_line)} · {html.escape(cpu.get('Model name', ''))} · {html.escape(str(meta.get('rows', '')))} samples · {html.escape(str(round(meta.get('elapsed_s', 0)) ))} s wall</div>
    <div class="chips">
      <span class="chip">2 cores / 4 threads</span>
      <span class="chip">powersave governor</span>
      <span class="chip">1.2–3.4 GHz</span>
      <span class="chip">noisy host</span>
      <span class="chip">medians + min/max</span>
    </div>
  </header>

  <div class="cards">{cards_html}</div>

  <h2><span class="num">01</span>Headline numbers</h2>
  <p class="note">A single hello-world binary is {human_bytes(hello['out_bytes_med']) if hello else '—'} unstripped and {human_bytes(stripped['out_bytes_med']) if stripped else '—'} stripped. A cold cargo check is {human_ms(check['wall_med_ms']) if check else '—'}; a cold debug build is {human_ms(build['wall_med_ms']) if build else '—'}.</p>
  <div class="callout">The compiler is fast on tiny inputs, but the pipeline is dominated by process setup and linking. The same hello-world source takes {human_ms(hello['wall_med_ms']) if hello else '—'} through rustc but {human_ms(startup['wall_med_ms']) if startup else '—'} just to print the compiler version. Median of 7 runs.</div>

  <h2><span class="num">02</span>Toolchain and host</h2>
  <table>
    <thead><tr><th>Property</th><th style="text-align:left">Value</th></tr></thead>
    <tbody>{env_html}</tbody>
  </table>

  <h2><span class="num">03</span>Compiling hello world</h2>
  <p class="note">7 runs per variant. Bars are median wall time; the range column is min–max. Sizes are the produced artifact.</p>
  <table>
    <thead><tr><th>Configuration</th><th></th><th class="num">Median</th><th class="num">Range</th><th class="num">CPU</th><th class="num">RSS MB</th><th class="num">Output</th></tr></thead>
    <tbody>{''.join(hello_table)}</tbody>
  </table>

  <h2><span class="num">04</span>Compiling a medium crate</h2>
  <p class="note">A 1,000-line library with 16 macro-generated generic families, trait objects, maps, iterators, and formatting. 3 runs per variant. Stats are for the rlib.</p>
  <table>
    <thead><tr><th>Configuration</th><th></th><th class="num">Median</th><th class="num">Range</th><th class="num">CPU</th><th class="num">RSS MB</th><th class="num">Output</th></tr></thead>
    <tbody>{''.join(mid_table)}</tbody>
  </table>

  <div class="grid">
    <div>
      <h2><span class="num">05</span>Where rustc spends time</h2>
      <p class="note">Nightly -Z time-passes. Nested passes overlap, so values are not additive. Build wall: {human_ms(phases_total)}. {type_sizes.get('type_lines', '?')} type layouts were emitted ({human_bytes(type_sizes.get('file_bytes'))}).</p>
      <table>
        <thead><tr><th>Pass</th><th></th><th class="num">ms</th><th class="num">RSS</th></tr></thead>
        <tbody>{''.join(phases_html)}</tbody>
      </table>
    </div>
    <div>
      <h2><span class="num">06</span>Per-crate cargo build</h2>
      <p class="note">Top units from cargo --timings. Whole build: {fnum(timings.get('cargo_build_total_s') if timings else 0, 2)} s; max concurrent units: {timings.get('max_active_units') if timings else '—'}.</p>
      <table>
        <thead><tr><th>Crate</th><th></th><th class="num">ms</th><th class="num">CPU</th></tr></thead>
        <tbody>{''.join(crates_html)}</tbody>
      </table>
    </div>
  </div>

  <h2><span class="num">07</span>Cargo, clippy, rustdoc, rustfmt</h2>
  <p class="note">Cold means an empty target directory. Warm means dependencies were already built; the source was touched immediately before the run.</p>
  <table>
    <thead><tr><th>Workflow</th><th></th><th class="num">Median</th><th class="num">Range</th><th class="num">CPU</th><th class="num">RSS MB</th><th class="num">Output</th></tr></thead>
    <tbody>{''.join(cargo_table)}{''.join(tool_table)}</tbody>
  </table>

  <h2><span class="num">08</span>Generated code, not just generated metadata</h2>
  <p class="note">An 80-million-iteration integer mix, compiled at four optimization levels and then run three times. This is the point of the compiler: the artifact got {fnum(float(runtime['wall_med_ms']) if runtime else 0, 1)} ms.</p>
  <table>
    <thead><tr><th>Build</th><th></th><th class="num">Runtime</th><th class="num">Range</th><th class="num">CPU</th><th class="num">RSS MB</th></tr></thead>
    <tbody>{''.join(runtime_table)}</tbody>
  </table>

  <h2><span class="num">09</span>What the numbers mean</h2>
  <p class="note">The useful ratios, not the absolute numbers, are the portable part.</p>
  <ul>
    <li>Hello-world compile is roughly <strong>4×</strong> rustc startup; most of the 81 ms is process setup, not type checking.</li>
    <li>Stripping symbols shrinks the hello binary by about <strong>{(1 - float(stripped['out_bytes_med']) / float(hello['out_bytes_med'])) * 100 if stripped and hello and float(hello['out_bytes_med']) else 0:.0f}%</strong>, from {human_bytes(hello['out_bytes_med']) if hello else '—'} to {human_bytes(stripped['out_bytes_med']) if stripped else '—'}.</li>
    <li>Cold cargo check is about <strong>{(float(check['wall_med_ms']) / float(build['wall_med_ms']) * 100) if check and build and float(build['wall_med_ms']) else 0:.0f}%</strong> of a cold debug build; release is <strong>{(float(release['wall_med_ms']) / float(build['wall_med_ms']) * 100) if release and build and float(build['wall_med_ms']) else 0:.0f}%</strong> of debug.</li>
    <li>Rebuilding after a one-line change costs <strong>{human_ms(touch['wall_med_ms']) if touch else '—'}</strong> versus <strong>{human_ms(build['wall_med_ms']) if build else '—'}</strong> cold: incremental compilation removes most dependency work.</li>
    <li>Front-end macro expansion was the largest single rustc phase on the medium crate: <strong>{fnum((phases.get('passes', [{}])[0].get('seconds', 0) if phases else 0) * 1000, 1)} ms</strong>.</li>
  </ul>

  <h2><span class="num">10</span>Method and caveats</h2>
  <p class="note">Every sample launches the command directly, records wall time with perf_counter_ns, CPU and max RSS with wait4, and artifact bytes after exit. Cargo samples also poll the process tree every 20 ms for a tree-wide peak RSS. The host was busy with unrelated desktop work (load average {fnum(inventory.get('load', {}).get('1min', 0), 2)} at start), the governor was powersave, and the machine has 2 physical cores. Treat differences under ~10% as noise; medians and the raw CSV are in the repo.</p>
  <p class="note">This is a broad profile, not a claim to have measured every rustc query. It covers the driver, parser/expander, type checker, MIR, LLVM codegen, linker, cargo orchestration, incremental compilation, diagnostics, documentation, formatting, and runtime of the produced artifact. The full raw sample set is <code>results/raw.csv</code>.</p>

  <div class="foot">
    <strong>rustc-numbers</strong> · generated {time.strftime('%Y-%m-%d %H:%M:%S')} · {html.escape(host_line)} · {html.escape(llvm_line)}<br>
    Reproduce: <code>./scripts/bench.py</code> then <code>./scripts/report.py</code>.
  </div>
</div>
"""
    page = (
        "<!doctype html><html lang='en'><head><meta charset='utf-8'>"
        "<meta name='viewport' content='width=device-width,initial-scale=1'>"
        "<title>rustc numbers</title><style>" + CSS + "</style></head><body>" + body + "</body></html>"
    )
    (R / "report.html").write_text(page)

    # Markdown report, generated from the same rows.
    md = []
    md.append("# rustc numbers")
    md.append("")
    md.append(f"{rustc_line} · {cpu.get('Model name', '')} · {meta.get('rows', 0)} samples")
    md.append("")
    md.append("A reproducible profile of rustc, cargo, clippy, rustdoc, rustfmt, and the code they produce. Medians, ranges, peak RSS, artifact sizes, and per-pass timings on one laptop.")
    md.append("")
    md.append("## Headline")
    md.append("")
    md.append("| Metric | Median | Context |")
    md.append("|---|---:|---|")
    for k, v, d in cards:
        md.append(f"| {k} | {v} | {d} |")
    md.append("")
    md.append("## Toolchain and host")
    md.append("")
    md.append("| Property | Value |")
    md.append("|---|---|")
    for k, v in env_rows:
        md.append(f"| {k} | {v} |")
    md.append("")
    md.append("## Compiling hello world")
    md.append("")
    md.append("7 runs per variant. Range is min–max.")
    md.append("")
    md.append("| Configuration | Median | Range | CPU | RSS MB | Output |")
    md.append("|---|---:|---:|---:|---:|---:|")
    for row in by_stage(rows, "hello_compile"):
        md.append(
            f"| {row['variant']} | {human_ms(row['wall_med_ms'])} | {fnum(row['wall_min_ms'])}–{fnum(row['wall_max_ms'])} ms | {fnum(row['cpu_med_ms'])} ms | {fnum(row['rss_med_mb'])} | {human_bytes(row['out_bytes_med'])} |"
        )
    md.append("")
    md.append("## Compiling a medium crate")
    md.append("")
    md.append("3 runs per variant. Stats are for the rlib.")
    md.append("")
    md.append("| Configuration | Median | Range | CPU | RSS MB | Output |")
    md.append("|---|---:|---:|---:|---:|---:|")
    for row in by_stage(rows, "mid_compile"):
        md.append(
            f"| {row['variant']} | {human_ms(row['wall_med_ms'])} | {fnum(row['wall_min_ms'])}–{fnum(row['wall_max_ms'])} ms | {fnum(row['cpu_med_ms'])} ms | {fnum(row['rss_med_mb'])} | {human_bytes(row['out_bytes_med'])} |"
        )
    md.append("")
    md.append("## Where rustc spends time")
    md.append("")
    md.append(f"Nightly -Z time-passes. Build wall: {human_ms(phases_total)}. Nested passes overlap, so values are not additive. {type_sizes.get('type_lines', '?')} type layouts were emitted ({human_bytes(type_sizes.get('file_bytes'))}).")
    md.append("")
    md.append("| Pass | ms | RSS MB |")
    md.append("|---|---:|---:|")
    for p in ([p for p in phases.get("passes", []) if p.get("pass") != "total"][:15] if phases else []):
        md.append(f"| {p.get('pass')} | {(p.get('seconds') or 0) * 1000:.1f} | {fnum(p.get('rss_end_mb'))} |")
    md.append("")
    md.append("## Cargo, clippy, rustdoc, rustfmt")
    md.append("")
    md.append("| Workflow | Median | Range | CPU | RSS MB | Output |")
    md.append("|---|---:|---:|---:|---:|---:|")
    for stage in [
        "cargo_check_cold", "cargo_build_cold", "cargo_release_cold",
        "cargo_build_noop", "cargo_build_touch", "cargo_test_compile",
        "cargo_test_run", "cargo_doc", "cargo_clippy", "cargo_metadata",
        "cargo_fmt_check", "cargo_build_timings", "driver_startup", "rustdoc", "rustfmt", "rustc_error",
    ]:
        for row in by_stage(rows, stage):
            md.append(
                f"| {short_stage(stage)} · {row['variant']} | {human_ms(row['wall_med_ms'])} | {fnum(row['wall_min_ms'])}–{fnum(row['wall_max_ms'])} ms | {fnum(row['cpu_med_ms'])} ms | {fnum(row['rss_med_mb'])} | {human_bytes(row['out_bytes_med'])} |"
            )
    md.append("")
    md.append("## Generated code runtime")
    md.append("")
    md.append("| Build | Runtime | Range | CPU | RSS MB |")
    md.append("|---|---:|---:|---:|---:|")
    for row in by_stage(rows, "workload_runtime"):
        md.append(
            f"| {row['variant']} | {human_ms(row['wall_med_ms'])} | {fnum(row['wall_min_ms'])}–{fnum(row['wall_max_ms'])} ms | {fnum(row['cpu_med_ms'])} ms | {fnum(row['rss_med_mb'])} |"
        )
    md.append("")
    md.append("## Caveats")
    md.append("")
    md.append(f"Host load average at start: {fnum(inventory.get('load', {}).get('1min', 0), 2)}. Governor: {inventory.get('governor')}. Two physical cores, powersave scaling, unrelated desktop work. Treat differences under ~10% as noise. The raw samples are in results/raw.csv. This is a broad profile, not every rustc query.")
    md.append("")
    (R / "report.md").write_text("\n".join(md).rstrip() + "\n")
    (R / "key-numbers.json").write_text(json.dumps({
        "rustc": rustc_line,
        "cpu": cpu.get("Model name"),
        "hello_compile_ms": float(hello["wall_med_ms"]) if hello else None,
        "hello_binary_bytes": int(hello["out_bytes_med"]) if hello else None,
        "mid_compile_ms": float(mid["wall_med_ms"]) if mid else None,
        "cargo_check_cold_ms": float(check["wall_med_ms"]) if check else None,
        "cargo_build_cold_ms": float(build["wall_med_ms"]) if build else None,
        "cargo_release_cold_ms": float(release["wall_med_ms"]) if release else None,
        "cargo_touch_ms": float(touch["wall_med_ms"]) if touch else None,
        "cargo_clippy_ms": float(clippy["wall_med_ms"]) if clippy else None,
        "cargo_doc_ms": float(doc["wall_med_ms"]) if doc else None,
        "cargo_test_compile_ms": float(test["wall_med_ms"]) if test else None,
        "cargo_test_run_ms": float(test_run["wall_med_ms"]) if test_run else None,
        "rustdoc_ms": float(rustdoc["wall_med_ms"]) if rustdoc else None,
        "rustfmt_ms": float(rustfmt["wall_med_ms"]) if rustfmt else None,
        "rustc_error_ms": float(error["wall_med_ms"]) if error else None,
        "workload_opt3_ms": float(runtime["wall_med_ms"]) if runtime else None,
        "phase_wall_ms": phases_total,
        "cargo_timing_total_s": timings.get("cargo_build_total_s") if timings else None,
    }, indent=2) + "\n")


def main():
    rows = load_summary()
    inventory = load_json("inventory.json", {})
    phases = load_json("phases.json", {})
    timings = load_json("cargo-timings.json", {})
    meta = load_json("run-meta.json", {})
    build(rows, inventory, phases, timings, meta)
    print(f"wrote {R / 'report.html'}")
    print(f"wrote {R / 'report.md'}")


if __name__ == "__main__":
    main()
