#!/usr/bin/env python3
"""Measure what share of the ecosystem a compiler subset can compile.

The coverage plan (`coverage/plan.json`) is a list of crates by download rank
sliced into tiers (`top-100`, `top-1k`, `top-10k`). Each crate is compiled to
metadata only -- `cargo check`, the profile that writes `.rmeta` and no object
code -- under the installed stable toolchain with `RUSTC_BOOTSTRAP=1`, and
recorded as compiled, failed (with its first error code), unavailable, or
declined. Only `failed` is a coverage exclusion; a crate whose dependency is
missing from the local cache is unavailable, never excluded.

  ./scripts/coverage.py fetch --top 10000          # rank metadata, committed
  ./scripts/coverage.py plan --tier top-100 --source cache
  ./scripts/coverage.py run  --tier top-100 --source cache --budget-s 600
  ./scripts/coverage.py report --run latest

`--source cache` builds crates already unpacked in the local registry cache with
`--offline`, so the device never downloads a crate; `--source network` resolves
the pinned versions from crates.io and is what CI runs. One JSON object on
stdout; `--text` prints the markdown report; exit 0 when the tier was measured,
3 when the budget ran out, 2 on bad input or a broken harness.
"""

import argparse
import glob
import json
import math
import os
import re
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from harness.core import coverage, util  # noqa: E402

WORK = "coverage/work"
PLANS = "coverage/plans"


def _emit(obj, args, text_fn=None):
    if getattr(args, "text", False) and text_fn:
        print(text_fn(obj))
    else:
        json.dump(obj, sys.stdout, indent=None if getattr(args, "compact", False) else 2)
        sys.stdout.write("\n")


def _fail(message: str, code: int = 2, **extra):
    json.dump({"error": message, **extra}, sys.stdout)
    sys.stdout.write("\n")
    sys.exit(code)


def _log(enabled):
    return (lambda m: print(m, file=sys.stderr, flush=True)) if enabled else (lambda m: None)


# --- toolchain --------------------------------------------------------------


def active_toolchain() -> str | None:
    """The installed toolchain this host runs by default, pinned by exact name.

    Resolved without RUSTUP_TOOLCHAIN in its own env: handing rustup the channel
    name `stable` is what makes it sync a fresh toolchain, and a coverage run has
    to measure the toolchain the box already has.
    """
    env = {k: v for k, v in os.environ.items() if k != "RUSTUP_TOOLCHAIN"}
    try:
        done = subprocess.run(["rustup", "show", "active-toolchain"], env=env,
                              capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.SubprocessError):
        return None
    out = (done.stdout or "").strip().splitlines()
    if done.returncode != 0 or not out:
        return None
    return out[0].split()[0] or None


def rustc_facts(toolchain: str | None) -> dict:
    env = {k: v for k, v in os.environ.items() if k != "RUSTUP_TOOLCHAIN"}
    if toolchain:
        env["RUSTUP_TOOLCHAIN"] = toolchain
    facts = {}
    for key, argv in (("rustc", ["rustc", "-vV"]), ("cargo", ["cargo", "-V"])):
        try:
            done = subprocess.run(argv, env=env, capture_output=True, text=True, timeout=60)
            text = done.stdout or done.stderr
            facts[key] = text.splitlines()[0] if done.returncode == 0 and text else ""
            facts[key + "_ok"] = done.returncode == 0
        except (OSError, subprocess.SubprocessError):
            facts[key], facts[key + "_ok"] = "", False
    return facts


# --- crate sources ----------------------------------------------------------


def cached_source(name: str, version: str) -> str | None:
    """The unpacked source of a crate in the local registry cache, or None.

    The pinned version is preferred; a different cached version is accepted
    because the cache is what the host has, and the version used is recorded.
    """
    bases = glob.glob(os.path.expanduser("~/.cargo/registry/src/*"))
    want = f"{name}-{version}"
    for base in bases:
        exact = os.path.join(base, want)
        if os.path.isfile(os.path.join(exact, "Cargo.toml")):
            return exact
    found = [p for base in bases for p in glob.glob(os.path.join(base, name + "-[0-9]*"))
             if os.path.isfile(os.path.join(p, "Cargo.toml"))]
    return sorted(found, key=_version_key, reverse=True)[0] if found else None


def _version_key(path: str):
    """Sort key for a cached crate directory: a release sorts above its pre-releases."""
    m = re.search(r"-(\d+(?:\.\d+)*)(?:[-+]([0-9A-Za-z.+-]+))?$", os.path.basename(path))
    if not m:
        return ((), 0, "")
    numbers = tuple(int(x) for x in m.group(1).split("."))
    tail = m.group(2) or ""
    return (numbers, 1 if not tail else 0, tail)


def version_of(source_dir: str, name: str) -> str:
    """The version a cached source directory holds."""
    return os.path.basename(source_dir)[len(name) + 1:]


def prepare(root: str, tier: str, row: dict, source: str) -> tuple[str, str | None]:
    """A fresh build directory for one crate, as this driver's dependency.

    The crate is pulled in as a dependency, not as the root: cargo then never
    resolves its dev-dependencies (which a metadata build does not compile) and
    the crate is built exactly as the ecosystem consumes it. `check` rebuilds
    just this crate's unit so its own compile time is the weight recorded.
    """
    directory = os.path.join(root, WORK, tier, f"{row['rank']:05d}-{row['name']}")
    _rmtree(os.path.join(directory, "result.json"))
    os.makedirs(os.path.join(directory, "src"), exist_ok=True)
    version, dep, src = (row["version"],
                         f'{row["name"]} = {{ version = "={row["version"]}" }}', "")
    if source == "cache":
        src = cached_source(row["name"], row["version"])
        if not src:
            util.write_json(os.path.join(directory, "meta.json"),
                            {**row, "tier": tier, "source": source,
                             "unavailable": "not-in-local-cache"})
            return directory, "not-in-local-cache"
        version = version_of(src, row["name"])
        dep = f'{row["name"]} = {{ path = "{src}" }}'
    with open(os.path.join(directory, "Cargo.toml"), "w") as f:
        f.write(f'[package]\nname = "{_pkg_name(row["rank"], row["name"])}"\n'
                f'version = "0.0.0"\nedition = "2021"\npublish = false\n\n'
                f'[lib]\npath = "src/lib.rs"\n\n'
                f'[dependencies]\n{dep}\n\n'
                f'[workspace]\n')
    with open(os.path.join(directory, "src", "lib.rs"), "w") as f:
        f.write("#![allow(unused)]\npub fn busty_probe() {}\n")
    util.write_json(os.path.join(directory, "meta.json"),
                    {**row, "tier": tier, "source": source, "version_used": version,
                     "crate_dir": src if source == "cache" else ""})
    return directory, None


def _pkg_name(rank: int, name: str) -> str:
    return f"cov_{rank:05d}_" + re.sub(r"[^A-Za-z0-9_]", "_", name)


def _rmtree(path: str):
    if os.path.isdir(path):
        import shutil
        shutil.rmtree(path, ignore_errors=True)
    elif os.path.exists(path):
        os.remove(path)


# --- one measurement --------------------------------------------------------


def _empty(status: str, reason: str = "", detail: str = "") -> dict:
    return {"status": status, "reason": reason, "detail": detail, "error_code": None,
            "first_error": "", "error_origin": None, "error_count": 0,
            "cargo_exit": None, "cargo_elapsed_s": None, "unit_s": None,
            "weight_source": None, "rmeta_bytes": None, "wall_s": 0.0,
            "checked": util.iso(), "version_used": None}


def _target() -> str:
    return os.path.join(ROOT, WORK, "target")


def _cargo_env(args) -> dict:
    env = dict(os.environ)
    if args.toolchain:
        env["RUSTUP_TOOLCHAIN"] = args.toolchain
    else:
        env.pop("RUSTUP_TOOLCHAIN", None)
    env.update({"RUSTC_BOOTSTRAP": "1", "CARGO_TERM_COLOR": "never",
                "CARGO_INCREMENTAL": "0", "CARGO_TARGET_DIR": args.target_dir or _target(),
                "LC_ALL": "C", "LANG": "C"})
    if args.offline:
        env["CARGO_NET_OFFLINE"] = "true"
    return env


def check(args) -> int:
    """Compile one prepared crate to metadata and record the outcome.

    Always exits 0 once the measurement finished: a crate that fails to compile
    is a successful measurement of a failing crate, and `busty run` must not
    read it as a broken harness. The cargo exit code is data in `result.json`.
    """
    directory = os.path.abspath(args.dir)
    meta = util.read_json(os.path.join(directory, "meta.json"))
    if not meta:
        _fail(f"no meta.json under {directory}")
    out_path = os.path.join(directory, "result.json")
    if not meta.get("version_used"):
        util.write_json(out_path, {**_empty("unavailable", "not-in-local-cache"),
                                   "toolchain": args.toolchain,
                                   "version_used": meta.get("version")})
        return 0
    target = args.target_dir or _target()
    os.makedirs(target, exist_ok=True)
    env = _cargo_env(args)
    manifest = os.path.join(directory, "Cargo.toml")
    name = meta["name"]
    # The crate is a dependency, so its unit is usually already in the shared
    # target dir from another crate's tree. Removing just this package's
    # artifacts makes this a fresh compile of the crate while every dependency
    # stays warm, which is what lets --timings price the crate's own work.
    clean_exit = None
    try:
        cleaned = subprocess.run(["cargo", "clean", "-p", name, "--manifest-path", manifest],
                                 cwd=directory, env=env, capture_output=True, text=True,
                                 timeout=min(120.0, args.timeout_s))
        clean_exit = cleaned.returncode
    except (OSError, subprocess.SubprocessError) as exc:
        clean_exit = f"error: {str(exc)[:120]}"
    argv = ["cargo", "check", "--message-format=json", "--timings",
            "--manifest-path", manifest]
    started = time.time()
    timed_out = False
    try:
        done = subprocess.run(argv, cwd=directory, env=env, capture_output=True,
                              text=True, timeout=args.timeout_s)
        code, out, err = done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired as exc:
        timed_out, code, out, err = _timed_out(exc)
    except OSError as exc:
        code, out, err = None, "", str(exc)
    wall = round(time.time() - started, 3)

    if timed_out:
        events = {"errors": [], "finished": None}
        outcome = _empty("declined", f"timeout after {args.timeout_s} s")
    elif code is None:
        events = {"errors": [], "finished": None}
        outcome = _empty("unavailable", "harness", err[:300])
    else:
        events = coverage.parse_events(out.splitlines())
        outcome = coverage.classify(code, events, err[-400_000:] if err else "",
                                    crate_dir=meta.get("crate_dir") or "", crate=name)
    weights = unit_weights(target, name)
    artifacts = coverage.crate_artifacts(events, name, meta.get("version_used") or "")
    rmeta, rmeta_source = (coverage.metadata_bytes(artifacts)
                           if outcome["status"] == "compiled" else (None, None))
    util.write_json(out_path, {
        **outcome, "cargo_exit": code,
        "cargo_elapsed_s": (events.get("finished") or {}).get("elapsed_s"),
        "unit_s": weights.get("unit_s"), "unit_targets": weights.get("targets"),
        "weight_source": "cargo-timings" if weights.get("unit_s") is not None else None,
        "rmeta_source": rmeta_source,
        "wall_s": wall, "rmeta_bytes": rmeta, "checked": util.iso(),
        "toolchain": args.toolchain, "version_used": meta.get("version_used"),
        "clean_exit": clean_exit,
    })
    if args.progress:
        print(f"{meta['rank']:>5} {name:<40} {outcome['status']:<12} "
              f"{outcome.get('error_code') or outcome.get('reason') or '':<20} "
              f"{wall:6.1f}s rmeta={_kb(rmeta)}", file=sys.stderr, flush=True)
    return 0


def _timed_out(exc):
    decode = lambda v: v.decode() if isinstance(v, bytes) else (v or "")
    return True, None, decode(exc.stdout), decode(exc.stderr)


def _kb(value) -> str:
    return "-" if not value else f"{value / 1024:.0f}K"


_UNITS = re.compile(r"(?:const\s+)?UNIT_DATA\s*=\s*(\[.*?\]);", re.S)


def unit_weights(target: str, name: str) -> dict:
    """Cargo's own seconds for this crate's compile units, from `--timings`.

    Only the crate's code counts: its build script is excluded, because the
    coverage question is the crate's source, not its environment probe. The
    newest report under the target dir belongs to this invocation, since the
    runner is sequential and cargo writes a fresh file for each build.
    """
    files = [p for p in glob.glob(os.path.join(target, "cargo-timings", "cargo-timing-*.html"))
             if not p.endswith("/cargo-timing.html")]
    if not files:
        return {}
    path = max(files, key=lambda p: os.path.getmtime(p))
    try:
        with open(path, errors="replace") as f:
            text = f.read()
    except OSError:
        return {}
    match = _UNITS.search(text)
    if not match:
        return {}
    try:
        units = json.loads(match.group(1))
    except json.JSONDecodeError:
        return {}
    mine = [u for u in units if u.get("name") == name
            and "build-script" not in str(u.get("target", ""))
            and "run-custom-build" not in str(u.get("mode", ""))]
    if not mine:
        return {}
    return {"unit_s": round(sum(float(u.get("duration") or 0.0) for u in mine), 4),
            "targets": sorted({str(u.get("target", "")).strip() or "lib" for u in mine}),
            "version": mine[0].get("version")}


def window(entries: list[dict], offset: int, limit: int | None) -> list[dict]:
    """The ranks this run measures: `offset` into the tier, `limit` of them, or all.

    `limit=None` means the whole rest of the tier. A limit of 0 would mean "measure
    nothing", which no run ever wants, so it is not a value the flag produces.
    """
    end = offset + limit if limit else None
    return entries[offset:end]


# --- plan generation --------------------------------------------------------


def build_plan(root: str, tier: str, entries: list[dict], source: str, *,
               offline: bool, timeout_s: float, toolchain: str | None,
               target_dir: str) -> tuple[dict, str]:
    """The busty plan for one tier: one case per crate, in rank order."""
    cases = []
    for row in entries:
        directory = os.path.join(root, WORK, tier, f"{row['rank']:05d}-{row['name']}")
        argv = [sys.executable, os.path.join(root, "scripts", "coverage.py"), "check",
                "--dir", directory, "--timeout-s", str(timeout_s),
                "--target-dir", target_dir]
        if offline:
            argv.append("--offline")
        if toolchain:
            argv += ["--toolchain", toolchain]
        cases.append({
            "group": tier, "variant": f"{row['rank']:05d}-{row['name']}",
            "run": argv, "cwd": ".", "reps": 1, "warmup": 0,
            "timeout_s": timeout_s + 120,
            "note": f"rank {row['rank']}: {row['name']} {row['version']}",
        })
    data = {"name": f"coverage-{tier}", "slug": f"cov-{tier}", "order": "sequential",
            "toolchain": "stable",
            "notes": "One cargo check per crate; a failing crate is data, not a harness failure.",
            "defaults": {"reps": 1, "warmup": 0, "timeout_s": timeout_s + 120},
            "cases": cases}
    path = os.path.join(root, PLANS, f"{tier}-{source}.json")
    util.write_json(path, data)
    return data, path


# --- rows and summary -------------------------------------------------------


def rows_for(tier: str, entries: list[dict], missing: dict, run_path: str | None) -> list[dict]:
    """One row per crate in the tier: measured, unavailable from the start, or skipped."""
    samples = {}
    if run_path:
        for row in util.read_jsonl(os.path.join(run_path, "samples.jsonl")):
            samples[row.get("case")] = row
    out = []
    for entry in entries:
        case = f"{tier}/{entry['rank']:05d}-{entry['name']}"
        directory = os.path.join(ROOT, WORK, tier, f"{entry['rank']:05d}-{entry['name']}")
        result = util.read_json(os.path.join(directory, "result.json"))
        sample = samples.get(case) or {}
        base = {"rank": entry["rank"], "name": entry["name"], "version": entry["version"],
                "downloads": entry.get("downloads"), "wall_ms": sample.get("wall_ms"),
                "maxrss_kb": sample.get("maxrss_kb"), "tree_pss_kb": sample.get("tree_pss_kb")}
        if entry["name"] in missing:
            out.append({**base, "status": "unavailable", "reason": missing[entry["name"]],
                        "error_code": None, "first_error": "", "error_origin": None,
                        "error_count": 0, "weight_s": 0.0, "rmeta_bytes": None})
            continue
        if result is None:
            skipped = sample.get("status") == "skipped" or not sample
            out.append({**base, "status": "skipped" if skipped else "declined",
                        "reason": sample.get("fail") or "no measurement was recorded",
                        "error_code": None, "first_error": "", "error_origin": None,
                        "error_count": 0, "weight_s": 0.0, "rmeta_bytes": None})
            continue
        weight, source = weight_of(result, sample)
        out.append({**base, **result, "weight_s": weight, "weight_source": source})
    return out


def summarize_tier(plan_data: dict, tier: str, entries: list[dict], missing: dict,
                   run_path: str | None, source: str, *, status: str,
                   tier_size: int | None = None, sampled: bool = False) -> dict:
    rows = rows_for(tier, entries, missing, run_path)
    summary = coverage.summarize(tier, rows, total=len(entries), source=source,
                                 budget_exhausted=status == "budget_exhausted",
                                 tier_size=tier_size, sampled=sampled)
    bars = plan_data.get("bars") or {}
    summary["verdict"] = coverage.verdict(summary, count_bar=float(bars.get("count", 0.9)),
                                          weight_bar=float(bars.get("weight", 0.8)))
    summary["rows"] = rows
    return summary


# --- commands ---------------------------------------------------------------


def cmd_fetch(args):
    data = coverage.fetch(args.top, ROOT, log=_log(args.progress))
    _emit(
        {k: v for k, v in data.items() if k != "crates"} | {"path": coverage.RANKS},
        args,
        lambda d: f"{d['count']} crates -> {d['path']} (fetched {d['fetched']})")


def cmd_plan(args):
    plan_data = coverage.plan(ROOT)
    entries = window(coverage.tier_slice(plan_data, coverage.ranks(ROOT), args.tier),
                     args.offset, args.limit)
    if not entries:
        _fail(f"{args.tier} resolved to zero crates; nothing would be measured")
    missing, kept = {}, []
    for row in entries:
        _, reason = prepare(ROOT, args.tier, row, args.source)
        if reason:
            missing[row["name"]] = reason
        else:
            kept.append(row)
    toolchain, target = active_toolchain(), os.path.join(ROOT, WORK, "target")
    data, path = build_plan(ROOT, args.tier, kept, args.source, offline=args.offline,
                            timeout_s=args.timeout_s, toolchain=toolchain, target_dir=target)
    _emit({"plan": path, "tier": args.tier, "source": args.source, "cases": len(data["cases"]),
           "unavailable_from_start": len(missing), "missing": missing,
           "toolchain": toolchain, "target_dir": target},
          args, lambda d: f"{d['cases']} cases -> {d['plan']} "
                          f"({d['unavailable_from_start']} unavailable before measuring)")


def cmd_run(args):
    plan_data = coverage.plan(ROOT)
    ranks = coverage.ranks(ROOT)
    tiers = [args.tier]
    toolchain, target = active_toolchain(), os.path.join(ROOT, WORK, "target")
    log = _log(args.progress)
    out = {"plan": plan_data.get("name"), "source": args.source, "run": None,
           "written": util.iso(), "tiers": [], "status": "ok",
           "cost": {"per_run_usd": None, "basis": ""}}

    for tier in tiers:
        entries = window(coverage.tier_slice(plan_data, ranks, tier),
                         args.offset, args.limit)
        if not entries:
            _fail(f"{tier} resolved to zero crates; nothing would be measured")
        budget_s = _budget(plan_data, tier, args.budget_s)
        missing, kept = {}, []
        for row in entries:
            _, reason = prepare(ROOT, tier, row, args.source)
            if reason:
                missing[row["name"]] = reason
            else:
                kept.append(row)
        log(f"{tier}: {len(entries)} crates, {len(missing)} unavailable before measuring")
        data, path = build_plan(ROOT, tier, kept, args.source, offline=args.offline,
                                timeout_s=args.timeout_s, toolchain=toolchain,
                                target_dir=target)
        status, run_path = "ok", None
        if data["cases"]:
            log(f"{tier}: run {path}")
            done = subprocess.run([os.path.join(ROOT, "busty"), "run", "--plan", path,
                                   "--budget-s", str(budget_s), "--json"],
                                  cwd=ROOT, capture_output=True, text=True)
            try:
                payload = json.loads(done.stdout)
            except json.JSONDecodeError:
                _fail(f"the {tier} run printed no JSON",
                      detail=(done.stderr or "").strip()[-800:])
            if payload.get("error"):
                _fail(f"the {tier} run failed: {payload['error']}",
                      detail=payload.get("detail"))
            status = payload.get("status") or status
            run_path = payload.get("path")
            out["run"] = out["run"] or payload.get("run")
        summary = summarize_tier(plan_data, tier, entries, missing, run_path, args.source,
                                 status=status, tier_size=_tier_size(plan_data, tier),
                                 sampled=bool(args.limit or args.offset))
        out["tiers"].append(summary)
        if not summary["total"]:
            _fail(f"{tier} measured zero crates; an empty tier is not a coverage result", 2)
        log(f"{tier}: compiled {summary['counts']['compiled']}/{summary['total']} in this run "
            f"({coverage.pct(summary['fraction_compiled_of_run'])}), "
            f"{coverage.pct(summary['fraction_compiled_of_tier'])} of the tier")
        if status in ("budget_exhausted", "interrupted"):
            out["status"] = status

    out["toolchain"] = {**rustc_facts(toolchain), "pinned": toolchain}
    out["cost"] = _cost(out, plan_data)
    _finish(out, args)


def _budget(plan_data: dict, tier: str, override: float | None) -> float:
    """The tier's wall budget: the flag, else the plan's per-tier number.

    The plan owns it because the workflow must not carry a literal that is
    narrower than the tier's own projection: a weekly 1k run under a 30-minute
    budget would exit 3 truncated, and a green step is not a measured tier.
    """
    if override:
        return float(override)
    return float((plan_data.get("budgets") or {}).get(tier) or 1800)


def _cost(out: dict, plan_data: dict) -> dict:
    """What one billed run projects to, from the crate time this run measured.

    A projection, not a bill: it counts the crate work and not the runner's
    checkout and setup, so the real job is a little longer than this number.
    """
    spec = plan_data.get("cost") or {}
    rate = float(spec.get("usd_per_minute") or 0)
    seconds = sum((r.get("wall_ms") or 0) / 1000.0 for s in out["tiers"] for r in s["rows"])
    minutes = math.ceil(seconds / 60.0) if seconds else 0
    return {"runner": spec.get("runner", ""), "usd_per_minute": rate,
            "crate_seconds": round(seconds, 1), "projected_billed_minutes": minutes,
            "projected_usd": round(minutes * rate, 3),
            "basis": "projection: crate wall time only, excludes job setup" if seconds else
                     "no crate time was measured"}


def weight_of(result: dict, sample: dict) -> tuple[float, str]:
    """A crate's weight and where it came from: cargo `--timings` units, or wall.

    Zero is not a measurement. Cargo records a unit that failed with `duration:
    0.0`, and a compile that rounds to 0.00 s is under this host's resolution;
    either way the wall the check actually cost is the number, and the row says
    `wall`. Without this a failed crate weighs nothing, adds nothing to
    `weight.total`, and the 0.8 weight bar cannot be failed by anything that
    fails to compile -- the fifth flattering failure in this instrument.
    """
    seconds = result.get("unit_s")
    if seconds:
        return float(seconds), (result.get("weight_source") or "cargo-timings")
    wall = result.get("wall_s")
    if wall is None:
        wall = (sample.get("wall_ms") or 0.0) / 1000.0
    return float(wall or 0.0), "wall"


def _finish(out: dict, args):
    """Write coverage.json and coverage.md beside the run, then report."""
    base = os.path.join(ROOT, "coverage", "results",
                        time.strftime("%Y%m%dT%H%M%SZ", time.gmtime()))
    run_path = _find_run(out["run"]) if out.get("run") else None
    if run_path:
        base = run_path
    os.makedirs(base, exist_ok=True)
    small = {**out, "tiers": [{k: v for k, v in s.items() if k != "rows"}
                              for s in out["tiers"]]}
    util.write_json(os.path.join(base, "coverage.json"), small)
    with open(os.path.join(base, "coverage.md"), "w") as f:
        f.write(coverage.report_markdown(out))
    if not any(s.get("total") for s in out["tiers"]):
        _fail("the run measured zero crates; an empty tier is not a coverage result", 2,
              path=base, tiers=out["tiers"])
    _emit({"run": out.get("run"), "path": base, "status": out["status"],
           "report": os.path.join(base, "coverage.md"), "cost": out.get("cost"),
           "tiers": [{k: s.get(k) for k in
                      ("tier", "total", "tier_size", "sampled", "counts", "weight_s",
                       "weight_source", "rmeta_source", "rmeta_bytes",
                       "fraction_compiled_of_tier",
                       "fraction_compiled_of_run", "fraction_compiled_of_testable",
                       "fraction_compiled_by_weight", "error_histogram",
                       "error_origins_by_code", "error_examples",
                       "unavailable_histogram", "verdict")}
                     for s in out["tiers"]]},
          args, lambda d: coverage.report_markdown(out))
    sys.exit(0 if out["status"] == "ok" else 3)


def _find_run(run_id: str) -> str | None:
    from harness.core.store import Store
    try:
        return Store(os.path.join(ROOT, "runs")).resolve(run_id)
    except SystemExit:
        return None


def cmd_report(args):
    from harness.core.store import Store
    path = args.run if os.path.isdir(args.run) else Store(
        os.path.join(ROOT, "runs")).resolve(args.run)
    if not path:
        _fail(f"no coverage run matches {args.run!r}")
    data = util.read_json(os.path.join(path, "coverage.json"))
    if not data:
        _fail(f"{path} has no coverage.json; run `coverage.py run` against it")
    plan_data = coverage.plan(ROOT)
    tiers = []
    for small in data.get("tiers") or []:
        entries = _entries_from_samples(path, small["tier"])
        tiers.append(summarize_tier(plan_data, small["tier"], entries, {}, path,
                                    data["source"], status=data["status"],
                                    tier_size=small.get("tier_size"),
                                    sampled=small.get("sampled")))
    out = {**data, "tiers": tiers}
    _emit(out, args, lambda d: coverage.report_markdown(d))


def _tier_size(plan_data: dict, tier: str) -> int | None:
    want = next((t for t in plan_data["_tiers"] if t["name"] == tier), None)
    return int(want["max_rank"]) if want else None


def _entries_from_samples(run_path: str, tier: str) -> list[dict]:
    rows = [r for r in util.read_jsonl(os.path.join(run_path, "samples.jsonl"))
            if r.get("group") == tier]
    out = []
    for row in rows:
        rank, _, name = (row.get("variant") or "").partition("-")
        if rank.isdigit():
            out.append({"rank": int(rank), "name": name, "version": ""})
    return sorted(out, key=lambda r: r["rank"])


def main(argv=None):
    ap = argparse.ArgumentParser(prog="coverage", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--text", action="store_true", help="print the markdown report")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--compact", action="store_true")
    ap.add_argument("--progress", action="store_true")
    sub = ap.add_subparsers(dest="cmd", required=True)

    def add(name, fn, **kw):
        s = sub.add_parser(name, help=kw.pop("help", None))
        s.add_argument("--text", action="store_true")
        s.add_argument("--json", action="store_true")
        s.add_argument("--compact", action="store_true")
        s.add_argument("--progress", action="store_true")
        s.set_defaults(fn=fn)
        return s

    s = add("fetch", cmd_fetch, help="fetch the crate rank list")
    s.add_argument("--top", type=int, default=10000)

    s = add("plan", cmd_plan, help="prepare and expand one tier without running it")
    s.add_argument("--tier", default="top-100")
    s.add_argument("--source", choices=["cache", "network"], default="cache")
    s.add_argument("--limit", type=int, default=None,
                   help="measure only this many ranks; default: the whole tier")
    s.add_argument("--offset", type=int, default=0,
                   help="skip this many ranks into the tier, to sample its tail")
    s.add_argument("--offline", action="store_true")
    s.add_argument("--timeout-s", type=float, default=300)

    s = add("run", cmd_run, help="prepare, measure, and report one tier")
    s.add_argument("--tier", default="top-100")
    s.add_argument("--source", choices=["cache", "network"], default="network")
    s.add_argument("--limit", type=int, default=None,
                   help="measure only this many ranks; default: the whole tier")
    s.add_argument("--offset", type=int, default=0,
                   help="skip this many ranks into the tier, to sample its tail")
    s.add_argument("--offline", action="store_true")
    s.add_argument("--timeout-s", type=float, default=300)
    s.add_argument("--budget-s", type=float, default=None,
                   help="wall budget; default: the tier's budget in coverage/plan.json")

    s = add("check", check, help="measure one prepared crate")
    s.add_argument("--dir", required=True)
    s.add_argument("--timeout-s", type=float, default=300)
    s.add_argument("--target-dir")
    s.add_argument("--toolchain")
    s.add_argument("--offline", action="store_true")

    s = add("report", cmd_report, help="reprint a run's coverage report")
    s.add_argument("--run", default="latest")

    args = ap.parse_args(argv)
    args.fn(args)


if __name__ == "__main__":
    main()
