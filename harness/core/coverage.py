"""What the ecosystem actually compiles, and whether a subset covers its build mass.

The plan's subset bar is "core plus std, top-N crates by downloads", and the
claim it rests on is a coverage fraction that nobody had measured. This module
turns that claim into data: a list of crates by download rank, sliced into
tiers, each compiled to metadata only and recorded as exactly one outcome.

  compiled     cargo exited 0, so the crate builds on this toolchain
  failed       the crate could not be compiled: a compiler error, possibly
               located in one of its dependencies, recorded with the first
               error code and where that error's span lived. An exclusion: a
               crate whose dependency fails to compile does not build either
  unavailable  the crate was never reached -- not in the local registry cache,
               no library target, a resolution or download failure. Never an
               exclusion, because it is not evidence about the compiler
  declined     the kernel killed it for memory, or a timeout: the host ran out,
               not the crate

The fraction compiled is reported by crate count and by build-time weight
(cargo `--timings` unit seconds, build scripts excluded), per tier, with the
error-code histogram of what actually excludes crates. A tier that ran a sample
of its ranks, or that the host bounded, carries a provisional verdict: a sample
is never a tier result.
"""

import json
import os
import re
import time
import urllib.error
import urllib.request

from . import util

API = "https://crates.io/api/v1/crates?sort=downloads&per_page=100&page="
AGENT = "bustycom-coverage/1 (+https://github.com/kridaydave/bustycom)"
PLAN = "coverage/plan.json"
RANKS = "coverage/ranks.json"

# The closed set of reasons a crate is unavailable. A reason outside this set is
# a classifier bug, not a new kind of outcome, so the tests pin the set.
UNAVAILABLE = (
    "not-in-local-cache",   # cache mode: the source was never fetched on this host
    "offline-miss",         # --offline could not resolve a dependency
    "network",              # a download, fetch or registry request failed
    "resolve",              # versions or the graph could not be resolved
    "no-library-target",    # a bin-only or example-only crate: not a dependency
    "manifest",             # the manifest could not be read or parsed
    "harness",              # cargo itself was missing or unusable
)

# cargo's own clinical errors. They are matched only on lines cargo wrote -- that
# is, lines that start with `error:` or `Caused by:` -- because everything else
# in stderr is crate-authored text: a build script that vendors a C library
# prints cargo's words about downloads inside its own output, and reading those
# as a cargo verdict is how a real exclusion becomes a flattering `unavailable`.
_NETWORK = (
    "failed to download", "failed to fetch", "spurious network error",
    "network failure", "couldn't connect", "could not connect",
    "failed to get successful http response", "unable to get packages from source",
    "failed to obtain package",
)
_OFFLINE = (
    "attempting to make an http request but --offline was specified",
    "no matching package named", "failed to load source for dependency",
    "failed to get `", "was not found in the registry",
    "registry index was not updated", "unable to update registry",
)
_RESOLVE = (
    "failed to select a version", "no matching package", "the lock file",
    "failed to parse the version requirement",
)
_NO_LIB = ("no library targets found", "does not have a library target",
           "no targets specified in the manifest")
# cargo's manifest phrasings only. A bare "missing field" is rustc's E0063 text,
# and matching that before the diagnostics is how a real compiler error gets
# filed as unavailable.
_MANIFEST = ("failed to parse manifest at", "unable to parse manifest at",
             "failed to read `", "error reading `", "manifest is not valid toml",
             "invalid type: expected")
_BUILD_SCRIPT = ("failed to run custom build command",)
_LINKER = ("linking with `",)
_OOM = ("memory allocation of ", "bytes failed")


def plan(root: str) -> dict:
    """The committed coverage plan: tiers, budgets, policy, and the rank source."""
    data = util.read_json(os.path.join(root, PLAN))
    if not data:
        raise SystemExit(f"busty: {PLAN} is missing or not JSON")
    tiers = data.get("tiers") or []
    if not tiers:
        raise SystemExit(f"busty: {PLAN} names no tiers")
    seen = set()
    for tier in tiers:
        name, top = str(tier.get("name") or ""), tier.get("max_rank")
        if not name or name in seen:
            raise SystemExit(f"busty: {PLAN} has a missing or duplicate tier name")
        if not isinstance(top, int) or top < 1:
            raise SystemExit(f"busty: tier {name!r} needs an integer max_rank")
        seen.add(name)
    data["_tiers"] = tiers
    return data


def ranks(root: str) -> list[dict]:
    """The crate list, highest downloads first."""
    data = util.read_json(os.path.join(root, RANKS))
    if not data or not data.get("crates"):
        raise SystemExit(f"busty: {RANKS} is missing; run `coverage.py fetch` first")
    rows = data["crates"]
    for i, row in enumerate(rows, 1):
        row.setdefault("rank", i)
    return rows


def fetch(top: int, root: str, *, sleep_s: float = 1.05, log=None) -> dict:
    """Ask crates.io for the top `top` crates by all-time downloads, and keep them.

    This is rank metadata, not crate sources: one page per 100 crates at the rate
    crates.io asks for, and the resulting list is committed so a run is
    reproducible without the network. The real corpus is downloaded in CI. The
    pages are sorted by downloads before ranks are assigned: crates.io returns
    each page sorted, but the live counts move under the paging, so append order
    is not rank order and a tier boundary would otherwise drift.
    """
    log = log or (lambda m: None)
    crates, page, body = [], 1, None
    while len(crates) < top:
        url = API + str(page)
        req = urllib.request.Request(url, headers={"User-Agent": AGENT,
                                                   "Accept": "application/json"})
        body = None
        for attempt in range(4):
            try:
                with urllib.request.urlopen(req, timeout=60) as resp:
                    body = json.load(resp)
                break
            except urllib.error.HTTPError as exc:
                if exc.code == 429 or 500 <= exc.code < 600:
                    time.sleep(10 * (attempt + 1))
                    continue
                raise SystemExit(f"busty: crates.io said {exc.code} for page {page}")
            except (urllib.error.URLError, TimeoutError) as exc:
                if attempt == 3:
                    raise SystemExit(f"busty: crates.io unreachable for page {page}: {exc}")
                time.sleep(5 * (attempt + 1))
        if body is None:
            raise SystemExit(f"busty: crates.io kept rate-limiting page {page} after four "
                             f"attempts; nothing was written")
        batch = body.get("crates") or []
        if not batch:
            break
        for item in batch:
            version = item.get("max_stable_version") or item.get("max_version")
            if not version:
                continue
            crates.append({"name": item["name"], "version": version,
                           "downloads": int(item.get("downloads") or 0)})
        log(f"page {page}: {len(crates)} crates")
        page += 1
        if len(crates) >= top:
            break
        time.sleep(sleep_s)
    crates.sort(key=lambda c: (-c["downloads"], c["name"]))
    crates = crates[:top]
    for i, row in enumerate(crates, 1):
        row["rank"] = i
    payload = {"source": API + "1", "fetched": util.iso(), "count": len(crates),
               "sort": "downloads", "crates": crates}
    util.write_json(os.path.join(root, RANKS), payload)
    return payload


def tier_slice(plan_data: dict, rows: list[dict], tier: str) -> list[dict]:
    """The tier's ranks, in rank order. A slice of this list is a sample of it."""
    want = next((t for t in plan_data["_tiers"] if t["name"] == tier), None)
    if not want:
        names = ", ".join(t["name"] for t in plan_data["_tiers"])
        raise SystemExit(f"busty: no tier {tier!r}; have: {names}")
    return [row for row in rows if int(row["rank"]) <= int(want["max_rank"])]


# --- one crate, measured ----------------------------------------------------


def parse_events(lines) -> dict:
    """cargo's JSON stream into (first errors, build-finished, artifacts).

    Three record kinds matter: a compiler diagnostic at level `error`, which is
    what excludes a crate; `build-finished`, cargo's own end of the build; and
    `compiler-artifact`, which names the files cargo wrote. A stream that ends
    without build-finished is a broken measurement, so the caller sees
    `finished: None` rather than a zero.
    """
    errors, finished, artifacts = [], None, []
    for line in lines:
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            event = json.loads(line)
        except json.JSONDecodeError:
            continue
        if event.get("reason") == "build-finished":
            finished = {"success": bool(event.get("success")),
                        "elapsed_s": event.get("elapsed")}
        elif event.get("reason") == "compiler-artifact":
            target = event.get("target") or {}
            artifacts.append({
                "package": event.get("package_id") or "",
                "target": target.get("name") or "",
                "kind": (target.get("kind") or [None])[0],
                "fresh": bool(event.get("fresh")),
                "files": [str(f) for f in (event.get("filenames") or [])],
            })
        elif event.get("reason") == "compiler-message":
            message = event.get("message") or {}
            if message.get("level") != "error":
                continue
            code = ((message.get("code") or {}).get("code")) or None
            text = message.get("message") or ""
            if any(e["code"] == code and e["message"] == text for e in errors):
                continue
            spans = message.get("spans") or []
            errors.append({
                "code": code,
                "message": text,
                "file": next((s.get("file_name") for s in spans if s.get("file_name")), None),
                "rendered": (message.get("rendered") or "").strip().splitlines()[:1],
            })
    return {"errors": errors, "finished": finished, "artifacts": artifacts}


def crate_artifacts(events: dict, crate: str, version: str = "") -> list[dict]:
    """The compiler artifacts cargo emitted for the crate under test.

    Cargo names a package `<name>@<version>` after the `#` of a package id, for
    registry and path sources both, so the match is on cargo's own id rather than
    on a directory layout. The files are what cargo said it wrote, not what a glob
    finds later: the glob missed every row on CI once, which is how the byte half
    of this claim went missing while the check passed.
    """
    want = f"#{crate}@{version}" if version else f"#{crate}@"
    return [a for a in (events.get("artifacts") or []) if want in a.get("package", "")]


def rmeta_bytes(artifacts: list[dict]) -> int | None:
    """Bytes of the crate's own metadata artifacts, from the files cargo named."""
    total, seen = 0, False
    for artifact in artifacts:
        for path in artifact.get("files") or []:
            if not path.endswith(".rmeta"):
                continue
            try:
                total += os.path.getsize(path)
                seen = True
            except OSError:
                continue
    return total if seen else None


def metadata_bytes(artifacts: list[dict]) -> tuple[int | None, str | None]:
    """The bytes cargo said it wrote, and which row fact they came from.

    `rmeta_bytes` alone cannot tell a proc-macro unit from a crate that was never
    measured: a proc-macro lib is a shared object, so it has no `.rmeta` and its
    bytes read as nothing. Two of the top-100 rows are proc macros, and a summary
    that dropped them would understate the byte half by exactly the crates every
    other crate builds on. `no-rmeta-target` names that gap; a row with no
    artifact record at all is `None`, which is not a reading.
    """
    total, saw_rmeta, saw_artifact = 0, False, False
    for artifact in artifacts:
        saw_artifact = True
        for path in artifact.get("files") or []:
            if not path.endswith(".rmeta"):
                continue
            try:
                total += os.path.getsize(path)
            except OSError:
                continue
            saw_rmeta = True
    if saw_rmeta:
        return total, "cargo-artifacts"
    return None, ("no-rmeta-target" if saw_artifact else None)


def cargo_lines(stderr: str) -> list[str]:
    """The lines cargo itself wrote: its `error:` and `Caused by:` records.

    Everything else in a captured stderr is crate-authored -- build-script output
    is echoed under `--- stderr` -- so only these lines may decide an outcome
    that cargo did not express as a compiler diagnostic.
    """
    out = []
    for line in (stderr or "").splitlines():
        low = line.lower()
        if low.startswith("error:") or low.startswith("error[") or low.startswith("caused by:"):
            out.append(line.strip())
    return out


def classify(exit_code, events: dict, stderr: str, *, crate_dir: str = "",
             crate: str = "") -> dict:
    """One crate's outcome from its cargo exit, JSON stream, and stderr.

    Order is the argument. A kernel kill or an allocation abort is the host, not
    the crate. A build-script failure is the crate's own code and beats any
    download-shaped text the script printed. A resolution failure is unavailable
    even when a dependency's stale diagnostic is also in the stream. A compiler
    diagnostic on the stream is a `failed` and is decided before any manifest
    heuristic, because rustc's E0063 is literally "missing field ... in
    initializer". Only what cargo says in its own voice, and only after the
    diagnostics, can make a crate unavailable.
    """
    text = (stderr or "").lower()
    errors = events.get("errors") or []
    own = cargo_lines(stderr)
    joined = "\n".join(own).lower()
    if exit_code in (137, -9):
        return _out("declined", reason="killed (signal 9): the kernel took the process")
    if any(needle in text for needle in _OOM):
        return _out("declined", reason="rustc aborted on a failed memory allocation")
    if exit_code == 0:
        return _out("compiled")
    if any(needle in joined for needle in _BUILD_SCRIPT):
        return _out("failed", reason="build-script",
                    first_error=_first_line(own, "custom build"), error_count=1)
    if any(needle in joined for needle in _OFFLINE):
        return _out("unavailable", reason="offline-miss",
                    detail=_first_line(own, "no matching package"))
    if any(needle in joined for needle in _NETWORK):
        return _out("unavailable", reason="network", detail=_first_line(own, "network"))
    if any(needle in joined for needle in _NO_LIB):
        return _out("unavailable", reason="no-library-target",
                    detail=_first_line(own, "library"))
    if errors:
        first = errors[0]
        origin = _origin(first.get("file"), crate_dir=crate_dir, crate=crate)
        return _out("failed", reason="compiler", error_code=first["code"],
                    first_error=_line(first), error_origin=origin,
                    error_count=len(errors))
    if any(needle in joined for needle in _LINKER):
        return _out("failed", reason="linker", first_error=_first_line(own, "linker"),
                    error_count=1)
    if any(needle in joined for needle in _MANIFEST):
        return _out("unavailable", reason="manifest", detail=_first_line(own, "manifest"))
    if any(needle in joined for needle in _RESOLVE):
        return _out("unavailable", reason="resolve", detail=_first_line(own, "resolve"))
    return _out("failed", reason="cargo", first_error=_first_line(own, "error"),
                error_count=0)


def _out(status: str, **extra) -> dict:
    row = {"status": status, "error_code": None, "first_error": "", "error_origin": None,
           "error_count": 0, "detail": ""}
    row.update(extra)
    return row


def _line(error: dict) -> str:
    """The first error's own line: the rendered text, which already carries the message."""
    rendered = [l for l in (error.get("rendered") or []) if str(l).strip()]
    if rendered:
        return rendered[0].strip()[:300]
    head = f"error[{error['code']}]: " if error.get("code") else "error: "
    return (head + (error.get("message") or "")).strip()[:300]


def _first_line(lines, needle_hint: str) -> str:
    lines = list(lines or [])
    for line in lines:
        if needle_hint in line.lower():
            return line.strip()[:300]
    return lines[0][:300] if lines else ""


def _origin(file_name, *, crate_dir: str, crate: str) -> str:
    """Where the first error's span lived: the crate, a dependency, or nowhere."""
    if not file_name:
        return "unknown"
    path = str(file_name)
    if crate_dir and os.path.isdir(crate_dir):
        try:
            if os.path.commonpath([os.path.abspath(path), os.path.abspath(crate_dir)]) \
                    == os.path.abspath(crate_dir):
                return "crate"
        except ValueError:
            pass
    stem = re.sub(r"[^A-Za-z0-9_-]+", "-", crate)
    if stem and re.search(rf"(^|/){re.escape(stem)}[-\d]", path):
        return "crate"
    if "/registry/src/" in path or path.startswith("/target/") or "/target/" in path:
        return "dependency"
    return "unknown"


# --- the numbers ------------------------------------------------------------


def summarize(tier: str, rows: list[dict], *, total: int, source: str,
              budget_exhausted: bool = False, tier_size: int | None = None,
              sampled: bool = False) -> dict:
    """Per-tier counts, the two fractions, and the histogram of what excludes.

    Two denominators, because they answer different questions: of every crate in
    the tier (does the subset cover the ecosystem?) and of the crates this host
    could actually test (does the compiler handle what it was given?). The
    second must never be quoted alone -- it hides the crates that were missing --
    and when the run measured a sample of the tier, the tier fraction is a lower
    bound and the verdict says so.
    """
    size = tier_size if tier_size is not None else total
    counts = {"compiled": 0, "failed": 0, "unavailable": 0, "declined": 0, "skipped": 0}
    codes, origins, by_code, reasons, weights, rmeta_src = {}, {}, {}, {}, {}, {}
    weight = {"compiled": 0.0, "failed": 0.0, "unavailable": 0.0, "total": 0.0}
    rmeta_bytes = 0
    examples = {}
    for row in rows:
        status = row.get("status") or "skipped"
        counts[status] = counts.get(status, 0) + 1
        seconds = float(row.get("weight_s") or 0.0)
        weight["total"] += seconds
        if status in weight:
            weight[status] += seconds
        source_of_weight = row.get("weight_source")
        if source_of_weight:
            weights[source_of_weight] = weights.get(source_of_weight, 0) + 1
        if status == "failed":
            code = row.get("error_code") or "(no code)"
            codes[code] = codes.get(code, 0) + 1
            examples.setdefault(code, row.get("first_error") or "")
            origin = row.get("error_origin") or "unknown"
            origins[origin] = origins.get(origin, 0) + 1
            by_code.setdefault(code, {})
            by_code[code][origin] = by_code[code].get(origin, 0) + 1
        elif status == "unavailable":
            reason = row.get("reason") or "unknown"
            reasons[reason] = reasons.get(reason, 0) + 1
        if row.get("rmeta_source"):
            source = row["rmeta_source"]
            rmeta_src[source] = rmeta_src.get(source, 0) + 1
        if row.get("rmeta_bytes"):
            rmeta_bytes += int(row["rmeta_bytes"])
    measured = sum(counts.values())
    testable = counts["compiled"] + counts["failed"]
    is_sample = sampled or size != total
    return {
        "tier": tier, "source": source, "total": total, "tier_size": size,
        "measured": measured, "sampled": is_sample, "budget_exhausted": budget_exhausted,
        "counts": counts,
        # Both denominators, each carrying the numbers it divides.
        "fraction_compiled_of_tier": _ratio(counts["compiled"], size),
        "fraction_compiled_of_run": _ratio(counts["compiled"], total),
        "fraction_compiled_of_testable": _ratio(counts["compiled"], testable),
        "weight_s": {k: round(v, 3) for k, v in weight.items()},
        "fraction_compiled_by_weight": _ratio(weight["compiled"], weight["total"]),
        "weight_source": dict(sorted(weights.items())),
        "rmeta_source": dict(sorted(rmeta_src.items())),
        "error_histogram": dict(sorted(codes.items(), key=lambda kv: (-kv[1], kv[0]))),
        "error_origin": dict(sorted(origins.items(), key=lambda kv: (-kv[1], kv[0]))),
        "error_origins_by_code": {c: dict(sorted(v.items(), key=lambda kv: (-kv[1], kv[0])))
                                  for c, v in sorted(by_code.items())},
        "unavailable_histogram": dict(sorted(reasons.items(), key=lambda kv: (-kv[1], kv[0]))),
        "error_examples": examples,
        "rmeta_bytes": rmeta_bytes,
        "weak": _weaknesses(counts, size, total, is_sample, weights),
    }


def _ratio(n, d) -> float | None:
    return round(n / d, 4) if d else None


def _weaknesses(counts: dict, size: int, total: int, sampled: bool, weights: dict) -> list[str]:
    """The reasons a fraction in this tier cannot be quoted as a coverage claim."""
    out = []
    if sampled:
        out.append(f"this run measured {total} of the tier's {size} ranks: the tier "
                   f"fraction is a lower bound over {size} crates, not a result over {total}")
    if counts["skipped"]:
        out.append(f"{counts['skipped']} of {total} crates in this run were never attempted "
                   f"(the budget ran out)")
    if counts["unavailable"]:
        out.append(f"{counts['unavailable']} of {total} crates in this run were unavailable, "
                   f"not excluded: the fraction compiled is over the "
                   f"{total - counts['unavailable']} measurable crates, not {total}")
    if counts["declined"]:
        out.append(f"{counts['declined']} of {total} crates were declined by the host "
                   f"(memory or timeout), so the host bounded the tier, not the compiler")
    if weights.get("wall"):
        measured = sum(weights.values())
        out.append(f"{weights['wall']} of {measured} weighted rows fell back to wall time, "
                   f"not cargo --timings: the weight fraction mixes two units and is a "
                   f"lower-bound estimate")
    if not any(counts.values()):
        out.append("no crate in this tier was measured")
    return out


def verdict(summary: dict, *, count_bar: float = 0.90, weight_bar: float = 0.80) -> dict:
    """The plan's own bar, and whether this tier's data can carry it.

    The count fraction is a range, not a point. The floor is compiled / the tier;
    the ceiling is every crate this run did not fail to compile, because an
    unavailable, declined, skipped or never-attempted crate could still compile.
    `below_bar` is claimed only when the ceiling is under the bar -- even if every
    crate we could not place compiled -- and `at_or_above_bar` only when the floor
    is at or over it. When the bar sits inside the range the verdict is
    `indeterminate`: a sample, a truncated tier or an unavailable crate never
    clears or fails a bar on its own.

    The weight fraction has no ceiling: an unavailable crate's weight is unknown.
    A weight fail is therefore provisional whenever this run could not place
    every crate, and a count fail is firm whenever the ceiling decides it.
    """
    counts = summary["counts"]
    size = summary["tier_size"]
    by_weight = summary["fraction_compiled_by_weight"]
    floor = _ratio(counts["compiled"], size)
    ceiling = _ratio(size - counts["failed"], size)
    unknown = size - counts["compiled"] - counts["failed"]
    bounded = bool(summary["budget_exhausted"] or counts["skipped"] or counts["declined"])
    if floor is None or by_weight is None:
        return {"verdict": "no_measurement", "provisional": True,
                "missing": [k for k, v in (("count", floor), ("weight", by_weight))
                            if v is None],
                "count_bar": count_bar, "weight_bar": weight_bar}
    fails = [k for k, v, bar in (("count", ceiling, count_bar),
                                 ("weight", by_weight, weight_bar)) if v < bar]
    inside = ["count"] if floor < count_bar <= ceiling else []
    return {
        "verdict": "below_bar" if fails else ("indeterminate" if inside else "at_or_above_bar"),
        "provisional": bounded or bool(inside) or (unknown and "weight" in fails),
        "fails": fails, "indeterminate": inside, "unplaced": unknown,
        "count_bar": count_bar, "weight_bar": weight_bar,
        "count_floor": floor, "count_ceiling": ceiling,
        "count_margin": round(floor - count_bar, 4),
        "weight_margin": round(by_weight - weight_bar, 4),
    }


def report_markdown(result: dict) -> str:
    """The coverage report a human reads: fractions, histogram, and what it cannot see."""
    lines = ["# Crate coverage: does the subset bar cover the ecosystem's build mass?",
             "",
             f"Plan `{result.get('plan', 'coverage')}`, source `{result.get('source')}`, "
             f"run `{result.get('run', '-')}`, written {result.get('written', '-')}.",
             ""]
    for s in result.get("tiers") or []:
        c = s["counts"]
        head = f"## {s['tier']} — {s['total']} of {s['tier_size']} crates measured"
        lines += [head, ""]
        lines += ["| outcome | crates | share of this run |", "|---|---:|---:|"]
        for key in ("compiled", "failed", "unavailable", "declined", "skipped"):
            lines.append(f"| {key} | {c[key]} | {pct(_ratio(c[key], s['total']))} |")
        lines += ["",
                  f"- **compiled, of the whole tier:** "
                  f"{pct(s['fraction_compiled_of_tier'])} "
                  f"({c['compiled']} of {s['tier_size']} ranks"
                  + (", a lower bound: this run measured a sample"
                     if s["sampled"] else "") + ")",
                  f"- **compiled, of this run's crates:** "
                  f"{pct(s['fraction_compiled_of_run'])} ({c['compiled']} of {s['total']})",
                  f"- **compiled, of the crates this host could test:** "
                  f"{pct(s['fraction_compiled_of_testable'])} "
                  f"({c['compiled']} of {c['compiled'] + c['failed']})",
                  f"- **compiled by build-time weight:** "
                  f"{pct(s['fraction_compiled_by_weight'])} "
                  f"({s['weight_s']['compiled']:.1f} s of {s['weight_s']['total']:.1f} s "
                  f"of cargo `--timings` unit seconds, build scripts excluded)",
                  "",
                  "Weight source per row: "
                  + (", ".join(f"`{k}` {v}" for k, v in s["weight_source"].items()) or "none"),
                  "Bytes source per row: "
                  + (", ".join(f"`{k}` {v}" for k, v in s["rmeta_source"].items()) or "none"),
                  ""]
        v = s.get("verdict") or {}
        if v.get("verdict"):
            lines.append(f"- **verdict:** {v['verdict']}"
                         + (" (provisional: sampled, truncated or host-bounded)"
                            if v.get("provisional") else ""))
            if v.get("count_floor") is not None:
                lines.append(f"- **count range:** {pct(v['count_floor'])} floor to "
                             f"{pct(v['count_ceiling'])} ceiling, against a "
                             f"{pct(v['count_bar'])} bar")
                if v.get("indeterminate"):
                    lines.append(f"- **the bar sits inside that range:** "
                                 f"{', '.join(v['indeterminate'])} cannot be decided from "
                                 f"this run")
            lines.append("")
        if s["error_histogram"]:
            on_dep = s["error_origin"].get("dependency", 0)
            lines += [f"Failed: {s['counts']['failed']} crates excluded, "
                      f"{on_dep} of them on a dependency's own code.", "",
                      "| first error | crates | where the span lived | first line |",
                      "|---|---:|---|---|"]
            for code, n in s["error_histogram"].items():
                origins = ", ".join(f"{k} {v}" for k, v in
                                    s["error_origins_by_code"].get(code, {}).items())
                example = (s["error_examples"].get(code) or "").replace("|", "\\|")[:160]
                lines.append(f"| `{code}` | {n} | {origins or '-'} | {example} |")
            lines.append("")
        if s["unavailable_histogram"]:
            lines.append("Unavailable (not exclusions): "
                         + ", ".join(f"`{k}` {v}" for k, v in s["unavailable_histogram"].items()))
            lines.append("")
        for weak in s.get("weak") or []:
            lines.append(f"- caution: {weak}")
        if s.get("weak"):
            lines.append("")
    lines += _cost_block(result.get("cost") or {})
    lines += _blind_spots()
    return "\n".join(lines)


def _cost_block(cost: dict) -> list[str]:
    if not cost.get("projected_billed_minutes"):
        return []
    return ["## Cost", "",
            f"{cost['crate_seconds']} s of crate work measured; {cost['runner']} bills at "
            f"${cost['usd_per_minute']}/min, so this run projects to "
            f"{cost['projected_billed_minutes']} billed minutes, ~${cost['projected_usd']}. "
            f"({cost.get('basis', '')}.)", ""]


def _blind_spots() -> list[str]:
    return [
        "## What this harness cannot see",
        "",
        "- **Features.** Only the default feature set is compiled. A crate whose "
        "non-default feature fails is counted as compiled.",
        "- **Targets.** Only the host target. A crate that only fails for "
        "`wasm32` or a cross target is counted as compiled.",
        "- **Proc macros and build scripts.** Both run, but the crate's own code is "
        "stopped at metadata: a failure that only shows up in codegen, linking or "
        "optimisation is invisible here.",
        "- **Binaries and examples.** The crate is compiled as a library dependency, "
        "so a bin-only crate is `unavailable` (`no-library-target`) rather than "
        "excluded, and a library's `[[bin]]` targets are not compiled.",
        "- **Version drift.** The newest stable version of each crate is used, not "
        "the version a real project's lock file pins. In cache mode the version "
        "actually used is the one on the local disk; it is recorded per row.",
        "",
    ]


def pct(value) -> str:
    return "n/a" if value is None else f"{100 * value:.1f}%"


def json_dumps(obj) -> str:
    return json.dumps(obj, indent=2, sort_keys=False) + "\n"
