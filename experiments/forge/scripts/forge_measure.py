#!/usr/bin/env python3
"""Forge measured on the denominator's ladder: the same rustc, one flag different.

Forge replaces rustc's codegen backend and leaves the front end — parsing, type
checking, MIR — as rustc's own. So the question this experiment answers is not
"is forge faster" but "which half of rustc's peak does a swapped backend move".
The instrument is `experiments/denominator/scripts/measure.py`, unchanged: the
same rungs, the same crate, the same 10 ms tree-PSS and summed-`VmHWM` bases.

Two arms per rung, both on rustc 1.99.1:

  rustc   `RUSTC=rustc` — the reference.
  forge   `RUSTC=scripts/forge_rustc.sh` — the same rustc binary, exec'd with
          `-Zcodegen-backend=<pinned forge plugin>`.

A rung's two rows are therefore two builds of the same source by the same front
end; the only difference in the command line is which backend runs. Every figure
on the page is rendered from `results/forge.json` (peaks) or
`results/phases.json` (the codegen split), and `check` re-derives both.

One JSON object on stdout. Exit 0 when every selected rung measured on both arms,
2 when a rung failed or an input is wrong, 3 when the budget ran out.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from shutil import copyfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
sys.path.insert(0, ROOT)

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLAN = os.path.join(HERE, "plan.json")
PIN = os.path.join(HERE, "pin.json")
ARTIFACT = os.path.join(HERE, "results", "forge.json")
PHASES = os.path.join(HERE, "results", "phases.json")
PRIOR = os.path.join(HERE, "results", "forge-prior.json")
README = os.path.join(HERE, "README.md")
DENOMINATOR = os.path.join(ROOT, "experiments", "denominator", "scripts", "measure.py")
WRAPPER = os.path.join(HERE, "scripts", "forge_rustc.sh")
DENOMINATOR_DIR = os.path.dirname(os.path.dirname(DENOMINATOR))
ARMS = ("rustc", "forge")
BLOCKS = ("install", "peaks", "repeats", "phases", "claims", "cold")
# The ledger's rows are rendered from the same artifacts, by the same script, so a
# cell cannot drift from the page it mirrors. Kept apart from BLOCKS because it is
# substituted into `docs/claim-ledger.md`, not into this experiment's README.
LEDGER = os.path.join(ROOT, "docs", "claim-ledger.md")
LEDGER_OPEN = "<!-- forge:ledger (rendered from experiments/forge/results/*.json by scripts/forge_measure.py; re-derived by check) -->"
LEDGER_CLOSE = "<!-- /forge:ledger -->"
MARK_OPEN = "<!-- forge:{name} (rendered from the artifacts by scripts/forge_measure.py; re-derived by check) -->"
MARK_CLOSE = "<!-- /forge:{name} -->"


def read_json(path):
    with open(path) as f:
        return json.load(f)


def write_json(path, data):
    directory = os.path.dirname(path)
    if directory:
        os.makedirs(directory, exist_ok=True)
    with open(path, "w") as f:
        json.dump(data, f, indent=2, sort_keys=False)
        f.write("\n")


def sha256_file(path):
    import hashlib
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def mib(kb):
    return None if kb is None else round(kb / 1024, 1)


def host_base():
    return "ci" if os.environ.get("CI") else "device"


def arm_env(arm, pin):
    env = dict(os.environ)
    env["RUSTUP_TOOLCHAIN"] = pin["rustc"]
    env["DENOM_HOST_LABEL"] = f"{host_base()}-{arm}"
    env.pop("RUSTC_WRAPPER", None)
    env.pop("RUSTC_WORKSPACE_WRAPPER", None)
    if arm == "forge":
        env["RUSTC"] = WRAPPER
        env["FORGE_TOOLCHAIN"] = pin["rustc"]
    else:
        env["RUSTC"] = "rustc"
    return env


def compiler_line(env):
    out = subprocess.run([env["RUSTC"], "-V"], env=env, capture_output=True, text=True)
    return (out.stdout or out.stderr).strip()


def plugin_path(pin):
    return os.path.join(os.environ.get("FORGE_HOME")
                        or os.path.expanduser("~/.capy/work/forge/v0.1.6"), pin["plugin"])


def plugin_bytes(pin):
    path = plugin_path(pin)
    return os.path.getsize(path) if os.path.exists(path) else None


def verify_pin(pin, arms):
    """The plugin a run measures has to be the plugin the page names."""
    problems = []
    if "forge" in arms:
        plugin = plugin_path(pin)
        if not os.path.exists(plugin):
            problems.append(f"no backend at {plugin}: run scripts/fetch.sh")
        else:
            got = sha256_file(plugin)
            if got != pin["plugin_sha256"]:
                problems.append(f"plugin sha256 is {got}, pin.json pins {pin['plugin_sha256']}")
    for arm in arms:
        line = compiler_line(arm_env(arm, pin))
        if pin["rustc"] not in line:
            problems.append(f"{arm}: {line!r} is not rustc {pin['rustc']}")
    return problems


# ------------------------------------------------------------------ measuring


def denominator():
    """The denominator's own module: one instrument, not a second copy of it."""
    if "denominator_measure" not in sys.modules:
        import importlib.util
        spec = importlib.util.spec_from_file_location("denominator_measure", DENOMINATOR)
        module = importlib.util.module_from_spec(spec)
        sys.modules["denominator_measure"] = module
        spec.loader.exec_module(module)
    return sys.modules["denominator_measure"]


def run_under_sampler(argv, cwd, env, err_path, timeout_s):
    """One build, the denominator's sampler, `wait4` for the kernel's own high-water."""
    TreeSampler = denominator().TreeSampler
    pid = os.fork()
    if pid == 0:  # child
        try:
            os.setsid()
            fe = os.open(err_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
            fd = os.open(os.devnull, os.O_WRONLY)
            os.dup2(fd, 1)
            os.dup2(fe, 2)
            os.chdir(cwd)
            os.execvpe(argv[0], argv, env)
        finally:
            os._exit(127)
    sampler = TreeSampler(pid)
    sampler.start()
    t0 = time.perf_counter()
    deadline = t0 + timeout_s
    status = ru = None
    while True:
        wpid, st, usage = os.wait4(pid, os.WNOHANG)
        if wpid == pid:
            status, ru = st, usage
            break
        if time.perf_counter() > deadline:
            import signal
            os.killpg(pid, signal.SIGKILL)
            _w, status, ru = os.wait4(pid, 0)
            break
        time.sleep(0.005)
    wall_s = round(time.perf_counter() - t0, 2)
    got = sampler.stop_and_collect()
    return {"exit": os.waitstatus_to_exitcode(status), "wall_s": wall_s,
            "cpu_s": round(ru.ru_utime + ru.ru_stime, 2), "ru_maxrss_kb": ru.ru_maxrss,
            "peaks": {"tree_pss_kb": got["peaks"]["pss"]["kb"],
                      "sum_vmhwm_kb": got["peaks"]["hwm"]["kb"]},
            "samples": got["samples"]}


def arm_identity(arm, pin):
    """What this arm is, recorded so the gate can check it instead of trusting a sentence.

    The rustc `-vV` line carries the commit hash, the wrapper's own sha256 ties the
    recorded run to the script in the tree, and the plugin's sha256 is the pinned
    backend. A rung's two arms are the same compiler only if these agree on rustc
    and differ exactly where the backend is.
    """
    env = arm_env(arm, pin)
    vv = subprocess.run([env["RUSTC"], "-vV"], env=env, capture_output=True, text=True)
    fields = dict(line.split(": ", 1) for line in vv.stdout.splitlines() if ": " in line)
    out = {"arm": arm, "release": fields.get("release"), "commit": fields.get("commit-hash"),
           "host": fields.get("host"), "rustc": env["RUSTC"]}
    if arm == "forge":
        out["wrapper_sha256"] = sha256_file(WRAPPER)
        # The file arg_env told rustc to load, which is FORGE_PLUGIN when set; its
        # sha is compared with the pin by the gate, so an override cannot hide.
        out["codegen_backend"] = env.get("FORGE_PLUGIN") or plugin_path(pin)
        out["plugin_sha256"] = (sha256_file(out["codegen_backend"])
                                if os.path.exists(out["codegen_backend"]) else None)
    return out


def measure_arm(arm, rungs, work, pin, args_progress=False):
    """Run the denominator instrument once, with RUSTC naming this arm."""
    out = os.path.join(HERE, "results", f"{host_base()}-{arm}.json")
    env = arm_env(arm, pin)
    os.makedirs(os.path.join(work, arm), exist_ok=True)
    argv = [sys.executable, DENOMINATOR, "run", "--plan", PLAN,
            "--rungs", ",".join(rungs), "--out", out,
            "--work", os.path.join(work, arm)]
    if args_progress:
        argv.append("--progress")
    t0 = time.time()
    proc = subprocess.run(argv, env=env, capture_output=True, text=True)
    payload = {}
    try:
        payload = json.loads(proc.stdout.strip().splitlines()[-1]) if proc.stdout.strip() else {}
    except json.JSONDecodeError:
        payload = {"unparseable": proc.stdout[-2000:]}
    return {"arm": arm, "argv": argv, "exit": proc.returncode, "payload": payload,
            "wall_s": round(time.time() - t0, 1), "artifact": out,
            "stderr_tail": proc.stderr[-4000:]}


def cmd_run(args):
    plan = read_json(PLAN)
    pin = read_json(PIN)
    arms = [a.strip() for a in args.arms.split(",") if a.strip()]
    bad = [a for a in arms if a not in ARMS]
    if bad:
        raise SystemExit(f"forge: unknown arm(s) {', '.join(bad)}")
    wanted = None if args.rungs in (None, "", "all") else [r.strip() for r in args.rungs.split(",")]
    rung_ids = [r["id"] for r in plan["rungs"] if wanted is None or r["id"] in wanted]
    if not rung_ids:
        raise SystemExit("forge: the rung selection resolved to nothing")
    problems = verify_pin(pin, arms)
    if problems:
        raise SystemExit("; ".join(problems))

    work = args.work or os.path.join(os.environ.get("HOME", "/tmp"), "busty-forge")
    os.makedirs(work, exist_ok=True)
    errors, runs, budget_out = [], [], False
    for arm in arms:
        print(f"=== arm {arm}: {', '.join(rung_ids)} ===", file=sys.stderr, flush=True)
        rec = measure_arm(arm, rung_ids, work, pin, args.progress)
        runs.append(rec)
        if rec["exit"] == 3:
            budget_out = True
        if rec["exit"] != 0:
            errors.append(f"{arm}: measure.py exited {rec['exit']}: "
                          f"{(rec['payload'].get('errors') or [rec['stderr_tail']])[:2]}")

    artifact = (read_json(ARTIFACT) if (args.merge and os.path.exists(ARTIFACT)) else {}) or {}
    # Two readings of one arm on one host are what separate a difference from the
    # instrument's own spread, and a single reading cannot. The reading this run
    # replaces stays a file of its own — the artifact this run measured on top of,
    # byte for byte — so the repeat table names a run and not a field.
    base = host_base()
    save_prior(base, args.merge, artifact)
    held = {(r["host"], r["id"]): r for r in artifact.get("rungs") or []}
    # `measured_in_this_run` is a property of the process, not of the artifact, but
    # it is carried inside it so a CI gate can read it after the merge. Clear it
    # from every row first: a stale flag would make the carry skip priors and make
    # --require-new unable to fail, which is exactly what it did.
    for row in held.values():
        for arm_rec in (row.get("arms") or {}).values():
            arm_rec.pop("measured_in_this_run", None)
    for rec in runs:
        identity = arm_identity(rec["arm"], pin)
        path = rec["artifact"]
        if not os.path.exists(path):
            errors.append(f"{rec['arm']}: no artifact at {path}")
            continue
        got = read_json(path)
        if not got.get("rungs"):
            errors.append(f"{rec['arm']}: its artifact names no rungs")
            continue
        for host in got.get("hosts") or []:
            artifact.setdefault("hosts", [])
            artifact["hosts"] = [h for h in artifact["hosts"] if h.get("label") != host.get("label")]
            artifact["hosts"].append(host)
        for rung in got["rungs"]:
            key = (base, rung["id"])
            row = held.setdefault(key, {"id": rung["id"], "host": base,
                                        "lines": rung.get("lines"), "arms": {}})
            rung["arm"] = rec["arm"]
            rung["measured_at"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
            rung.pop("prior", None)
            # `identity` is already the denominator's own field (the rung's identity
            # tuple, from which it derives the fingerprint). Ours goes beside it.
            rung["arm_identity"] = identity
            rung["measured_in_this_run"] = True
            if os.environ.get("GITHUB_RUN_ID"):
                rung["run_id"] = os.environ["GITHUB_RUN_ID"]
            row["arms"][rec["arm"]] = rung
            row["lines"] = rung.get("lines") or row.get("lines")
    rows = sorted(held.values(), key=lambda r: (r["host"] != "device", r.get("lines") or 0))
    artifact.update({
        "experiment": "forge",
        "install": dict({k: pin[k] for k in ("release", "release_commit", "built_at", "method",
                                             "archive", "archive_sha256", "plugin",
                                             "plugin_sha256", "rustc", "rustc_commit", "url")},
                        plugin_bytes=plugin_bytes(pin)),
        "compiler": {arm: {"path": arm_env(arm, pin)["RUSTC"],
                           "version": compiler_line(arm_env(arm, pin))} for arm in ARMS},
        "plan": {"rungs": [r["id"] for r in plan["rungs"]], "inspected": plan["pin"],
                 "instrument": "experiments/denominator/scripts/measure.py"},
        "rungs": rows,
    })
    # The published ladder is the CI runner's: the page grades every row, and a
    # device row has no grade beside it. A device run keeps its own file and does
    # not re-render the page it cannot stand behind.
    out = ARTIFACT if base == "ci" else os.path.join(HERE, "results", f"{base}-ladder.json")
    write_json(out, artifact)
    if base == "ci":
        render(artifact, read_phases(), README, write=True)
    fresh = sum(1 for row in rows for arm in arms if (row["arms"].get(arm) or {}).get("measured_in_this_run"))
    payload = {"ok": not errors, "host": base, "arms": arms, "rungs": len(rows),
               "rungs_measured_this_run": fresh,
               "artifact": os.path.relpath(out, ROOT), "rendered": base == "ci",
               "runs": [{"arm": r["arm"], "exit": r["exit"], "wall_s": r["wall_s"]} for r in runs],
               "errors": errors, "budget_exhausted": budget_out}
    emit(payload, args)
    if budget_out:
        return 3
    return 0 if not errors else 2


# ------------------------------------------------------------------ rendering


def read_phases():
    return read_json(PHASES) if os.path.exists(PHASES) else {"runs": []}


def by_key(artifact):
    return {(r["host"], r["id"]): r for r in artifact.get("rungs") or []}


def noise_of(artifact):
    """Each arm's own grade, keyed by the full host label the arm ran under.

    The two arms measure one after the other, so they can be graded differently: on
    this runner the reference arm ran quiet and the forge arm did not.
    """
    out = {}
    for host in artifact.get("hosts") or []:
        label = host.get("label") or ""
        noise = host.get("noise") or {}
        out[label] = (noise.get("level"), noise.get("claimable"),
                      (noise.get("load") or {}).get("normalized"))
    return out


def grade_text(noise, base, arm=None):
    """The grade of one arm on one host. `arm=None` reports both when they differ."""
    if arm is None:
        grades = [grade_text(noise, base, a) for a in ARMS]
        return " / ".join(grades) if grades[0] != grades[1] else grades[0]
    level, claimable, normalized = noise.get(f"{base}-{arm}", (None, None, None))
    if level is None:
        return "—"
    return f"{level}{'' if claimable else ', unpaired'}" + (
        f" (load {normalized:.2f}×)" if normalized is not None else "")


def fmt(value, places=1):
    return "—" if value is None else f"{value:,.{places}f}"


def delta(rustc_kb, forge_kb):
    if rustc_kb is None or forge_kb is None:
        return None, None
    d = mib(forge_kb) - mib(rustc_kb)
    pct = (100.0 * (forge_kb - rustc_kb) / rustc_kb) if rustc_kb else None
    return round(d, 1), (round(pct, 1) if pct is not None else None)


def ran_rustc(artifact):
    """What the arms actually recorded, so the pin cannot stand in for the run."""
    seen = set()
    for rung in artifact.get("rungs") or []:
        for arm in ARMS:
            ident = ((rung.get("arms") or {}).get(arm) or {}).get("arm_identity") or {}
            if ident.get("release"):
                seen.add(f"{ident['release']} ({str(ident.get('commit'))[:9]})")
    return " and ".join(sorted(seen)) if seen else "—"


def render_install(artifact):
    """What was measured, pinned: a row is reproducible only if its install is."""
    inst = artifact.get("install") or {}
    plugin = (artifact.get("hosts") or [{}])
    size = mib(inst["plugin_bytes"] / 1024) if inst.get("plugin_bytes") else None
    rows = [("project", inst.get("url")), ("release", inst.get("release")),
            ("release commit", inst.get("release_commit")), ("release built", inst.get("built_at")),
            ("archive", inst.get("archive")), ("archive sha256", inst.get("archive_sha256")),
            ("plugin", inst.get("plugin")), ("plugin sha256 (checked before every run)", inst.get("plugin_sha256")),
            ("plugin size (MiB)", fmt(size) if size else None),
            ("rustc both arms ran (from the run)", ran_rustc(artifact)),
            ("installed by", inst.get("method"))]
    out = ["| field | value |", "|---|---|"]
    for k, v in rows:
        out.append(f"| {k} | {v if v is not None else '—'} |")
    return "\n".join(out)


def render_peaks(artifact):
    rows = [r for r in artifact.get("rungs") or []
            if "rustc" in r["arms"] and "forge" in r["arms"]]
    noise = noise_of(artifact)
    out = ["| rung | host | rustc grade | forge grade | lines | basis | rustc (MiB) | forge (MiB) | "
           "forge − rustc (MiB) | % | rustc rlib (B) | forge rlib (B) |",
           "|---|---|---|---|---:|---|---:|---:|---:|---:|---:|---:|"]
    for r in sorted(rows, key=lambda r: (r["host"], r.get("lines") or 0)):
        a, b = r["arms"]["rustc"], r["arms"]["forge"]
        lines = r.get("lines")
        for basis, key in (("tree PSS", "tree_pss_kb"), ("Σ VmHWM", "sum_vmhwm_kb")):
            d, pct = delta(a["peaks"][key], b["peaks"][key])
            out.append(f"| `{r['id']}` | {r['host']} | {grade_text(noise, r['host'], 'rustc')} | "
                       f"{grade_text(noise, r['host'], 'forge')} | {lines:,} | {basis} | "
                       f"{fmt(mib(a['peaks'][key]))} | {fmt(mib(b['peaks'][key]))} | "
                       f"{fmt(d)} | {fmt(pct)} | "
                       f"{a['bytes']['total']:,} | {b['bytes']['total']:,} |")
    return "\n".join(out)


def inc_of(rec):
    """`codegen_crate`'s increment, or None when a row is missing an operand."""
    codegen = rec.get("codegen") or {}
    start, end = codegen.get("rss_start_kb"), codegen.get("rss_end_kb")
    return None if start is None or end is None else mib(end) - mib(start)


def save_prior(base, merge, artifact):
    """Keep the reading this run replaces, for the published ladder only.

    A device run writes its own artifact; saving a prior there would overwrite the
    CI reading the page's repeat rows rest on with a file that is not a repeat.
    """
    if base == "ci" and merge and artifact.get("rungs") and os.path.exists(ARTIFACT):
        copyfile(ARTIFACT, PRIOR)


def rustc_commit_of(rec):
    """The rustc behind one arm reading, from whichever identity that run wrote.

    This run writes `arm_identity.commit`; an older artifact carries the same
    commit in the parenthesised hash of its `rustc -vV` line, and a prior reading
    is allowed to be older than the field.
    """
    commit = (rec.get("arm_identity") or {}).get("commit")
    if commit:
        return str(commit)
    line = ((rec.get("identity") or {}).get("compiler")
            or (rec.get("compiler") or {}).get("rustc") or "")
    import re as _re
    m = _re.search(r"\(([0-9a-f]{7,})", line)
    return m.group(1) if m else ""


def prior_index(prior):
    """Every arm reading in the prior artifact, by the row it belongs to."""
    return {(r.get("host"), r.get("id"), arm): rec
            for r in (prior or {}).get("rungs") or []
            for arm, rec in (r.get("arms") or {}).items()}


def render_repeats(artifact, prior):
    """The same arm, the same rung, two readings — the spread a delta must beat.

    Every row here is one arm measured twice: the reading this artifact carries and
    the same row in `results/forge-prior.json`, the artifact this run measured on
    top of, on the same host and the same script. The spread column is
    `(this − prior) ÷ prior` on tree PSS; a difference between arms smaller than a
    row's spread is not a claim this instrument can make.
    """
    was_by = prior_index(prior)
    noise, was_noise = noise_of(artifact), noise_of(prior)
    out = ["| rung | host | arm | grade, this reading | grade, prior reading | this reading (MiB) "
           "| prior reading (MiB) | spread |",
           "|---|---|---|---|---|---:|---:|---:|"]
    for r in sorted(artifact.get("rungs") or [], key=lambda r: (r["host"], r.get("lines") or 0)):
        for arm in ARMS:
            rec = (r["arms"] or {}).get(arm) or {}
            old = was_by.get((r.get("host"), r.get("id"), arm)) or {}
            if not (rec.get("peaks") and (old.get("peaks") or {}).get("tree_pss_kb")):
                continue
            now = mib(rec["peaks"]["tree_pss_kb"])
            was = mib(old["peaks"]["tree_pss_kb"])
            spread = 100.0 * (now - was) / was
            if abs(spread) < 0.05:
                spread = 0.0
            out.append(f"| `{r['id']}` | {r['host']} | {arm} | "
                       f"{grade_text(noise, r['host'], arm)} | "
                       f"{grade_text(was_noise, r['host'], arm)} | "
                       f"{fmt(now)} | {fmt(was)} | {fmt(spread)} % |")
    return "\n".join(out)


def render_phases(phases, artifact):
    """The decomposition: what the peak is made of, per arm, on two instruments.

    `peak, full build` is the ladder's plain run; `peak, codegen skipped` is the
    same compile with `-Zno-codegen`; the difference is codegen's share of the
    peak with no instrument in either operand. The last two columns are the
    `-Ztime-passes` run, whose peaks are inflated by its own rows and are quoted
    for shape only.
    """
    # One row per host the ladder measured: a phase run has no grade of its own when
    # the ladder has no row beside it, and the page promises a grade on every row.
    hosts = {r.get("host") for r in artifact.get("rungs") or []}
    runs = [r for r in phases.get("runs") or [] if r.get("host") in hosts]
    peaks = by_key(artifact)
    front = front_half(phases, artifact)
    noise = noise_of(artifact)
    out = ["| rung | host | grade | arm | peak, codegen skipped (MiB) | peak, full build (MiB) | "
           "codegen's share of the peak (MiB) | share of the peak | front half, forge ÷ rustc | "
           "codegen share, forge ÷ rustc | `codegen_crate` increment, instrumented (MiB) |",
           "|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|"]
    for r in sorted(runs, key=lambda r: (r["host"], r["lines"], r["arm"])):
        full = ((peaks.get((r["host"], f"tier-{r['tier']}")) or {}).get("arms") or {}).get(r["arm"])
        skip = r["nocodegen"]["peaks"]["tree_pss_kb"]
        if not full:
            out.append(f"| `{r['tier']}` | {r['host']} | {r['arm']} | {fmt(mib(skip))} | — | — | — | "
                       f"{fmt(mib((r.get('codegen') or {}).get('rss_start_kb')))} | "
                       f"{fmt(inc_of(r))} |")
            continue
        whole = full["peaks"]["tree_pss_kb"]
        share = whole - skip
        out.append(f"| `{r['tier']}` | {r['host']} | {phase_grade(noise, r)} | {r['arm']} | "
                   f"{fmt(mib(skip))} | {fmt(mib(whole))} | {fmt(mib(share))} | "
                   f"{fmt(100.0 * share / whole)} % | {ratio_text(front, r['host'], r['tier'], 'skip')} | "
                   f"{ratio_text(front, r['host'], r['tier'], 'share')} | "
                   f"{fmt(inc_of(r))} |")
    return "\n".join(out)


def phase_grade(noise, rec):
    """The phase run's own grade if it recorded one, else the ladder row's for that arm."""
    own = rec.get("noise") or {}
    if own.get("level"):
        load = (own.get("load") or {}).get("normalized")
        return f"{own['level']}{'' if own.get('claimable') else ', unpaired'}" + (
            f" (load {load:.2f}×)" if load is not None else "")
    return grade_text(noise, rec["host"], rec["arm"])


def front_half(phases, artifact):
    """Per (host, tier): the two arms' front-half readings and codegen shares.

    Both operands come from the artifacts, so the page can print a ratio instead
    of a sentence about one.
    """
    out = {}
    peaks = by_key(artifact)
    for r in phases.get("runs") or []:
        key = (r["host"], r["tier"])
        full = ((peaks.get((r["host"], f"tier-{r['tier']}")) or {}).get("arms") or {}).get(r["arm"])
        row = out.setdefault(key, {})
        row[r["arm"]] = {"skip": r["nocodegen"]["peaks"]["tree_pss_kb"],
                         "share": (full["peaks"]["tree_pss_kb"] - r["nocodegen"]["peaks"]["tree_pss_kb"])
                         if full else None}
    return out


def ratio_text(front, host, tier, which):
    row = front.get((host, tier)) or {}
    u, f = row.get("rustc") or {}, row.get("forge") or {}
    if not u.get(which) or not f.get(which):
        return "—"
    return f"{f[which] / u[which]:.4f}×"


def hello_rows(artifact, hello):
    """The hello rows this page may print: one per host the ladder measured.

    A device run of the same source has no grade beside it and would replace the
    CI row's ratio in both blocks, so the blocks read only the ladder's hosts.
    """
    hosts = {r.get("host") for r in artifact.get("rungs") or []}
    return [r for r in (hello or {}).get("runs") or [] if r.get("host") in hosts]


def render_claims(artifact, hello):
    """Their figure beside the one our instrument gives for the same claim.

    The claim column is quoted from their documentation and marked upstream; the
    ratio column is computed from this artifact, or says what would be needed to
    check it. A claim this ladder cannot reach gets `not measured` and the reason,
    never a figure inferred from a different basis.
    """
    rows = [r for r in sorted(artifact.get("rungs") or [], key=lambda r: (r["host"], r.get("lines") or 0))
            if "rustc" in (r.get("arms") or {}) and "forge" in (r.get("arms") or {})]
    cpu = []
    rlib = []
    for r in rows:
        u, f = r["arms"]["rustc"], r["arms"]["forge"]
        if u.get("cpu_s") and f.get("cpu_s"):
            cpu.append(u["cpu_s"] / f["cpu_s"])
        if u["bytes"]["total"] and f["bytes"]["total"]:
            rlib.append(f["bytes"]["total"] / u["bytes"]["total"])
    exe = None
    for row in hello_rows(artifact, hello):
        a, b = row["arms"].get("rustc"), row["arms"].get("forge")
        if a and b and a.get("exe_bytes"):
            exe = b["exe_bytes"] / a["exe_bytes"]
    cpu_cell = (f"{min(cpu):.2f}× to {max(cpu):.2f}× less (rustc ÷ forge CPU, "
                f"{len(cpu)} rungs)") if cpu else "not measured"
    rlib_cell = (f"{max(rlib):.3f}× to {min(rlib):.3f}× of rustc's rlib "
                 f"({len(rlib)} rungs)") if rlib else "not measured"
    out = ["| forge's claim | their figure (upstream) | what our instrument says | basis |",
           "|---|---|---|---|",
           f"| cold-build CPU | 3.1× less | {cpu_cell} | measured: `wait4` user+sys, both arms, "
           "one clean compile per rung |",
           f"| smaller binaries | 20-52% smaller | rlib {rlib_cell}; hello exe "
           f"{'—' if exe is None else f'{exe:.4f}× of rustc'} | measured: bytes on disk, same source |",
           "| no-op rebuild | 34 ms | not measured | a property of their crate store, not the "
           "backend; no rung here has a second build |",
           "| rustc built by forge | 89 MB against LLVM's 232 MB | not a memory figure | upstream: "
           "the size of the `rustc` binary they produced, which is not a build's memory |"]
    return "\n".join(out)


def render_cold(artifact, hello):
    """The claims that are not memory, measured the same way they are: CPU and bytes."""
    noise = noise_of(artifact)
    out = ["| rung | host | grades (rustc / forge) | rustc CPU (s) | forge CPU (s) | "
           "rustc bytes (B) | forge bytes (B) | forge ÷ rustc bytes |",
           "|---|---|---|---:|---:|---:|---:|---:|"]
    for r in sorted(artifact.get("rungs") or [], key=lambda r: (r["host"], r.get("lines") or 0)):
        a, b = r["arms"].get("rustc"), r["arms"].get("forge")
        if not (a and b):
            continue
        ratio = (b["bytes"]["total"] / a["bytes"]["total"]) if a["bytes"]["total"] else None
        out.append(f"| `{r['id']}` | {r['host']} | "
                   f"{grade_text(noise, r['host'], 'rustc')} / {grade_text(noise, r['host'], 'forge')} | "
                   f"{fmt(a.get('cpu_s'), 2)} | "
                   f"{fmt(b.get('cpu_s'), 2)} | {a['bytes']['total']:,} | {b['bytes']['total']:,} | "
                   f"{'—' if ratio is None else f'{ratio:.3f}×'} |")
    for row in hello_rows(artifact, hello):
        a, b = row["arms"].get("rustc"), row["arms"].get("forge")
        if not (a and b):
            continue
        ratio = b["exe_bytes"] / a["exe_bytes"] if a["exe_bytes"] else None
        out.append(f"| hello | {row['host']} | {grade_text(noise, row['host'], 'rustc')} / "
                   f"{grade_text(noise, row['host'], 'forge')} | "
                   f"{fmt(a.get('cpu_s'), 2)} | {fmt(b.get('cpu_s'), 2)} | "
                   f"{a['exe_bytes']:,} | {b['exe_bytes']:,} | "
                   f"{'—' if ratio is None else f'{ratio:.4f}×'} |")
    return "\n".join(out)


def render_ledger(artifact, phases):
    """The ledger's §13 rows, one per published figure, each naming its own cell."""
    rows = by_key(artifact)
    pr = {(r["host"], r["tier"], r["arm"]): r for r in phases.get("runs") or []}
    out = ["| # | Claim as worded | Artifact | Status | Reproduce |", "|---|---|---|---|---|"]
    n = 0
    g = "`python3 experiments/forge/scripts/forge_measure.py check`"

    def add(claim, art, status, repro=g):
        nonlocal n
        n += 1
        out.append(f"| FG-{n} | {claim} | {art} | {status} | {repro} |")

    # What ran, from the run's own record: the install block prints the pin, and a
    # ledger row should print what the arms reported.
    first = (artifact.get("rungs") or [{}])[0].get("arms") or {}
    ident = (first.get("forge") or {}).get("arm_identity") or {}
    if ident:
        add(f'"both arms ran rustc **{ident.get("release")}** ({str(ident.get("commit"))[:9]}), the '
            f'forge arm exec\'d by the wrapper sha256 `{str(ident.get("wrapper_sha256"))[:12]}…` '
            f'with backend sha256 `{str(ident.get("plugin_sha256"))[:12]}…`"',
            "`results/forge.json`, `rungs[*].arms[*].arm_identity`", "measured",
            "`python3 experiments/forge/scripts/forge_measure.py check`")

    for host, tid, label in (("ci", "tier-1m", "1M"), ("ci", "tier-250k", "250k")):
        r = rows.get((host, tid))
        if not r:
            continue
        u, f = (r.get("arms") or {}).get("rustc"), (r.get("arms") or {}).get("forge")
        if not (u and f and (u.get("peaks") or {}).get("tree_pss_kb")
                and (f.get("peaks") or {}).get("tree_pss_kb")):
            add(f'"{label}: an arm is missing from this rung"',
                f"`results/forge.json`, `rungs[host={host}, id={tid}]`", "unmeasured")
            continue
        a, b = mib(u["peaks"]["tree_pss_kb"]), mib(f["peaks"]["tree_pss_kb"])
        cell = f"`results/forge.json`, `rungs[host={host}, id={tid}]`"
        add(f'"{label}: rustc **{a:,.1f} MiB**, forge **{b:,.1f} MiB** (tree PSS)"', cell, "measured")
        add(f'"{label}: forge − rustc **{b - a:+,.1f} MiB ({100.0 * (b - a) / a:+.1f}%)**"',
            "same row, both operands printed", "measured (arithmetic)")
        cpu_note = ("every arm claimable" if all(
            (noise_of(artifact).get(f"{host}-{a}") or (None, False))[1] for a in ARMS)
            else "the host is unpaired for at least one arm; an observation, not a claim")
        add(f'"{label}: build CPU **{u["cpu_s"]:.2f} s** against **{f["cpu_s"]:.2f} s**, '
            f'**{u["cpu_s"] / f["cpu_s"]:.2f}× less**" ({cpu_note})',
            f"`results/forge.json`, `rungs[host={host}, id={tid}].arms[*].cpu_s`", "measured")
        pct = 100.0 * f["bytes"]["total"] / u["bytes"]["total"]
        add(f'"{label}: the rlib is **{pct:.1f}%** of rustc\'s '
            f'({f["bytes"]["total"]:,} B against {u["bytes"]["total"]:,} B)"',
            "same row, `bytes.total`", "measured")
    for tier, label in (("1m", "1M"), ("250k", "250k")):
        ru, fo = pr.get(("ci", tier, "rustc")), pr.get(("ci", tier, "forge"))
        if not (ru and fo):
            continue
        cell = f"`results/phases.json`, `runs[host=ci, tier={tier}]`"
        su = mib(ru["nocodegen"]["peaks"]["tree_pss_kb"])
        sf = mib(fo["nocodegen"]["peaks"]["tree_pss_kb"])
        add(f'"{label}: the front half is **{su:,.1f} MiB** (rustc) and **{sf:,.1f} MiB** (forge), '
            f'`-Zno-codegen`, medians of {len(ru["nocodegen"]["reps"])} reps — '
            f'**{100.0 * (sf - su) / su:+.1f}%**"', cell, "measured")
        cu, cf = inc_of(ru), inc_of(fo)
        if cu is None or cf is None:
            add(f'"{label}: `codegen_crate` rss pair is missing from an arm"',
                "same row, `codegen.rss_start_kb`/`rss_end_kb`", "unmeasured")
            continue
        add(f'"{label}: `codegen_crate` adds **{cu:,.1f} MiB** (rustc) and **{cf:,.1f} MiB** '
            f'(forge), instrumented — **{100.0 * (cf - cu) / cu:+.1f}%**"',
            "same row, `codegen.rss_start_kb`/`rss_end_kb`", "measured")
        add(f'"{label}: resident at `codegen_crate` start is '
            f'**{fmt(mib((ru.get("codegen") or {}).get("rss_start_kb")))} MiB** (rustc) and '
            f'**{fmt(mib((fo.get("codegen") or {}).get("rss_start_kb")))} MiB** (forge)"',
            "same row", "measured")
    add('"forge\'s 89 MB against LLVM\'s 232 MB is the size of the `rustc` binary it '
        'produced, not process memory"', "upstream: their benchmarks page",
        "unverified (not a memory figure, and not measured here)", "—")
    return "\n".join(out)


def read_prior():
    return read_json(PRIOR) if os.path.exists(PRIOR) else {}


def render(artifact, phases, readme, write=False):
    hello = read_json(os.path.join(HERE, "results", "hello.json")) \
        if os.path.exists(os.path.join(HERE, "results", "hello.json")) else {}
    blocks = {"install": render_install(artifact), "peaks": render_peaks(artifact),
              "repeats": render_repeats(artifact, read_prior()),
              "phases": render_phases(phases, artifact),
              "claims": render_claims(artifact, hello),
              "cold": render_cold(artifact, hello)}
    if not write:
        return blocks
    with open(readme) as f:
        text = f.read()
    for name, body in blocks.items():
        start, end = MARK_OPEN.format(name=name), MARK_CLOSE.format(name=name)
        if start not in text or end not in text:
            raise SystemExit(f"forge: README has no block marker for {name}")
        head, rest = text.split(start, 1)
        _, tail = rest.split(end, 1)
        text = head + start + "\n" + body + "\n" + end + tail
    with open(readme, "w") as f:
        f.write(text)
    if os.path.exists(LEDGER):
        with open(LEDGER) as f:
            ledger = f.read()
        if LEDGER_OPEN in ledger and LEDGER_CLOSE in ledger:
            head, rest = ledger.split(LEDGER_OPEN, 1)
            _, tail = rest.split(LEDGER_CLOSE, 1)
            # Build the text before opening the file: a renderer that raises must
            # not leave a truncated ledger behind, which is how this file was once
            # emptied by an exception inside the `open(..., "w")` argument list.
            body = render_ledger(artifact, phases)
            with open(LEDGER, "w") as f:
                f.write(head + LEDGER_OPEN + "\n" + body + "\n" + LEDGER_CLOSE + tail)
    return blocks


# -------------------------------------------------------------------- checking


def flags_of(rec):
    """A rung's arguments with the scratch root folded to one placeholder.

    The two arms write under `<work>/<arm>/...`, so that prefix is the only thing
    that legitimately differs in the command line. Replacing it keeps `-o`'s file
    name and the source's path inside the comparison: the earlier version dropped
    every absolute path and every `.rs`/`.rlib`, which would call two different
    output names the same compile.
    """
    out = []
    for arg in (rec.get("command") or [])[1:]:
        if os.sep in arg:
            arg = os.sep.join("<arm>" if part in ARMS else part for part in arg.split(os.sep))
        out.append(arg)
    return out


WORD_FIGURES = ("half third fourth fifth sixth seventh eighth ninth tenth eleventh twelfth "
                "thirteenth fourteenth fifteenth sixteenth seventeenth eighteenth nineteenth "
                "twentieth hundredth thousandth zero one two three four five six seven eight "
                "nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen "
                "nineteen twenty thirty forty fifty sixty seventy eighty ninety hundred "
                "thousand").split()


def worded_figures(text):
    """A percentage spelled out in words escapes a check that reads decimal literals.

    "half a percent" and "thirty percent" are the same claim as `0.5 %` and `30 %`,
    and a reader takes them as one, so the prose either prints the decimal a block
    holds or says it without a figure at all.
    """
    import re as _re
    pat = r"\b(" + "|".join(WORD_FIGURES) + r")\b(?:(?!\bper[ -]?cent\b)\W+\w+){0,3}" \
          r"\W+\bper[ -]?cent\b"
    return [m.group(0) for m in _re.finditer(pat, text, _re.I)]


RUNG_NUMBERS = {"one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7,
                "eight": 8, "nine": 9, "ten": 10, "eleven": 11, "twelve": 12,
                "thirteen": 13, "fourteen": 14, "fifteen": 15, "sixteen": 16,
                "seventeen": 17, "eighteen": 18, "nineteen": 19, "twenty": 20}


def rung_counts(text, artifact):
    """A count of rungs in the prose is a claim about the artifact's own rows."""
    import re as _re
    have = len(artifact.get("rungs") or [])
    out = []
    for m in _re.finditer(r"\b(\w+)\s+rungs?\b", text, _re.I):
        word = m.group(1).lower()
        want = RUNG_NUMBERS.get(word)
        if want is None and word.isdigit():
            want = int(word)
        if want is None:
            continue
        if want != have:
            out.append(f"{m.group(0)!r} — the artifact carries {have} rungs")
    return out


def whole_percentages(text):
    """A percentage written without a decimal is the same claim and the same escape.

    The blocks print percentages to one decimal (`20.8 %`) and ratios to four, so a
    prose `30 %` has no cell it could be held against; the prose writes the decimal
    the block prints, or says the thing without a figure.
    """
    import re as _re
    return [m.group(0) for m in _re.finditer(
        r"(?<![\d.])\d[\d,]*\s?(?:%|per[ -]?cent\b|pct\b)", text)]


def problems_for(artifact, phases, readme_path, hello=None):
    problems = []
    pin_short = read_json(PIN)["rustc_commit"]
    rows = artifact.get("rungs") or []
    if not rows:
        problems.append("artifact: no rungs measured")
    # The repeat table rests on two readings of one arm, and both are artifacts: the
    # one this run wrote and the one it measured on top of. A row that carries its
    # own prior is a figure with no run behind it, and a prior that is this run's
    # own file is a spread of zero dressed as a repeat.
    prior = read_prior()
    for r in rows:
        for arm, rec in (r.get("arms") or {}).items():
            if rec.get("prior"):
                problems.append(f"{r['host']}/{r['id']}/{arm}: the row carries its own prior; "
                                "the prior reading is results/forge-prior.json")
    if rows and not (prior.get("rungs") or []):
        problems.append("repeats: no prior artifact at results/forge-prior.json")
    else:
        was_by = prior_index(prior)
        for r in rows:
            for arm in ARMS:
                rec = (r.get("arms") or {}).get(arm) or {}
                old = was_by.get((r.get("host"), r.get("id"), arm)) or {}
                if not rec.get("peaks"):
                    continue
                if not (old.get("peaks") or {}).get("tree_pss_kb"):
                    problems.append(f"repeats: {r['host']}/{r['id']}/{arm}: no prior reading "
                                    "in results/forge-prior.json")
                    continue
                # One identical peak is enough: two real readings of the same crate on
                # the same kernel agree to the kilobyte, never to the byte.
                if old["peaks"]["tree_pss_kb"] == rec["peaks"]["tree_pss_kb"]:
                    problems.append(f"repeats: {r['host']}/{r['id']}/{arm}: the prior reading is "
                                    "this run's own reading, so the row was never repeated")
                if rec.get("measured_in_this_run") is not True:
                    problems.append(f"repeats: {r['host']}/{r['id']}/{arm}: this reading was not "
                                    "measured by the run that wrote the artifact")
                was_commit = rustc_commit_of(old)
                if not was_commit.startswith(pin_short):
                    problems.append(f"repeats: {r['host']}/{r['id']}/{arm}: the prior reading "
                                    f"was not the pinned rustc ({was_commit or 'no compiler line'})")
                if (old.get("source") or {}).get("sha256") != (rec.get("source") or {}).get("sha256"):
                    problems.append(f"repeats: {r['host']}/{r['id']}/{arm}: the prior reading "
                                    "compiled a different source")
    for r in rows:
        arms = r.get("arms") or {}
        for arm in ARMS:
            if arm not in arms:
                problems.append(f"{r['host']}/{r['id']}: no {arm} row")
        if len(arms) < 2:
            continue
        a, b = arms["rustc"], arms["forge"]
        if not (a.get("bytes") or {}).get("total") or not (b.get("bytes") or {}).get("total"):
            problems.append(f"{r['host']}/{r['id']}: an arm wrote no rlib")
        # The same crate, byte for byte, and the same flags: only the compiler differs.
        if (a.get("source") or {}).get("sha256") != (b.get("source") or {}).get("sha256"):
            problems.append(f"{r['host']}/{r['id']}: the two arms compiled different sources")
        if flags_of(a) != flags_of(b):
            problems.append(f"{r['host']}/{r['id']}: the arms ran different flags")
        if (a.get("compiler") or {}).get("rustc") != (b.get("compiler") or {}).get("rustc"):
            problems.append(f"{r['host']}/{r['id']}: the arms ran different rustc versions")
        # The identity is what makes "one flag different" a fact: same rustc commit
        # on both arms, and the backend present on exactly one of them.
        ia, ib = a.get("arm_identity") or {}, b.get("arm_identity") or {}
        if not ia or not ib:
            problems.append(f"{r['host']}/{r['id']}: an arm records no compiler identity")
        else:
            if not str(ia.get("commit") or "").startswith(pin_short) or \
                    not str(ib.get("commit") or "").startswith(pin_short):
                problems.append(f"{r['host']}/{r['id']}: an arm is not the pinned rustc "
                                f"({ia.get('commit')} / {ib.get('commit')} vs {pin_short})")
            if ia.get("commit") != ib.get("commit") or ia.get("release") != ib.get("release"):
                problems.append(f"{r['host']}/{r['id']}: the arms are different rustc builds "
                                f"({ia.get('commit')} vs {ib.get('commit')})")
            if ia.get("codegen_backend") or ia.get("plugin_sha256"):
                problems.append(f"{r['host']}/{r['id']}: the rustc arm carries a codegen backend")
            if ib.get("plugin_sha256") != (read_json(PIN)["plugin_sha256"]):
                problems.append(f"{r['host']}/{r['id']}: the forge arm's backend is not the pin")
            if ib.get("wrapper_sha256") != sha256_file(WRAPPER):
                problems.append(f"{r['host']}/{r['id']}: the forge arm ran a wrapper that is "
                                "not the one in the tree")
        if a.get("exit") != 0 or b.get("exit") != 0:
            problems.append(f"{r['host']}/{r['id']}: an arm exited non-zero")
        for arm, rec in arms.items():
            for basis in ("tree_pss_kb", "sum_vmhwm_kb"):
                if not (rec.get("peaks") or {}).get(basis):
                    problems.append(f"{r['host']}/{r['id']}/{arm}: {basis} is zero or absent")
            curve = rec.get("curve") or {}
            path = os.path.join(DENOMINATOR_DIR, curve.get("path") or "")
            if not curve.get("path") or not os.path.exists(path):
                problems.append(f"{r['host']}/{r['id']}/{arm}: curve missing")
                continue
            if sha256_file(path) != curve.get("sha256"):
                problems.append(f"{r['host']}/{r['id']}/{arm}: curve sha256 moved")
            peaks = curve_peaks(path)
            if peaks["pss_kb"] != (rec.get("peaks") or {}).get("tree_pss_kb"):
                problems.append(f"{r['host']}/{r['id']}/{arm}: peak is not the curve's maximum")
            if peaks["hwm_kb"] != (rec.get("peaks") or {}).get("sum_vmhwm_kb"):
                problems.append(f"{r['host']}/{r['id']}/{arm}: ΣVmHWM is not the curve's maximum")

    install = artifact.get("install") or {}
    pin = read_json(PIN)
    if install.get("plugin_sha256") != pin["plugin_sha256"]:
        problems.append("install: the artifact names a different backend than pin.json")
    if install.get("release") != pin["release"]:
        problems.append("install: the artifact names a different release than pin.json")

    runs = phases.get("runs") or []
    if not runs:
        problems.append("phases: no instrumented run")
    for r in runs:
        if not (r.get("codegen") or {}).get("rss_start_kb") or not (r.get("codegen") or {}).get("rss_end_kb"):
            problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: no codegen_crate rss pair")
        for key in ("nocodegen", "instrumented"):
            if not ((r.get(key) or {}).get("peaks") or {}).get("tree_pss_kb"):
                problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: {key} peak is zero")
        # Every rep has to have run, and every compile has to have exited 0: the
        # front-half reading is a median of these, and a rep that died wrote no
        # addressed reading at all.
        reps = (r.get("nocodegen") or {}).get("reps") or []
        if not reps:
            problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: no "
                            "-Zno-codegen rep, so the front-half reading has no denominator")
        for i, rep in enumerate(reps):
            if rep.get("exit") != 0:
                problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: "
                                f"-Zno-codegen rep {i + 1} exited {rep.get('exit')}")
        if (r.get("instrumented") or {}).get("exit") != 0:
            problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: the instrumented "
                            f"compile exited {(r.get('instrumented') or {}).get('exit')}")
        if (r.get("max_rss_end_kb") or 0) < ((r.get("codegen") or {}).get("rss_end_kb") or 0):
            problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: codegen end is not the table maximum")
        ident = r.get("arm_identity") or {}
        if not ident:
            problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: no compiler identity")
        elif r["arm"] == "forge":
            if ident.get("plugin_sha256") != read_json(PIN)["plugin_sha256"]:
                problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: backend is not the pin")
            if ident.get("wrapper_sha256") != sha256_file(WRAPPER):
                problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: wrapper is not the one in the tree")
        elif ident.get("plugin_sha256"):
            problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: the rustc arm carries a backend")
        passes = r.get("passes") or {}
        path = os.path.join(HERE, passes.get("path") or "")
        if not passes.get("path") or not os.path.exists(path):
            problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: pass table missing")
        else:
            if sha256_file(path) != passes.get("sha256"):
                problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: pass table moved")
            with open(path) as f:
                head = f.readline()
                kept = sum(1 for line in f if line.startswith("time: "))
            if kept != passes.get("rows_kept"):
                problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: the table keeps "
                                f"{kept} rows, the artifact says {passes.get('rows_kept')}")
            if passes.get("rows_kept", 0) + passes.get("rows_dropped", 0) != passes.get("rows_total"):
                problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: kept + dropped != total")
            if "total" not in head or str(passes.get("rows_total")) not in head:
                problems.append(f"phases: {r['host']}/{r['tier']}/{r['arm']}: the table header "
                                "does not state how many rows it dropped")
    # `-Zno-codegen` runs no backend, so the two arms' skipped peaks are one
    # measurement of the front half twice. A gap is the arms not being
    # like-with-like, which is the thing this whole experiment rests on.
    ladder_hosts = {r.get("host") for r in artifact.get("rungs") or []}
    for run in runs:
        if run.get("host") not in ladder_hosts:
            problems.append(f"phases: {run.get('host')}/{run.get('tier')}/{run.get('arm')}: the "
                            "ladder has no row on that host, so the page has no grade for this run")
    index = {(r["host"], r["tier"], r["arm"]): r for r in runs}
    for (host, tier, arm) in list(index):
        if arm != "rustc":
            continue
        a = index.get((host, tier, "rustc"))
        b = index.get((host, tier, "forge"))
        if not b:
            problems.append(f"phases: {host}/{tier}: no forge run beside the rustc run")
            continue
        ca = (a.get("arm_identity") or {}).get("commit")
        cb = (b.get("arm_identity") or {}).get("commit")
        if ca and cb and ca != cb:
            problems.append(f"phases: {host}/{tier}: the arms are different rustc builds")
        for run in (a, b):
            was = rustc_commit_of(run)
            if not was.startswith(pin_short):
                problems.append(f"phases: {host}/{tier}/{run.get('arm')}: the decomposition was "
                                f"measured on rustc {was or 'unknown'}, not the pin")
        u = (a.get("nocodegen") or {}).get("peaks", {}).get("tree_pss_kb") or 0
        f = (b.get("nocodegen") or {}).get("peaks", {}).get("tree_pss_kb") or 0
        if u and abs(f - u) / u > 0.005:
            problems.append(f"phases: {host}/{tier}: the arms' codegen-skipped peaks differ by "
                            f"{100.0 * (f - u) / u:.1f}%, so they are not one front half "
                            "(the gate allows 0.5%)")

    hello_path = os.path.join(HERE, "results", "hello.json")
    if hello is None and os.path.exists(hello_path):
        hello = read_json(hello_path)
    if hello is not None:
        if not hello.get("runs"):
            problems.append("hello: no run")
        hosts = {r.get("host") for r in artifact.get("rungs") or []}
        for run in hello.get("runs") or []:
            if run.get("host") not in hosts:
                problems.append(f"hello: {run.get('host')}: the ladder has no row on that host, "
                                "so the page has no grade for this row")
            for arm in ARMS:
                rec = (run.get("arms") or {}).get(arm)
                if not rec or not rec.get("exe_bytes"):
                    problems.append(f"hello: {run.get('host')}/{arm} wrote no executable")
                    continue
                if rec.get("exit") != 0:
                    problems.append(f"hello: {run.get('host')}/{arm} exited {rec.get('exit')}")
                ident = rec.get("identity") or {}
                if not str(ident.get("commit") or "").startswith(pin_short):
                    problems.append(f"hello: {run.get('host')}/{arm} is not the pinned rustc")
                if arm == "forge":
                    if ident.get("plugin_sha256") != read_json(PIN)["plugin_sha256"]:
                        problems.append(f"hello: {run.get('host')}/forge: backend is not the pin")
                    if ident.get("wrapper_sha256") != sha256_file(WRAPPER):
                        problems.append(f"hello: {run.get('host')}/forge: wrapper is not the one "
                                        "in the tree")
                elif ident.get("plugin_sha256"):
                    problems.append(f"hello: {run.get('host')}/rustc: the rustc arm carries a backend")
    else:
        problems.append("hello: no artifact")

    # The README comparison is the only thing --no-readme skips: everything above,
    # the hello attestation included, runs in the CI job too.
    if readme_path is None:
        return problems

    blocks = render(artifact, phases, readme_path, write=False)
    with open(readme_path) as f:
        text = f.read()
    # Every decimal in the prose has to be one the blocks hold: a sentence that
    # states a figure is a claim, and a claim the block does not carry is typed.
    import re as _re
    outside = text
    for name in BLOCKS:
        start, end = MARK_OPEN.format(name=name), MARK_CLOSE.format(name=name)
        if start in outside and end in outside:
            head, rest = outside.split(start, 1)
            _, tail = rest.split(end, 1)
            outside = head + tail
    held = set()
    for body in blocks.values():
        held.update(_re.findall(r"\d[\d,]*\.\d+", body))
    for figure in sorted(set(_re.findall(r"\d[\d,]*\.\d+", outside))):
        if figure not in held:
            problems.append(f"README: prose states {figure}, which no block holds")
    for phrase in worded_figures(outside):
        problems.append(f"README: prose states {phrase!r} in words, which no block can "
                        "be held against; write the decimal the block prints")
    for phrase in whole_percentages(outside):
        problems.append(f"README: prose states {phrase!r} without a decimal, which no block "
                        "can be held against; write the decimal the block prints")
    # A command line is not prose: `--tiers 250k --merge # the decomposition at one
    # rung` counts rungs in a flag, not in a sentence.
    import re as _re2
    prose_only = _re2.sub(r"```.*?```", "", outside, flags=_re2.S)
    for phrase in rung_counts(prose_only, artifact):
        problems.append(f"README: prose says {phrase}")
    if os.path.exists(LEDGER):
        with open(LEDGER) as f:
            ledger = f.read()
        if LEDGER_OPEN in ledger and LEDGER_CLOSE in ledger:
            got = ledger.split(LEDGER_OPEN, 1)[1].split(LEDGER_CLOSE, 1)[0].strip("\n")
            if got != render_ledger(artifact, phases):
                problems.append("ledger: the forge rows differ from the artifact")
            # The section's prose is gated the same way the page's is: a figure the
            # rendered rows do not hold is a typed claim.
            section = ledger.split("## 14. The backend swap", 1)[-1].split("\n## ", 1)[0]
            prose = section.replace(got, "")
            held = set(_re.findall(r"\d[\d,]*\.\d+", got))
            for figure in sorted(set(_re.findall(r"\d[\d,]*\.\d+", prose))):
                if figure not in held:
                    problems.append(f"ledger: section 14 prose states {figure}, "
                                    "which no rendered row holds")
            for phrase in worded_figures(prose):
                problems.append(f"ledger: section 14 prose states {phrase!r} in words, "
                                "which no rendered row can be held against")
            for phrase in whole_percentages(prose):
                problems.append(f"ledger: section 14 prose states {phrase!r} without a "
                                "decimal, which no rendered row can be held against")
            for phrase in rung_counts(prose, artifact):
                problems.append(f"ledger: section 14 prose says {phrase}")
        else:
            problems.append("ledger: no rendered block marker for the forge rows")
    for name, body in blocks.items():
        start, end = MARK_OPEN.format(name=name), MARK_CLOSE.format(name=name)
        if start not in text or end not in text:
            problems.append(f"README: no block marker for {name}")
            continue
        got = text.split(start, 1)[1].split(end, 1)[0].strip("\n")
        if got != body:
            problems.append(f"README: block {name} differs from the artifact")
    return problems


def curve_peaks(path):
    """The curve's own maxima, re-read positionally: t_ms, rss_kb, pss_kb, vmhwm_sum_kb."""
    pss_kb = hwm_kb = 0
    with open(path) as f:
        next(f)
        for line in f:
            cells = line.strip().split(",")
            if len(cells) != 4:
                continue
            pss_kb = max(pss_kb, int(float(cells[2])))
            hwm_kb = max(hwm_kb, int(float(cells[3])))
    return {"pss_kb": pss_kb, "hwm_kb": hwm_kb}


def cmd_check(args):
    artifact = read_json(args.artifact)
    phases = read_json(args.phases) if os.path.exists(args.phases) else {"runs": []}
    readme = None if args.no_readme else args.readme
    problems = problems_for(artifact, phases, readme)
    if args.require_new:
        rid = os.environ.get("GITHUB_RUN_ID")
        if not rid:
            problems.append("artifact: --require-new needs GITHUB_RUN_ID, which only the job "
                            "that measured has; a committed artifact proves nothing")
        else:
            fresh = [r for r in artifact.get("rungs") or []
                     if all((r.get("arms") or {}).get(a, {}).get("run_id") == rid for a in ARMS)]
            if not fresh:
                stale = sorted({str((r.get("arms") or {}).get(a, {}).get("run_id"))
                                for r in artifact.get("rungs") or [] for a in ARMS})
                problems.append("artifact: this run measured no rung on both arms "
                                "(every row came from a merge or an earlier run; "
                                f"run ids on file: {stale})")
    emit({"ok": not problems, "problems": problems,
          "rungs": len(artifact.get("rungs") or []),
          "phase_runs": len(phases.get("runs") or [])}, args)
    return 0 if not problems else 2


def cmd_render(args):
    artifact = read_json(args.artifact)
    phases = read_json(args.phases) if os.path.exists(args.phases) else {"runs": []}
    blocks = render(artifact, phases, args.readme, write=not args.out)
    if args.out:
        with open(args.out, "w") as f:
            for name in BLOCKS:
                f.write(f"## {name}\n\n{blocks[name]}\n\n")
    emit({"ok": True, "blocks": list(blocks)}, args)
    return 0


def emit(payload, args):
    if getattr(args, "text", False):
        print(json.dumps(payload, indent=2))
    else:
        print(json.dumps(payload, indent=None if getattr(args, "compact", False) else 2))


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def add(name, fn, help_text):
        p = sub.add_parser(name, help=help_text)
        p.add_argument("--text", action="store_true")
        p.add_argument("--compact", action="store_true")
        p.set_defaults(fn=fn)
        return p

    p = add("run", cmd_run, "measure both arms over the selected rungs and render the page")
    p.add_argument("--arms", default="rustc,forge")
    p.add_argument("--rungs", default="all")
    p.add_argument("--work")
    p.add_argument("--merge", action="store_true")
    p.add_argument("--progress", action="store_true")

    p = add("render", cmd_render, "render the README blocks from the artifacts")
    p.add_argument("--artifact", default=ARTIFACT)
    p.add_argument("--phases", default=PHASES)
    p.add_argument("--readme", default=README)
    p.add_argument("--out")

    p = add("check", cmd_check, "re-derive every block and gate the artifacts; exit 2 on drift")
    p.add_argument("--artifact", default=ARTIFACT)
    p.add_argument("--require-new", action="store_true",
                   help="also require that this run measured at least one rung, so a merged "
                        "artifact cannot pass on rows an earlier run wrote")
    p.add_argument("--phases", default=PHASES)
    p.add_argument("--readme", default=README)
    p.add_argument("--no-readme", action="store_true",
                   help="gate the artifacts and their curves only; a CI run is not rendered "
                        "into the committed page")

    args = ap.parse_args(argv)
    try:
        return args.fn(args)
    except SystemExit as exc:
        if isinstance(exc.code, int) and exc.code in (0, None):
            raise
        emit({"ok": False, "error": str(exc.code)}, args)
        return 2


if __name__ == "__main__":
    sys.exit(main())
