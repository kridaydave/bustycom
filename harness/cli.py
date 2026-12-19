#!/usr/bin/env python3
"""busty - a profiling harness an agent drives.

Every command prints JSON to stdout unless --text is passed. Failures go to
stderr as {"error": ...} with a nonzero exit. Nothing prompts.

  busty doctor                      host, tools, load: can a number be claimed
  busty plans [--json]              list plans
  busty plan <name|file>            expand a plan without running it
  busty run --plan full --budget-s 900
  busty runs                        list runs
  busty show <run>                  manifest + summary
  busty query <run> [--where k=v]   rows from samples.jsonl
  busty stats <run> [--group g]     distributions, CI, noise floor, MDE
  busty compare <a> <b>             verdicts between two runs
  busty report <run> [--format md]
  busty baseline save <run> [--name n] | busty baseline list | busty baseline show <n>
  busty bench --plan <p> --vs <q>   interleave one command under two conditions
"""

import argparse
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_PARSER = None
sys.path.insert(0, ROOT)

from harness.core import cases as cases_mod          # noqa: E402
from harness.core import exec as ex                  # noqa: E402
from harness.core import host, plan as plan_mod      # noqa: E402
from harness.core import report as report_mod        # noqa: E402
from harness.core import runner, stats, util         # noqa: E402
from harness.core.store import Store, slugify        # noqa: E402

TOOLS = {"rustc": ["rustc", "-vV"], "cargo": ["cargo", "-V"], "clippy": ["cargo", "clippy", "-V"],
         "rustdoc": ["rustdoc", "--version"], "rustfmt": ["rustfmt", "--version"]}


def store() -> Store:
    return Store(os.environ.get("BUSTY_DIR") or os.path.join(ROOT, "runs"))


def load_plan(name: str):
    """A plan problem is bad input: one JSON object on stdout, exit 2."""
    try:
        return plan_mod.load(name, ROOT)
    except SystemExit as exc:
        if isinstance(exc.code, str):
            fail(exc.code, 2)
        raise


def emit(obj, text_fn, args):
    if getattr(args, "text", False):
        print(text_fn(obj))
    else:
        json.dump(obj, sys.stdout, indent=None if getattr(args, "compact", False) else 2)
        sys.stdout.write("\n")


def fail(msg: str, code: int = 2):
    json.dump({"error": msg}, sys.stdout)
    sys.stdout.write("\n")
    sys.exit(code)


def env_pairs(values):
    """`--env K=V` pairs. A value with no `=` is bad input, not a `ValueError`:
    one JSON object on stdout and exit 2, the same as every other bad argument."""
    pairs = {}
    for value in values:
        key, sep, val = value.partition("=")
        if not sep or not key:
            fail(f"--env wants K=V, got '{value}'")
        pairs[key] = val
    return pairs


# --- commands ---------------------------------------------------------------


def cmd_doctor(args):
    h = host.host_info()
    n = host.noise(args.load_threshold)
    tools = {}
    for name, cmd in TOOLS.items():
        code, out = ex.run_quick(cmd, timeout=30)
        tools[name] = {"ok": code == 0, "version": out.splitlines()[0] if out else ""}
    nightly = ex.run_quick(["rustc", "+nightly", "-V"], timeout=30)
    tools["nightly"] = {"ok": nightly[0] == 0, "version": nightly[1].splitlines()[0] if nightly[1] else ""}
    optimizers = {t: ex.run_quick([t, "--version"], timeout=10)[0] == 0
                  for t in ("perf", "hyperfine", "valgrind", "heaptrack", "bpftrace", "strace")}
    out = {
        "host": h, "noise": n, "tools": tools, "profilers": optimizers,
        "can_claim_differences": n["claimable"],
        "advice": [
            ("close other work; load is above half of the threads" if not n["claimable"]
             else "host is quiet; medians over >=5 interleaved reps are claimable"),
            "interleaved plans pair samples one-to-one, so drift cancels between variants",
            "report the median, the range, and the noise flags with any number you ship",
        ],
        "results_dir": store().runs,
    }
    emit(out, _doctor_text, args)


def _doctor_text(d):
    lines = [f"host      {d['host']['cpu'].get('Model name', '?')} · {d['host']['threads']} threads"
             f" · {d['host']['rustc']} · kernel {d['host']['kernel']}",
             f"noise     {d['noise']['level']} (load {d['noise']['load']['load1']})"
             f" → can_claim_differences={d['can_claim_differences']}"]
    lines += [f"  flag    {f}" for f in d["noise"]["flags"]]
    pages = d["host"].get("hugepages") or {}
    alloc = d["host"].get("alloc") or {}
    steps = " ".join("%dMB→%dkB" % (s["mb"], s["hwm_added_kb"]) for s in alloc.get("steps") or [])
    lines += [f"pages     thp {pages.get('enabled', '?')} (defrag {pages.get('defrag', '?')})"
              f"{f' · alloc {steps}' if steps else ''}"]
    lines += [f"tool      {k:<8} {'ok' if v['ok'] else 'missing'}  {v['version']}"
              for k, v in d["tools"].items()]
    lines += [f"profiler  {k:<10} {'yes' if v else 'no'}" for k, v in d["profilers"].items()]
    lines += [f"runs      {d['results_dir']}"]
    return "\n".join(lines)


def cmd_plans(args):
    out = []
    for name in sorted(plan_mod.BUILTINS):
        p = load_plan(name)
        out.append({"name": name, "cases": len(p.cases), "order": p.order,
                    "estimate_s": p.estimate_s(), "notes": p.notes})
    emit({"plans": out, "custom": "pass any .json plan path to --plan"},
         lambda d: "\n".join(f"{p['name']:<10} {p['cases']:>3} cases  ~{p['estimate_s']:>6}s  "
                             f"[{p['order']}] {p['notes']}" for p in d["plans"]), args)


def cmd_plan(args):
    p = load_plan(args.name)
    emit(p.to_json(), lambda d: json.dumps(d, indent=2), args)


def cmd_run(args):
    st = store()
    p = load_plan(args.plan)
    if args.only:
        wanted = set(args.only.split(","))
        p.cases = [c for c in p.cases if c.group in wanted or c.id in wanted]
        if not p.cases:
            fail(f"no cases match --only {args.only}")
    if args.reps:
        for c in p.cases:
            c.reps = args.reps
    progress = (lambda m: print(m, file=sys.stderr, flush=True)) if args.progress else None
    result = runner.execute(
        p, st, reps=args.reps, budget_s=args.budget_s, order=args.order,
        baseline=args.baseline, noise_threshold=args.load_threshold,
        fail_fast=args.fail_fast, inventory=args.inventory, capture=args.capture,
        log=progress, env_extra=env_pairs(args.env),
    )
    emit(result.to_json(), lambda r: open(r["path"] + "/report.md").read(), args)
    sys.exit(0 if result.status == "completed" else 3)


def cmd_runs(args):
    emit({"runs": store().list_runs()}, lambda d: "\n".join(
        f"{r['run']}  {r['status'] or '-':<20} {r['plan'] or '-'}" for r in d["runs"]), args)


def cmd_show(args):
    run = store().load(args.run)
    meta = util.read_json(run.p("run.json"), {})
    summary = util.read_json(run.p("summary.json"), {})
    meta["path"] = run.path
    meta["summary"] = summary
    meta["numbers"] = util.read_json(run.p("numbers.json"), {}) if args.numbers else None
    emit(meta, lambda d: open(os.path.join(d["path"], "report.md")).read(), args)


def _samples(run_id):
    return store().load(run_id).samples


def cmd_query(args):
    rows = _samples(args.run)
    for clause in args.where:
        key, _, val = clause.partition("=")
        rows = [r for r in rows if str(r.get(key)) == val]
    if args.group:
        groups = set(args.group.split(","))
        rows = [r for r in rows if r["group"] in groups]
    if args.field:
        fields = args.field.split(",")
        rows = [{f: r.get(f) for f in fields} for r in rows]
    emit({"rows": rows, "count": len(rows)},
         lambda d: "\n".join(json.dumps(r) for r in d["rows"]), args)


def cmd_stats(args):
    run = store().load(args.run)
    summary = util.read_json(run.p("summary.json"), {}) or {}
    groups = args.group.split(",") if args.group else [g for g in summary if g != "vs_baseline"]
    out = {"run": run.name, "noise": (util.read_json(run.p("run.json"), {}) or {}).get("noise_end"),
           "groups": {}}
    for g in groups:
        if g not in summary:
            continue
        variants = summary[g]
        entry = {"variants": {}}
        for v, e in variants.items():
            samples = e.get("wall_ms_samples") or []
            d = {"n": e.get("n"), "median_ms": (e.get("wall_ms") or {}).get("median"),
                 "range_ms": [(e.get("wall_ms") or {}).get("min"), (e.get("wall_ms") or {}).get("max")],
                 "cv": (e.get("wall_ms") or {}).get("cv"), "ci95_ms": e.get("wall_ci95"),
                 "drift_pct": e.get("drift_pct"), "outliers": e.get("outliers"),
                 "rss_mb": (e.get("rss_mb") or {}).get("median"),
                 "tree_pss_mb": (e.get("tree_pss_mb") or {}).get("median"),
                 "sizes": {p: (sz.get("bytes") or {}).get("median")
                           for p, sz in (e.get("sizes") or {}).items()} or None,
                 "incremental": ({"cache_bytes": (e["incremental"].get("cache_bytes") or {}).get("median"),
                                  "dep_graph_bytes": (e["incremental"].get("dep_graph_bytes") or {}).get("median")}
                                 if e.get("incremental") else None),
                 "out_bytes": e.get("out_bytes"),
                 "mde_ms": round(stats.mde((e.get("wall_ms") or {}).get("sd") or 0, len(samples)), 3)}
            entry["variants"][v] = d
        names = list(variants)
        if len(names) >= 2:
            base = args.base if args.base in variants else names[0]
            entry["vs"] = {v: stats.compare(variants[v]["wall_ms_samples"],
                                            variants[base]["wall_ms_samples"],
                                            seed=runner.hash_key(g + v))
                           for v in names if v != base}
            entry["base"] = base
        out["groups"][g] = entry
    emit(out, _stats_text, args)


def _stats_text(d):
    lines = [f"run {d['run']}"]
    if d.get("noise"):
        lines.append(f"noise {d['noise'].get('level')} "
                     f"(load {d['noise'].get('load', {}).get('load1')}); "
                     f"claimable={d['noise'].get('claimable')}")
    for g, e in d["groups"].items():
        lines.append(f"\n{g} (base {e.get('base', '-')})")
        for v, s in e["variants"].items():
            ci = s.get("ci95_ms") or {}
            span = (f"{util.human_ms(ci['lo'])}-{util.human_ms(ci['hi'])}" if ci else "-")
            drift = "-" if s.get("drift_pct") is None else f"{s['drift_pct']:+.1f}%"
            lines.append(f"  {v:<16} n={s['n']:<3} med={util.human_ms(s['median_ms'] or 0):>10}"
                         f"  ci95 {span:<17} cv={s['cv']:.3f}  drift={drift}")
        for v, c in (e.get("vs") or {}).items():
            caution = "  [caution: smaller than noise]" if c.get("caution") else ""
            lines.append(f"  {v} vs {e['base']}: {c['verdict']} {c.get('delta_pct')}% "
                         f"ci={[round(x, 2) for x in c.get('ci95') or []]} "
                         f"noise_floor={c.get('noise_floor_abs')}{caution}")
    return "\n".join(lines)


def cmd_compare(args):
    a = store().load(args.a)
    b = store().load(args.b)
    sa = util.read_json(a.p("summary.json"), {}) or {}
    sb = util.read_json(b.p("summary.json"), {}) or {}
    deltas = {}
    for g in sorted(set(sa) & set(sb)):
        if g == "vs_baseline":
            continue
        for v in sorted(set(sa[g]) & set(sb[g])):
            x = sa[g][v].get("wall_ms_samples") or []
            y = sb[g][v].get("wall_ms_samples") or []
            if not x or not y:
                continue
            c = stats.compare(y, x, seed=runner.hash_key(g + v))
            c["run_a_median_ms"] = sa[g][v]["wall_ms"]["median"]
            c["run_b_median_ms"] = sb[g][v]["wall_ms"]["median"]
            deltas[f"{g}/{v}"] = c
    summary = {"a": a.name, "b": b.name,
               "regressions": [k for k, c in deltas.items() if c["verdict"] == "slower"],
               "improvements": [k for k, c in deltas.items() if c["verdict"] == "faster"],
               "unchanged": [k for k, c in deltas.items() if c["verdict"] == "no_measurable_difference"],
               "deltas": deltas}
    emit(summary, lambda d: "\n".join(
        [f"a={d['a']}  b={d['b']}",
         f"regressions {len(d['regressions'])}, improvements {len(d['improvements'])}, "
         f"unchanged {len(d['unchanged'])}"] +
        [f"  {k:<28} {c['verdict']:<26} {c.get('delta_pct')}%  ci={c.get('ci95')}"
         for k, c in d["deltas"].items()]), args)


def cmd_report(args):
    run = store().load(args.run)
    path = run.p("report.md")
    if not os.path.exists(path):
        summary = util.read_json(run.p("summary.json"), {}) or {}
        report_mod.write_report(run, summary, _placeholder_plan(run))
    emit({"run": run.name, "path": path, "markdown": open(path).read()},
         lambda d: d["markdown"], args)


class _placeholder_plan:
    def __init__(self, run):
        meta = util.read_json(run.p("run.json"), {}) or {}
        self.name = meta.get("plan", "?")
        self.source = meta.get("plan_source", "")


def cmd_baseline(args):
    st = store()
    if args.action == "list":
        names = sorted(f[:-5] for f in os.listdir(st.baselines) if f.endswith(".json")) \
            if os.path.isdir(st.baselines) else []
        emit({"baselines": names}, lambda d: "\n".join(d["baselines"]), args)
    elif args.action == "show":
        data = st.load_baseline(args.name)
        if data is None:
            fail(f"no baseline {args.name!r}")
        emit(data, lambda d: json.dumps(d, indent=2), args)
    else:
        run = st.load(args.name)
        summary = util.read_json(run.p("summary.json"), {}) or {}
        groups = {}
        for g, vs in summary.items():
            if g == "vs_baseline":
                continue
            for v, e in vs.items():
                groups.setdefault(g, {})[v] = {
                    "median": (e.get("wall_ms") or {}).get("median"),
                    "wall_ms": e.get("wall_ms_samples"), "n": e.get("n"),
                }
        payload = {"name": args.as_name or run.name, "run": run.name,
                   "captured": util.iso(), "host": host.canonical(host.host_info()),
                   "groups": groups}
        path = st.save_baseline(payload["name"], payload)
        emit({"saved": path, "name": payload["name"], "groups": len(groups)},
             lambda d: d["saved"], args)


def cmd_bench(args):
    a = load_plan(args.plan)
    b = load_plan(args.vs)
    if len(a.cases) != 1 or len(b.cases) != 1:
        fail("bench needs exactly one case per plan; use run for full plans")
    pa, pb = a.cases[0], b.cases[0]
    merged = [
        {"group": "ab", "variant": slugify(a.name), "run": pa.run_cmd, "reps": pa.reps,
         "warmup": pa.warmup, "env": pa.env, "cwd": pa.cwd, "timeout_s": pa.timeout_s},
        {"group": "ab", "variant": slugify(b.name), "run": pb.run_cmd, "reps": pb.reps,
         "warmup": pb.warmup, "env": pb.env, "cwd": pb.cwd, "timeout_s": pb.timeout_s},
    ]
    p = plan_mod.Plan({"name": f"ab-{a.name}-vs-{b.name}", "slug": "ab", "order": "interleaved",
                       "cases": merged}, ROOT, "inline").build()
    result = runner.execute(p, store(), budget_s=args.budget_s, noise_threshold=args.load_threshold,
                            log=(lambda m: print(m, file=sys.stderr, flush=True)) if args.progress else None)
    names = [c.variant for c in p.cases]
    cmp = stats.compare(result.summary["ab"][names[1]]["wall_ms_samples"],
                        result.summary["ab"][names[0]]["wall_ms_samples"], seed=1)
    out = {"run": result.run.name, "a": names[0], "b": names[1], "verdict": cmp,
           "a_median_ms": result.summary["ab"][names[0]]["wall_ms"]["median"],
           "b_median_ms": result.summary["ab"][names[1]]["wall_ms"]["median"],
           "noise": result.run.meta.get("noise_end")}
    emit(out, lambda d: f"{d['a']} → {d['b']}: {d['verdict']['verdict']} "
                        f"{d['verdict'].get('delta_pct')}% ci={d['verdict'].get('ci95')} "
                        f"({util.human_ms(d['a_median_ms'])} → {util.human_ms(d['b_median_ms'])})", args)


def cmd_help(args):
    import argparse
    ap = _PARSER
    subs = {}
    for action in ap._subparsers._group_actions:
        for name, sp in action.choices.items():
            opts = []
            for o in sp._actions:
                if o.dest in ("help", "text", "compact"):
                    continue
                opts.append({"flag": (o.option_strings or [o.dest])[0],
                             "dest": o.dest,
                             "required": bool(getattr(o, "required", False)),
                             "default": o.default if isinstance(o.default, (str, int, float, bool, type(None))) else None,
                             "help": o.help or ""})
            subs[name] = {"usage": sp.format_usage().strip(),
                          "description": sp.description or sp.prog,
                          "options": opts}
    out = {
        "tool": "busty",
        "purpose": "measure and compare command, compiler, and build performance; numbers an agent can defend",
        "output": "one JSON object on stdout; --text switches to a human table; --compact removes indentation",
        "exit_codes": {"0": "ok; plan finished (individual case failures are recorded, not fatal)",
                       "2": "bad input or plan problem; stdout carries {\"error\": ...}",
                       "3": "wall budget exhausted; check counts.skipped",
                       "130": "interrupted"},
        "commands": subs,
        "examples": [
            "./busty doctor",
            "./busty run --plan compile --budget-s 900",
            "./busty stats latest --group hello",
            "./busty compare <run-a> <run-b>",
            "./busty baseline save latest --as main",
        ],
    }
    emit(out, lambda d: json.dumps(d, indent=2), args)


def selftest_detail(test, trace):
    """A failing check, named and said: the test's id and the last line of its traceback.

    The id alone names the check and not the failure, and a CI lane has only this string:
    `scripts/gate_lanes.sh` prints the aggregate and never a traceback, so a test whose
    detail stops at its id cannot be debugged from the log that reported it. The last
    non-empty line of a unittest traceback is the exception and its message, which is the
    assertion the check is about.
    """
    said = [line.strip() for line in trace.splitlines() if line.strip()]
    return f"{test}: {said[-1]}" if said else str(test)


def cmd_selftest(args):
    import unittest
    suite = unittest.defaultTestLoader.discover(os.path.join(ROOT, "harness", "tests"))
    result = unittest.TextTestRunner(stream=open(os.devnull, "w"), verbosity=0).run(suite)
    # A skip is a check that does not run, so the aggregate names every one and the
    # sentence it refused for. A harness test that reads the host -- an image's
    # resident pages, a child's high-water mark -- skips only when that host is busy
    # under the harness's own bar, and "1021 tests, ok" alone is indistinguishable
    # from a run where nothing was refused.
    out = {"ran": result.testsRun, "failures": len(result.failures),
           "errors": len(result.errors), "skipped": len(result.skipped),
           "refused": [f"{test}: {why}" for test, why in result.skipped],
           "ok": result.wasSuccessful(),
           "detail": [selftest_detail(t, trace)
                      for t, trace in result.failures + result.errors]}
    emit(out, lambda d: f"{d['ran']} tests, {d['skipped']} skipped, {d['failures']} failures, "
         f"{d['errors']} errors"
         + "".join("\nrefused: " + r for r in d["refused"])
         + ("" if d["ok"] else "\n" + "\n".join(d["detail"])), args)
    sys.exit(0 if result.wasSuccessful() else 2)


# --- argument parsing -------------------------------------------------------


class Once(argparse.Action):
    """--text or --json, whichever comes last; they are the same switch."""

    def __call__(self, parser, ns, values, option_string=None):
        setattr(ns, "text", option_string == "--text")


def main(argv=None):
    global _PARSER
    util.ensure_tool_path()
    ap = argparse.ArgumentParser(prog="busty", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dir", help="results root (default $BUSTY_DIR or ./runs)")
    ap.add_argument("--text", action=Once, nargs=0, dest="text", help="human output")
    ap.add_argument("--json", action=Once, nargs=0, dest="text", help="json output (default)")
    ap.add_argument("--compact", action="store_true", help="one line of json")
    sub = ap.add_subparsers(dest="cmd", required=True)

    def add(name, fn, *args, **kw):
        s = sub.add_parser(name, help=kw.pop("help", None))
        s.add_argument("--text", action=Once, nargs=0, dest="text")
        s.add_argument("--json", action=Once, nargs=0, dest="text")
        s.add_argument("--compact", action="store_true")
        s.set_defaults(fn=fn)
        return s

    s = add("doctor", cmd_doctor, help="host, tools, load")
    s.add_argument("--load-threshold", type=float, default=0.5)

    add("help", cmd_help, help="machine-readable command schema")
    add("selftest", cmd_selftest, help="run the harness self-checks")
    add("plans", cmd_plans, help="list plans")
    s = add("plan", cmd_plan, help="expand a plan")
    s.add_argument("name")

    s = add("run", cmd_run, help="run a plan unattended")
    s.add_argument("--plan", default="quick")
    s.add_argument("--budget-s", type=float, default=900)
    s.add_argument("--reps", type=int)
    s.add_argument("--order", choices=["interleaved", "sequential"])
    s.add_argument("--only")
    s.add_argument("--baseline")
    s.add_argument("--fail-fast", action="store_true")
    s.add_argument("--inventory", action="store_true")
    s.add_argument("--capture", type=int, default=0)
    s.add_argument("--load-threshold", type=float, default=0.5)
    s.add_argument("--env", action="append", default=[], metavar="K=V")
    s.add_argument("--progress", action="store_true")

    add("runs", cmd_runs, help="list runs")
    s = add("show", cmd_show, help="manifest + summary of a run")
    s.add_argument("run", nargs="?", default="latest")
    s.add_argument("--numbers", action="store_true")

    s = add("query", cmd_query, help="row-level queries")
    s.add_argument("run", nargs="?", default="latest")
    s.add_argument("--where", action="append", default=[], metavar="KEY=VALUE")
    s.add_argument("--group")
    s.add_argument("--field")

    s = add("stats", cmd_stats, help="distributions and within-run verdicts")
    s.add_argument("run", nargs="?", default="latest")
    s.add_argument("--group")
    s.add_argument("--base")

    s = add("compare", cmd_compare, help="verdicts between two runs")
    s.add_argument("a")
    s.add_argument("b")

    s = add("report", cmd_report, help="markdown for a run")
    s.add_argument("run", nargs="?", default="latest")
    s.add_argument("--format", default="md")

    s = add("baseline", cmd_baseline, help="save/list/show baselines")
    s.add_argument("action", choices=["save", "list", "show"])
    s.add_argument("name", nargs="?")
    s.add_argument("--as", dest="as_name")

    s = add("bench", cmd_bench, help="A/B one command under two plans")
    s.add_argument("--plan", required=True)
    s.add_argument("--vs", required=True)
    s.add_argument("--budget-s", type=float, default=600)
    s.add_argument("--load-threshold", type=float, default=0.5)
    s.add_argument("--progress", action="store_true")

    _PARSER = ap
    args = ap.parse_args(argv)
    if args.dir:
        os.environ["BUSTY_DIR"] = args.dir
    try:
        args.fn(args)
    except SystemExit:
        raise
    except KeyboardInterrupt:
        fail("interrupted", 130)


if __name__ == "__main__":
    main()
