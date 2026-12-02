"""Run a plan start to finish without asking anything.

Contract: every scheduled case gets a row (measured, skipped, or failed); the
run directory is written even when cases fail; the process exits 0 when the run
is complete regardless of individual failures, 3 when the budget ran out.
"""

import os
import signal
import statistics
import time

from . import exec as ex
from . import host, probes, stats, util
from .store import Store


class RunResult:
    def __init__(self, run, status, counts, elapsed_s, summary):
        self.run, self.status, self.counts = run, status, counts
        self.elapsed_s, self.summary = elapsed_s, summary

    def to_json(self) -> dict:
        return {"run": self.run.name, "path": self.run.path, "status": self.status,
                "elapsed_s": round(self.elapsed_s, 2), "counts": self.counts,
                "plan": self.run.meta.get("plan"), "budget_s": self.run.meta.get("budget_s"),
                "noise": self.run.meta.get("noise_end"),
                "groups": self.summary}


def execute(plan, store: Store, *, slug=None, reps=None, budget_s=900, order=None,
            baseline=None, noise_threshold=0.5, fail_fast=False, inventory=False,
            capture=0, log=None, env_extra=None) -> RunResult:
    log = log or (lambda msg: None)
    run = store.new_run(slug or plan.slug)
    run.lock()
    started = time.time()
    noise_start = host.noise(noise_threshold)
    run.meta = {
        "run": run.name, "plan": plan.name, "plan_source": plan.source,
        "started": util.iso(started), "status": "running",
        "budget_s": budget_s, "order": order or plan.order,
        "noise_start": noise_start, "noise_end": None,
        "host": host.host_info(), "git": _git(),
        "reps_override": reps, "baseline": baseline,
        "case_count": len(plan.cases), "scheduled": len(plan.schedule()),
    }
    run.write_meta()

    numbers = {"inventory": None, "probes": {}}
    want_inventory = inventory or bool(plan.data.get("inventory")) or \
        any(c.kind == "probe" for c in plan.cases)
    if want_inventory:
        log("inventory")
        numbers["inventory"] = probes.inventory(plan.root)
    util.write_json(run.p("numbers.json"), numbers)

    order = order or plan.order
    scheduled = plan.schedule() if order == plan.order else _reschedule(plan, order)
    counts = {"measured": 0, "failed": 0, "skipped": 0, "warmup": 0}
    durations = {}
    status = "completed"
    stopping = {"flag": False}

    def _stop(signum, frame):
        stopping["flag"] = True

    previous = {s: signal.signal(s, _stop) for s in (signal.SIGTERM, signal.SIGINT)}

    # A profile case compiles its binary once, unmeasured, then times the binary.
    built = {}
    for case in plan.cases:
        if case.kind != "profile":
            continue
        log(f"build {case.id}")
        res = ex.run(case.profile, cwd=_cwd(case, plan.root), env=_env(case, env_extra),
                     timeout=case.timeout_s * 3)
        built[case.id] = res["exit"] == 0
        if not built[case.id]:
            run.artifact(os.path.join(case.id.replace("/", "_"), "build.err"),
                         res.get("stderr_head", ""))
            log(f"build failed {case.id}")

    # Warmup pass, once per case, before any measured sample.
    for case in plan.cases:
        for _ in range(case.warmup):
            if _remaining(started, budget_s) <= 0:
                break
            _prepare(case, plan.root, env_extra)
            res = ex.run(case.run_cmd, cwd=_cwd(case, plan.root), env=_env(case, env_extra),
                         timeout=case.timeout_s, monitor_tree=False, capture_head=0)
            counts["warmup"] += 1
            log(f"warmup {case.id} exit={res['exit']}")

    for case, rep in scheduled:
        if stopping["flag"]:
            status = "interrupted"
            counts["skipped"] += 1
            run.add_sample(_row(run, case, rep, {"status": "skipped"}, 0))
            continue
        remaining = _remaining(started, budget_s)
        est = min(durations.get(case.id, 2.0) * 1.5, 30.0)
        if remaining <= max(est, 0.5):
            counts["skipped"] += 1
            run.add_sample(_row(run, case, rep, {"status": "skipped"}, 0))
            status = "budget_exhausted"
            continue
        if case.kind == "profile" and not built.get(case.id, True):
            counts["failed"] += 1
            run.add_sample(_row(run, case, rep, {"status": "build_failed", "exit": 1}, 0))
            continue
        _prepare(case, plan.root, env_extra)
        capture_n = capture or (65000 if case.kind == "probe" else max(case.capture, 4096))
        t0 = time.time()
        res = ex.run(case.run_cmd, cwd=_cwd(case, plan.root), env=_env(case, env_extra),
                     timeout=case.timeout_s,
                     monitor_tree=case.monitor_tree, capture_head=capture_n)
        elapsed = time.time() - t0
        durations[case.id] = (durations.get(case.id, elapsed) + elapsed) / 2 \
            if case.id in durations else elapsed
        out_bytes = _out_bytes(case, plan.root)
        row = _row(run, case, rep, res, out_bytes)
        if case.kind == "probe":
            _probe(case, res, run, numbers)
        if capture_n and (capture or res["exit"] != 0 or case.capture):
            _artifacts(case, rep, res, run)
        run.add_sample(row)
        counts["measured"] += 1
        if res["exit"] != 0 and (res["exit"] or 0) < 0 and stopping["flag"]:
            counts["skipped"] += 1
            run.add_sample(_row(run, case, rep, {"status": "interrupted"}, started))
            continue
        if res["exit"] != 0:
            counts["failed"] += 1
            log(f"failed {case.id} rep {rep + 1}: exit {res['exit']}")
            if fail_fast:
                status = "failed"
                break
        log(f"{case.group}/{case.variant} #{rep + 1} {util.human_ms(res['wall_ms'])}")

    util.write_json(run.p("numbers.json"), numbers)
    summary = summarize(run.samples)
    if baseline:
        summary = attach_baseline(store, summary, baseline)
    util.write_json(run.p("summary.json"), summary)
    for sig, handler in previous.items():
        signal.signal(sig, handler)
    run.meta.update({
        "status": status, "finished": util.iso(), "elapsed_s": round(time.time() - started, 2),
        "counts": counts, "noise_end": host.noise(noise_threshold),
    })
    from .report import write_report
    write_report(run, summary, plan)
    run.finish()
    return RunResult(run, status, counts, time.time() - started, summary)


def _reschedule(plan, order):
    from .cases import schedule
    return schedule(plan.cases, order)


def _remaining(started, budget_s) -> float:
    if budget_s is None or budget_s <= 0:
        return float("inf")
    return budget_s - (time.time() - started)


def _cwd(case, root: str) -> str:
    return os.path.join(root, case.cwd) if not os.path.isabs(case.cwd) else case.cwd


def _env(case, extra):
    env = dict(os.environ)
    env.update({"LC_ALL": "C", "LANG": "C", "CARGO_TERM_COLOR": "never",
                "RUST_BACKTRACE": "0", "RUSTC_WRAPPER": ""})
    env.update(case.env)
    env.update(extra or {})
    return env


def _prepare(case, root: str, extra):
    for path in case.binaries:
        parent = os.path.dirname(path if os.path.isabs(path) else os.path.join(root, path))
        if parent:
            os.makedirs(parent, exist_ok=True)
    for cmd in case.pre:
        ex.run(cmd, cwd=_cwd(case, root), env=_env(case, extra), timeout=case.timeout_s)


def _row(run, case, rep, res, out_bytes) -> dict:
    return {
        "run": run.name, "group": case.group, "variant": case.variant, "case": case.id,
        "rep": rep, "status": res.get("status", "ok"),
        "wall_ms": res.get("wall_ms"), "user_ms": res.get("user_ms"),
        "sys_ms": res.get("sys_ms"), "cpu_ms": res.get("cpu_ms"),
        "maxrss_kb": res.get("maxrss_kb"), "tree_rss_kb": res.get("tree_rss_kb") or 0,
        "exit": res.get("exit"), "timed_out": res.get("timed_out", False),
        "out_bytes": out_bytes, "ts": round(time.time(), 3),
        "err_head": (res.get("stderr_head") or "")[:400] if res.get("exit") else "",
    }


def _out_bytes(case, root: str) -> int:
    total = 0
    for path in case.binaries:
        p = path if os.path.isabs(path) else os.path.join(root, path)
        try:
            total += os.path.getsize(p)
        except OSError:
            pass
    return total


def _artifacts(case, rep, res, run):
    run.artifact(os.path.join(case.id.replace("/", "_"), f"rep{rep + 1}.out"),
                 res.get("stdout_head", ""))
    run.artifact(os.path.join(case.id.replace("/", "_"), f"rep{rep + 1}.err"),
                 res.get("stderr_head", ""))


def _probe(case, res, run, numbers):
    out, err = res.get("stdout_head", ""), res.get("stderr_head", "")
    run.artifact(os.path.join(case.id.replace("/", "_"), "stdout.txt"), out)
    run.artifact(os.path.join(case.id.replace("/", "_"), "stderr.txt"), err)
    if case.variant == "time_passes":
        passes = probes.parse_time_passes(err)
        numbers["probes"]["time_passes"] = {"passes": passes, "count": len(passes)}
    elif case.variant == "type_sizes":
        numbers["probes"]["type_sizes"] = probes.parse_type_sizes(out + err)
    elif case.variant == "codegen_stats":
        numbers["probes"]["codegen_stats"] = probes.parse_codegen_stats(out + err)
    else:
        numbers["probes"][case.variant] = {"stdout_bytes": len(out), "stderr_bytes": len(err)}


def summarize(rows) -> dict:
    by_key = {}
    for row in rows:
        if row.get("status") == "skipped":
            continue
        by_key.setdefault((row["group"], row["variant"]), []).append(row)
    groups = {}
    for (group, variant), rs in by_key.items():
        ok = [r for r in rs if r["exit"] == 0]
        walls = [r["wall_ms"] for r in (ok or rs) if r["wall_ms"] is not None]
        entry = {
            "n": len(rs), "n_ok": len(ok),
            "all_failed": not ok,
            "wall_ms": stats.describe(walls), "wall_ms_samples": walls,
            "cpu_ms": stats.describe([r["cpu_ms"] for r in rs]),
            "rss_mb": stats.describe([r["maxrss_kb"] / 1024 for r in rs if r["maxrss_kb"]]),
            "tree_rss_mb": stats.describe([r["tree_rss_kb"] / 1024 for r in rs if r["tree_rss_kb"]]),
            "out_bytes": (int(statistics.median([r["out_bytes"] for r in rs if r["out_bytes"]]))
                          if any(r["out_bytes"] for r in rs) else 0),
            "drift_pct": stats.drift(walls),
            "outliers": [rs[i]["rep"] for i in stats.detect_outliers(walls) if i < len(rs)],
        }
        if len(walls) >= 3:
            entry["wall_ci95"] = stats.bootstrap_median_ci(walls, seed=hash_key(group + variant))
        groups.setdefault(group, {})[variant] = entry
    return groups


def hash_key(text: str) -> int:
    h = 0
    for ch in text:
        h = (h * 131 + ord(ch)) % (2 ** 31 - 1)
    return h


def attach_baseline(store: Store, summary: dict, name: str) -> dict:
    base = store.load_baseline(name)
    if not base:
        summary["vs_baseline"] = {"baseline": name, "error": "baseline not found"}
        return summary
    deltas = {}
    for group, variants in summary.items():
        for variant, entry in variants.items():
            ref = (base.get("groups") or {}).get(group, {}).get(variant)
            if not ref or not ref.get("wall_ms"):
                continue
            cmp = stats.compare(entry["wall_ms_samples"], ref["wall_ms"],
                                seed=hash_key(group + variant))
            base_med = stats.describe(ref["wall_ms"])["median"]
            cmp.update({"baseline_run": base.get("run"), "baseline_median": base_med,
                        "ratio": round(entry["wall_ms"]["median"] / base_med, 3) if base_med else None})
            deltas[f"{group}/{variant}"] = cmp
    summary["vs_baseline"] = {"baseline": name, "run": base.get("run"), "deltas": deltas}
    return summary


def _git() -> dict:
    info = {}
    for key, cmd in {"sha": ["git", "rev-parse", "HEAD"],
                     "dirty": ["git", "status", "--porcelain"]}.items():
        code, out = ex.run_quick(cmd, timeout=10)
        info[key] = out if code == 0 else None
    return info
