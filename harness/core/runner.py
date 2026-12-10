"""Run a plan start to finish without asking anything.

Contract: every scheduled case gets a row (measured, skipped, or failed); the
run directory is written even when cases fail; the process exits 0 when the run
is complete regardless of individual failures, 3 when the budget ran out.
"""

import glob
import json
import os
import signal
import statistics
import time

from . import artifacts as art
from . import exec as ex
from . import host, probes, sampler as smp, stats, util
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
    # A plan-level toolchain policy. Naming a channel is what makes the plan's
    # claim true: RUSTUP_TOOLCHAIN overrides a caller's nightly override, and
    # RUSTC_BOOTSTRAP=1 lets -Z flags work on stable without a nightly install.
    # A case may still set its own value.
    policy_env = ({"RUSTUP_TOOLCHAIN": "stable", "RUSTC_BOOTSTRAP": "1"}
                  if plan.toolchain == "stable" else {"RUSTUP_TOOLCHAIN": "nightly"})
    run.meta = {
        "run": run.name, "plan": plan.name, "plan_source": plan.source,
        "started": util.iso(started), "status": "running",
        "budget_s": budget_s, "order": order or plan.order,
        "noise_start": noise_start, "noise_end": None,
        "host": host.host_info(), "git": _git(),
        "reps_override": reps, "baseline": baseline,
        "toolchain": plan.toolchain, "toolchain_env": dict(policy_env),
        # What each peak key means, so no two numbers are read as the same thing.
        "peaks": {
            "process_hwm_kb": "the child's own VmHWM from /proc, sampled from exec to exit: the process's peak",
            "maxrss_kb": "wait4 ru_maxrss, which carries the parent's resident set at fork as its floor",
            "tree_rss_kb": "sampled sum of VmRSS over the process tree; shared pages count once per process",
            "tree_pss_kb": "sampled sum of Pss (smaps_rollup) over the process tree; shared pages are split by mapping",
        },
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
        res = ex.run(case.profile, cwd=_cwd(case, plan.root),
                     env=_env(case, env_extra, policy_env), timeout=case.timeout_s * 3)
        built[case.id] = res["exit"] == 0
        if not built[case.id]:
            run.artifact(os.path.join(case.id.replace("/", "_"), "build.err"),
                         _stderr(res))
            log(f"build failed {case.id}")

    # Warmup pass, once per case, before any measured sample.
    for case in plan.cases:
        for _ in range(case.warmup):
            if _remaining(started, budget_s) <= 0:
                break
            _prepare(case, plan.root, env_extra, policy_env)
            res = ex.run(_command(case, plan.root), cwd=_cwd(case, plan.root),
                         env=_env(case, env_extra, policy_env),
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
        _prepare(case, plan.root, env_extra, policy_env)
        capture_n = capture or max(case.capture, 65000 if case.kind == "probe" else 4096)
        if case.expect_stderr:
            capture_n = max(capture_n, 200_000)  # the assertion reads captured stderr
        profile_seen = None
        if case.kind == "probe" and case.variant == "self_profile":
            directory = probes.self_profile_dir(case.run_cmd)
            if directory:
                profile_seen = art.snapshot(_abs(directory, _cwd(case, plan.root)))
        t0 = time.time()
        series_path = None
        if case.rss_keep:
            # The series belongs to one rep and one case; a shared name would let
            # the last rep overwrite the one a reader came for.
            series_path = run.p(os.path.join(
                "rss", f"{case.id.replace('/', '_')}_rep{rep + 1}.csv"))
            os.makedirs(os.path.dirname(series_path), exist_ok=True)
        stderr_path = None
        if case.stderr_keep:
            # The whole pass table as its own artifact, one per rep: a capture can
            # cut the one row that names the peak, and this file is what the probe
            # parses. A shared name let the last rep overwrite the table a reader
            # came for, which is how a peak from one rep got paired with a
            # boundary from another.
            stderr_path = run.p(os.path.join(
                "artifacts", case.id.replace("/", "_"), f"stderr_full_rep{rep + 1}.txt"))
            os.makedirs(os.path.dirname(stderr_path), exist_ok=True)
        res = ex.run(_command(case, plan.root), cwd=_cwd(case, plan.root),
                     env=_env(case, env_extra, policy_env),
                     timeout=case.timeout_s,
                     monitor_tree=case.monitor_tree, capture_head=capture_n,
                     rss_keep=case.rss_keep, series_path=series_path,
                     stderr_keep_path=stderr_path,
                     stamp_rows=case.stamp_rows, return_series=case.stamp_rows)
        elapsed = time.time() - t0
        durations[case.id] = (durations.get(case.id, elapsed) + elapsed) / 2 \
            if case.id in durations else elapsed
        out_bytes = _out_bytes(case, plan.root)
        sizes = art.glob_sizes(case.out_dir_path(plan.root), case.sizes) if case.sizes else None
        incr = art.incremental_stats(_abs(case.incremental, plan.root)) \
            if case.incremental else None
        expect = (probes.check_expect(case.expect_stderr, _stderr(res),
                                      total=res.get("stderr_bytes"))
                  if case.expect_stderr else None)
        probe_fail = (_probe(case, res, run, numbers, plan.root, profile_seen, rep)
                      if case.kind == "probe" else None)
        reasons = [r for r in (expect.get("reason") if expect and not expect["ok"] else None,
                               probe_fail) if r]
        row = _row(run, case, rep, res, out_bytes, sizes=sizes, incr=incr, expect=expect,
                   fail=reasons[0] if reasons else "",)
        if reasons:
            row["status"] = "expect_failed" if reasons[0].startswith("expect_stderr") else "probe_failed"
        if capture_n and (capture or res["exit"] != 0 or case.capture):
            _artifacts(case, rep, res, run)
        run.add_sample(row)
        counts["measured"] += 1
        if res["exit"] != 0 and (res["exit"] or 0) < 0 and stopping["flag"]:
            counts["skipped"] += 1
            run.add_sample(_row(run, case, rep, {"status": "interrupted"}, started))
            continue
        if res["exit"] != 0 or reasons:
            counts["failed"] += 1
            why = reasons[0] if reasons else f"exit {res['exit']}"
            log(f"failed {case.id} rep {rep + 1}: {why}")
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


def _env(case, extra, policy=None):
    env = dict(os.environ)
    env.update({"LC_ALL": "C", "LANG": "C", "CARGO_TERM_COLOR": "never",
                "RUST_BACKTRACE": "0", "RUSTC_WRAPPER": ""})
    env.update(policy or {})
    env.update(case.env)
    env.update(extra or {})
    return env


def _abs(path, root: str) -> str:
    return path if os.path.isabs(path) else os.path.join(root, path)


def _command(case, root: str) -> list:
    """The argv actually run: a case's incremental dir becomes -C incremental=..."""
    cmd = list(case.run_cmd)
    if case.incremental and not any("incremental=" in str(a) for a in cmd):
        cmd += ["-C", f"incremental={_abs(case.incremental, root)}"]
    return cmd


def _prepare(case, root: str, extra, policy=None):
    for path in case.binaries:
        parent = os.path.dirname(_abs(path, root))
        if parent:
            os.makedirs(parent, exist_ok=True)
    if case.out_dir:
        os.makedirs(_abs(case.out_dir, root), exist_ok=True)
    for cmd in case.pre:
        ex.run(cmd, cwd=_cwd(case, root), env=_env(case, extra, policy),
               timeout=case.timeout_s)


def _row(run, case, rep, res, out_bytes, *, sizes=None, incr=None, expect=None,
         fail="") -> dict:
    from .cases import toolchain_flags
    row = {
        "run": run.name, "group": case.group, "variant": case.variant, "case": case.id,
        "rep": rep, "status": res.get("status", "ok"),
        "wall_ms": res.get("wall_ms"), "user_ms": res.get("user_ms"),
        "sys_ms": res.get("sys_ms"), "cpu_ms": res.get("cpu_ms"),
        # process_hwm_kb: the process's own peak. maxrss_kb: the same question
        # asked through `wait4`, whose floor is this harness's own size. tree_pss_kb:
        # sampled, shared pages split; null when the poller never observed a
        # process shorter than its interval.
        "process_hwm_kb": res.get("process_hwm_kb"),
        "hwm_samples": res.get("hwm_samples"),
        "maxrss_kb": res.get("maxrss_kb"), "tree_rss_kb": res.get("tree_rss_kb") or 0,
        "tree_pss_kb": res.get("tree_pss_kb"),
        "pss_samples": res.get("pss_samples"),
        "pss_denied": res.get("pss_denied"),
        "tree_samples": res.get("tree_samples"),
        "pss_supported": res.get("pss_supported"),
        # The flags that change what rustc was asked to do, straight from argv.
        "env": toolchain_flags(case.run_cmd),
        "exit": res.get("exit"), "timed_out": res.get("timed_out", False),
        "out_bytes": out_bytes, "ts": round(time.time(), 3),
        "err_head": (res.get("stderr_head") or "")[:400] if res.get("exit") else "",
        "err_tail": (res.get("stderr_tail") or "")[-400:] if res.get("exit") else "",
    }
    # When the peak landed and where its series is kept, so a peak is never an
    # unattributed number: the time places it inside a pass, the series shows it.
    if res.get("rss_peak_at_s") is not None:
        row["rss_peak_at_s"] = res["rss_peak_at_s"]
    if res.get("rss_series_path"):
        row["rss_series_path"] = os.path.relpath(res["rss_series_path"], run.path)
    if res.get("stderr_full_path"):
        row["stderr_full_path"] = os.path.relpath(res["stderr_full_path"], run.path)
    if res.get("rss_accounted_kb"):
        row["rss_accounted_kb"] = res["rss_accounted_kb"]
    if sizes is not None:
        row["sizes"] = sizes
    if incr is not None:
        row["incr_dir"] = incr["dir"]
        row["incr_bytes"] = incr["bytes"]
        row["incr_dep_graph_bytes"] = incr["dep_graph_bytes"]
    if expect is not None:
        row["expect"] = expect
    if res.get("tree_pss_unmeasured"):
        row["tree_pss_unmeasured"] = res["tree_pss_unmeasured"]
    if fail:
        row["fail"] = fail
    return row


def _stderr(res) -> str:
    """Head and tail of stderr joined: `-Z time-passes` and an abort print last."""
    head, tail = res.get("stderr_head") or "", res.get("stderr_tail") or ""
    return head + ("\n" + tail if tail else "")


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


def _probe(case, res, run, numbers, root: str, seen=None, rep=None) -> str:
    """Record a probe's numbers. Returns a failure reason, or "" when it wrote them."""
    out, err = res.get("stdout_head", ""), _stderr(res)
    # The full stderr when the case kept one: the capture's head and tail can cut
    # the pass row the probe exists to find, and the file has all of it.
    full, kept = err, res.get("stderr_full_path")
    if kept:
        try:
            with open(kept) as f:
                full = f.read()
        except OSError:
            kept = None
    run.artifact(os.path.join(case.id.replace("/", "_"), "stdout.txt"), out)
    run.artifact(os.path.join(case.id.replace("/", "_"), "stderr.txt"), err)
    if case.variant == "self_profile":
        return _self_profile(case, run, numbers, seen, root)
    if case.probe == "codegen_split" or case.variant == "codegen_split":
        return _codegen_split(case, res, run, numbers, rep)
    if case.variant.startswith("time_passes"):
        if case.stderr_keep and not kept:
            # Reading the capture instead would publish a cut table as if it were
            # the whole one, which is the defect the flag exists to stop.
            return (f"time_passes: the whole table was asked for but not written "
                    f"({res.get('stderr_full_error') or 'no file'}), so the table is cut")
        passes = probes.parse_time_passes(full)
        highest = max((p for p in passes if p.get("rss_end_kb")),
                      key=lambda p: p["rss_end_kb"], default=None)
        entry = {"passes": passes, "count": len(passes)}
        table = numbers["probes"].setdefault("time_passes_by_case", {}).setdefault(case.id, {})
        if rep is not None:
            # Each rep keeps its own boundary and its own table file, so a peak
            # is paired with the boundary of the rep that measured it. The rows
            # stay in the file: `by_rep` carries what pairs a peak to a pass.
            table.setdefault("by_rep", {})[str(rep + 1)] = {
                "rep": rep + 1,
                "count": len(passes),
                "stderr_full": None if not kept else os.path.relpath(kept, run.path),
                "highest": None if not highest else {
                    "pass": highest.get("pass"), "rss_end_kb": highest["rss_end_kb"]},
                # One pass name, so one name for the rows: this is the
                # `codegen_crate` row a boundary is read from, never the
                # map's five-name `codegen_rows_in_table` count (D-17).
                "codegen_crate_rows": [{"seconds": p.get("seconds"),
                                        "rss_start_kb": p.get("rss_start_kb"),
                                        "rss_end_kb": p.get("rss_end_kb")}
                                       for p in passes
                                       if p.get("pass") == probes.CODEGEN_CRATE_ROW],
            }
        # The last rep's rows also sit at the top, for the readers that want one
        # table (the human report, the codegen boundaries). `by_rep` is the pair.
        table["passes"], table["count"] = passes, len(passes)
        if rep is not None:
            table["rep"] = rep + 1
        numbers["probes"]["time_passes"] = entry
        # The highest row is the highest number any pass boundary reaches, and the
        # GAP is measured against it from this same build — not from a separate
        # rep, which is how a peak and a boundary stop describing one process.
        ends = [p["rss_end_kb"] for p in passes if p.get("rss_end_kb")]
        if ends:
            res["rss_accounted_kb"] = max(ends)
    elif case.variant == "type_sizes":
        numbers["probes"]["type_sizes"] = probes.parse_type_sizes(out + err)
    elif case.variant == "codegen_stats":
        numbers["probes"]["codegen_stats"] = probes.parse_codegen_stats(out + err)
    elif case.variant.startswith("meta_stats"):
        table = probes.parse_meta_stats(err)
        # The .rmeta on disk is the byte count the index budget is checked against;
        # the section table is what decides index versus bodies. Either missing is
        # a failure, because a probe that records nothing must not read as zero.
        table["rmeta_bytes"] = _out_bytes(case, root)
        # Keyed by group: one meta plan prices hello, mid and every generated tier,
        # and a tier that overwrote another's table would be a silent no-op.
        numbers["probes"].setdefault("meta_stats", {})[f"{case.group}/{case.variant}"] = table
        if not table["sections"]:
            return (f"meta_stats: -Zmeta-stats printed no section table "
                    f"({len(err)} bytes of stderr captured)")
        if not table["total_bytes"]:
            return "meta_stats: the section table totals 0 bytes"
        if table["rmeta_bytes"] == 0:
            return "meta_stats: the case wrote no .rmeta, so there is nothing to price"
        return ""
    else:
        numbers["probes"][case.variant] = {"stdout_bytes": len(out), "stderr_bytes": len(err)}
    return ""


def _codegen_split(case, res, run, numbers, rep) -> str:
    """The codegen phase's own rows, each with the tree peak inside its window.

    One case answers "which sub-phase holds the memory and what did it cost":
    the whole `-Ztime-passes` table is kept as its own artifact, every `time:`
    row is stamped as it arrives, and the 10 ms whole-tree series is read inside
    each row's [end - duration, end] window. A missing `codegen_crate` row is a
    failed case, not a zero: a table without the row this instrument exists to
    find is the defect M6 recorded (`codegen_rows_in_table: 0`).
    """
    rows, skipped = probes.parse_row_stamps(res.get("row_stamps"))
    if not rows and not case.stamp_rows:
        return ("codegen_split: the case does not ask for stamped rows "
                "(`stamp_rows: true`), so no phase window exists")
    if not rows:
        return ("codegen_split: no `time:` rows were stamped, so the pass table "
                "this case exists to read is absent")
    series = res.get("rss_series") or []
    # The samples are a separate requirement from the table: a window with no
    # samples cannot say what the phase held, but the table is still the artifact
    # a reader came for, so it is written either way and the case fails on the miss.
    no_series = ("codegen_split: the 10 ms tree sampler kept no samples, so no "
                 "peak can be attributed to a phase")
    table = {"case": case.id, "rep": (rep + 1) if rep is not None else None,
             "rows": rows}
    path = run.artifact(os.path.join(case.id.replace("/", "_"),
                                     f"pass_table_rep{(rep or 0) + 1}.json"),
                        json.dumps(table, indent=1))
    present = {row["pass"] for row in rows}
    expected = {name: name in present
                for name in probes.REQUIRED_CODEGEN_ROWS + probes.OPTIONAL_CODEGEN_ROWS}
    missing = [name for name in probes.REQUIRED_CODEGEN_ROWS if name not in present]
    phases = {}
    for row in rows:
        if row["pass"] not in expected:
            continue
        peak = probes.window_peak(series, row["start_at_s"], row["end_at_s"])
        phases[row["pass"]] = {
            "start_at_s": row["start_at_s"], "end_at_s": row["end_at_s"],
            "seconds": row["seconds"],
            "rss_start_kb": row["rss_start_kb"], "rss_end_kb": row["rss_end_kb"],
            "increment_kb": row["rss_end_kb"] - row["rss_start_kb"],
            **peak,
        }
    entry = {
        "rep": (rep + 1) if rep is not None else None,
        "pass_rows": len(rows),
        "rows_skipped_no_rss": skipped,
        "codegen_row_present": probes.CODEGEN_CRATE_ROW in present,
        "rows_expected": expected,
        "rows_missing_required": missing,
        "phases": phases,
        "artifact": os.path.relpath(path, run.path),
        "process_hwm_kb": res.get("process_hwm_kb"),
        "maxrss_kb": res.get("maxrss_kb"),
        "tree_peak_kb": res.get("tree_rss_peak_kb") or res.get("tree_rss_kb"),
        "tree_peak_at_s": res.get("rss_peak_at_s"),
        "rss_samples": res.get("rss_samples"),
        "rss_interval_s": res.get("rss_interval_s"),
    }
    by_case = numbers["probes"].setdefault("codegen_split_by_case", {})
    slot = by_case.setdefault(case.id, {"by_rep": {}})
    slot["by_rep"][str((rep or 0) + 1)] = entry
    slot["rep"] = entry["rep"]
    slot["phases"] = phases
    numbers["probes"]["codegen_split"] = {"case": case.id, **entry}
    if missing:
        return (f"codegen_split: {case.id} has no {', '.join(missing)} row in a "
                f"{len(rows)}-row table; the capture cannot be trusted to hold it")
    if not series:
        return no_series
    return ""


def _self_profile(case, run, numbers, seen, root: str) -> str:
    """Summarize the profile this rep wrote. A missing summarize, or a run that
    wrote no profile at all, fails the case: recording nothing and calling it
    success is how a silent no-op hides."""
    if not seen:
        numbers["probes"]["self_profile"] = {
            "error": "the command carries no -Zself-profile=<dir>"}
        return "self_profile: the run command has no -Zself-profile=<dir> to summarize"
    directory = seen["dir"]
    argv = probes.resolve_summarize(case.summarize)
    if not argv:
        reason = (f"self_profile: {case.summarize[0]} not found; install measureme's "
                  f"summarize or point the case's `summarize` at it")
        numbers["probes"]["self_profile"] = {"dir": directory, "error": reason}
        return reason
    # rustc names each profile after the pid, and the directory is never cleared,
    # so the input is the file this rep wrote, never "the file in the directory".
    fresh = art.new_files(seen, "*.mm_profdata")
    if len(fresh) > 1:
        reason = (f"self_profile: rustc wrote {len(fresh)} .mm_profdata files under "
                  f"{directory} ({', '.join(os.path.basename(p) for p in fresh[:4])}); "
                  f"summarize takes one profile per crate")
        numbers["probes"]["self_profile"] = {
            "dir": directory, "profiles": len(fresh), "error": reason}
        return reason
    profiles = len(fresh)
    if fresh:
        summary_input, input_kind = fresh[0], "file"
    else:
        # pre-0.7.1 measureme wrote <crate>-<pid>.events beside .string_data and
        # .string_index, and summarize reads the <crate>-<pid> prefix, not a dir.
        old = art.new_files(seen, "*.events")
        if len(old) > 1:
            reason = (f"self_profile: rustc wrote {len(old)} old-layout profiles under "
                      f"{directory} ({', '.join(os.path.basename(p) for p in old[:4])}); "
                      f"summarize takes one profile per crate")
            numbers["probes"]["self_profile"] = {
                "dir": directory, "profiles": len(old), "error": reason}
            return reason
        if not old:
            reason = (f"self_profile: rustc wrote no .mm_profdata under {directory} for "
                      f"this rep, so there is nothing to summarize")
            numbers["probes"]["self_profile"] = {
                "dir": directory, "profiles": 0, "error": reason}
            return reason
        summary_input, input_kind = old[0][: -len(".events")], "prefix"
        profiles = len(old)
    res = ex.run(list(argv) + ["summarize", summary_input], cwd=_cwd(case, root),
                 env=_env(case, None), timeout=case.timeout_s, capture_head=262144)
    text = (res.get("stdout_head") or "") + (res.get("stderr_head") or "")
    path = run.artifact(os.path.join(case.id.replace("/", "_"), "self_profile.txt"), text)
    queries = probes.parse_summarize(text)
    numbers["probes"]["self_profile"] = {
        "dir": directory, "input": summary_input, "input_kind": input_kind,
        "profiles": profiles, "summarize": argv, "output": path,
        "count": len(queries), "queries": queries[:40],
    }
    if res["exit"] != 0:
        first = (res.get("stderr_head") or "").strip().splitlines()[:1]
        return f"self_profile: summarize exited {res['exit']}" + (f": {first[0][:160]}" if first else "")
    if not queries:
        return "self_profile: summarize printed no query table, so nothing was recorded"
    return ""


def _peak_kb(row) -> int:
    """The row's process peak: its own `VmHWM`, else `ru_maxrss` (which carries us)."""
    return row.get("process_hwm_kb") or row.get("maxrss_kb") or 0


def summarize(rows) -> dict:
    by_key = {}
    for row in rows:
        if row.get("status") == "skipped":
            continue
        by_key.setdefault((row["group"], row["variant"]), []).append(row)
    groups = {}
    for (group, variant), rs in by_key.items():
        # A probe that failed its assertion exits 0 but is not a success: its
        # timing must not reach the distribution a baseline is compared against.
        ok = [r for r in rs if r.get("exit") == 0 and r.get("status") == "ok"]
        walls = [r["wall_ms"] for r in (ok or rs) if r["wall_ms"] is not None]
        entry = {
            "n": len(rs), "n_ok": len(ok),
            "all_failed": not ok,
            "wall_ms": stats.describe(walls), "wall_ms_samples": walls,
            "cpu_ms": stats.describe([r["cpu_ms"] for r in rs]),
            # The peak a memory row quotes is the process's own; the
            # parent-inclusive `ru_maxrss` is kept beside it under its own name.
            "rss_mb": stats.describe([_peak_kb(r) / 1024 for r in rs if _peak_kb(r)]),
            "maxrss_mb": stats.describe([r["maxrss_kb"] / 1024 for r in rs if r["maxrss_kb"]]),
            "tree_rss_mb": stats.describe([r["tree_rss_kb"] / 1024 for r in rs if r["tree_rss_kb"]]),
            "tree_pss_mb": stats.describe([r["tree_pss_kb"] / 1024 for r in rs if r.get("tree_pss_kb")]),
            "out_bytes": (int(statistics.median([r["out_bytes"] for r in rs if r["out_bytes"]]))
                          if any(r["out_bytes"] for r in rs) else 0),
            "drift_pct": stats.drift(walls),
            "outliers": [rs[i]["rep"] for i in stats.detect_outliers(walls) if i < len(rs)],
        }
        patterns = sorted({p for r in rs for p in (r.get("sizes") or {})})
        if patterns:
            entry["sizes"] = {p: {"bytes": stats.describe(
                [r["sizes"][p]["bytes"] for r in rs if p in (r.get("sizes") or {})]),
                "files": stats.describe(
                    [r["sizes"][p]["files"] for r in rs if p in (r.get("sizes") or {})])}
                for p in patterns}
        incr_rows = [r for r in rs if r.get("incr_bytes") is not None]
        if incr_rows:
            entry["incremental"] = {
                "dir": incr_rows[-1].get("incr_dir"),
                "wall_ms": stats.describe([r["wall_ms"] for r in incr_rows]),
                "cache_bytes": stats.describe([r["incr_bytes"] for r in incr_rows]),
                "dep_graph_bytes": stats.describe([r["incr_dep_graph_bytes"] for r in incr_rows]),
            }
        paired = [r for r in rs if r.get("rss_accounted_kb") and r.get("tree_rss_kb")]
        if paired:
            # The GAP: how far the 10 ms whole-tree sample sits above the highest
            # number the pass table itself reaches, in one sample of one build.
            widest = max(paired, key=lambda r: r["tree_rss_kb"])
            entry["rss_gap"] = smp.gap(widest["tree_rss_kb"], _peak_kb(widest),
                                       widest["rss_accounted_kb"])
        failed_reps = [r["rep"] for r in rs
                       if r.get("status") in ("probe_failed", "expect_failed")]
        if failed_reps:
            entry["failed_reps"] = failed_reps
            entry["fail"] = next(r["fail"] for r in rs if r.get("fail"))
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
