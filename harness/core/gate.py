"""The memory gate: a run is only usable when every case carries its peaks.

Wall time is not gated here and never can be on a shared host; `ru_maxrss` is an
exact per-process high-water mark from `wait4` and `tree_pss_kb` is the sampled
sum of `Pss` over the process tree, so both survive a busy runner. A case fails
the gate when either peak is null, when a glob its plan asked for matched no
file, or when it failed for a reason that is not a declined metric.

One null is honest rather than a failure: a case that exited 0, carries its exact
`maxrss_kb`, and recorded `pss_samples == 0` was shorter than one poll interval,
so polling could not observe it. Its `tree_pss_kb` stays null with a
`tree_pss_unmeasured` reason and does not by itself fail the tier, because
`ru_maxrss` is the exact peak for that process. A case that did land a sample
but whose PSS is still null or zero fails as before: the sampler saw it and
recorded nothing, which is a broken measurement.

A declined metric is one case that died asking the kernel for memory: the
kernel's SIGKILL, or an abort whose stderr names the allocation. That is decided
per row, never per case, so a sibling rep of the same case still has to pass
every check. `declined` also takes cases that were never run at all (a tier past
the runner's ceiling, say), by id with a reason; neither kind of decline is a
success, and neither reaches a slope.
"""

PEAKS = ("maxrss_kb", "tree_pss_kb")

# rustc's abort line, verbatim: `memory allocation of 8 bytes failed`. Anchored on
# both halves so a compile error or a probe assertion that merely mentions memory
# is not excused as a ceiling.
_ALLOC = ("memory allocation of ", "bytes failed")

# What a row says when the poller could not observe PSS at all; the row's own
# reason wins when it carries one.
_UNMEASURED_PSS = ("the process tree exited inside one poll interval, so no Pss "
                   "sample landed; ru_maxrss is the exact peak")


def pss_unmeasured(row) -> bool:
    """True when a clean process exited before the sampler could read its Pss.

    Only a process that exited 0 with its exact `ru_maxrss` qualifies: polling
    cannot observe a process shorter than its interval, and `ru_maxrss` is the
    exact peak for it, so null PSS is the honest record. The host must also
    expose Pss at all (`pss_supported`) and the target must not have refused
    the read (`pss_denied == 0`): a host without `smaps_rollup`, or a target
    that denies it, makes every reading zero, which is a broken measurement and
    fails. A row with a sample (`pss_samples` > 0), a nonzero exit, or no exact
    maxrss keeps the old rule and fails too.
    """
    return (row.get("pss_samples") == 0
            and row.get("pss_denied") == 0
            and row.get("pss_supported")
            and row.get("exit") == 0
            and row.get("status") == "ok"
            and bool(row.get("maxrss_kb"))
            and not row.get("tree_pss_kb"))


def exhaustion(row) -> str:
    """Why this sample died asking for memory, or "" when it did not.

    The runner records `status: "ok"` for any nonzero exit -- only a probe
    assertion changes the status -- so the exit code and the captured stderr
    decide this. A timeout is never it, and an abort counts only when its stderr
    names the allocation: rustc aborts on a stack overflow too, with no
    allocation text, and that is a compiler crash, not a ceiling.
    """
    if row.get("timed_out"):
        return ""
    exit_code = row.get("exit")
    # The head and the tail both, because rustc's abort line is its last output and
    # the head of a long stderr is wherever the compile started.
    text = ((row.get("err_head") or "") + " " + (row.get("err_tail") or "")).lower()
    if exit_code in (137, -9):
        return f"exit {exit_code} (killed)"
    if all(needle in text for needle in _ALLOC):
        return "memory allocation abort in stderr"
    return ""


def exhausted_cases(rows) -> dict:
    """{case id: declined reason} for the cases with a row that died for memory.

    The driver uses this to decide that a tier has reached the runner's memory;
    `check` still inspects every row itself, so this never excuses a sibling rep.
    """
    out = {}
    for row in rows:
        why = exhaustion(row)
        case = row.get("case")
        if why and case and case not in out:
            out[case] = f"declined: rustc died asking the kernel for memory ({why})"
    return out


def check(rows, *, expected=(), declined=None, declinable=True) -> dict:
    """Every measured row carries both peaks and the bytes its plan asked for.

    `declinable=False` refuses the memory decline itself: the floor case runs
    `rustc --version`, which cannot legitimately need the runner's memory, so a
    killed floor sample is a broken measurement and must fail, not pass quietly.
    """
    declined = dict(declined or {})
    cases, failures, seen = [], [], set()
    counted = {"ok": 0, "failed": 0, "declined": 0}
    declined_rows = {}
    for row in rows:
        case = row.get("case")
        seen.add(case)
        if case in declined:
            continue
        spent = exhaustion(row) if declinable else ""
        if spent:
            key = f"{case} rep {row.get('rep')}"
            declined_rows[key] = f"declined: rustc died asking the kernel for memory ({spent})"
            counted["declined"] += 1
            cases.append({"case": case, "status": row.get("status"), "rep": row.get("rep"),
                          "exit": row.get("exit"), "maxrss_kb": row.get("maxrss_kb"),
                          "tree_pss_kb": row.get("tree_pss_kb"),
                          "pss_samples": row.get("pss_samples"),
                          "pss_denied": row.get("pss_denied"),
                          "tree_samples": row.get("tree_samples"),
                          "pss_supported": row.get("pss_supported"), "sizes": {},
                          "failures": [], "declined": declined_rows[key]})
            continue
        reasons = []
        unmeasured = ""
        if row.get("status") != "ok" or row.get("exit") != 0:
            detail = row.get("fail") or f"exit={row.get('exit')}"
            reasons.append(f"failed: {row.get('status')} ({detail})")
        # A live process that refused its Pss read leaves the tree PSS
        # incomplete even when siblings gave one; that is a broken measurement,
        # not a process too short to poll, and never an honest null.
        if row.get("pss_denied"):
            reasons.append(
                f"tree_pss_kb could not be read for {row['pss_denied']} live "
                f"process(es): Pss was denied (dumpability or ownership)")
        for peak in PEAKS:
            if row.get(peak):
                continue
            if peak == "tree_pss_kb" and pss_unmeasured(row):
                unmeasured = row.get("tree_pss_unmeasured") or _UNMEASURED_PSS
                continue
            reasons.append(f"{peak} is null")
        for pattern, size in (row.get("sizes") or {}).items():
            size = size or {}
            if not size.get("files"):
                reasons.append(f"sizes glob {pattern!r} matched nothing")
            if not size.get("bytes"):
                reasons.append(f"sizes glob {pattern!r} recorded no bytes")
        # An incremental case whose cache wrote nothing is the same silent no-op:
        # `incremental_stats` returns zeros for a missing directory, so a zero
        # dep graph would otherwise pass as a measured floor.
        if "incr_dep_graph_bytes" in row:
            for key, name in (("incr_bytes", "the incremental cache"),
                              ("incr_dep_graph_bytes", "the incremental dep graph")):
                if not row.get(key):
                    reasons.append(f"{name} recorded no bytes")
        entry = {"case": case, "status": row.get("status"), "rep": row.get("rep"),
                 "exit": row.get("exit"), "maxrss_kb": row.get("maxrss_kb"),
                 "tree_pss_kb": row.get("tree_pss_kb"),
                 "pss_samples": row.get("pss_samples"),
                 "pss_denied": row.get("pss_denied"),
                 "tree_samples": row.get("tree_samples"),
                 "pss_supported": row.get("pss_supported"),
                 "sizes": {p: (s or {}).get("files") for p, s in (row.get("sizes") or {}).items()},
                 "failures": reasons}
        if unmeasured:
            entry["unmeasured"] = unmeasured
        cases.append(entry)
        if reasons:
            failures.append(f"{case} rep {row.get('rep')}: " + "; ".join(reasons))
            counted["failed"] += 1
        else:
            counted["ok"] += 1
    for case in expected:
        if case not in seen and case not in declined:
            failures.append(f"{case}: the plan scheduled it and no sample was recorded")
            counted["failed"] += 1
    counted["declined"] += len(declined)
    return {"ok": not failures, "cases": cases, "failed": failures,
            "declined": declined, "declined_rows": declined_rows, "counts": counted}


def slope(points, *, floor_kb=None) -> dict:
    """Bytes and RSS per line between tiers, and where the fixed floor stops dominating.

    `points` is one {tier, lines, bytes, rss_kb, pss_kb} per measured tier, for one
    variant. The overall rate is first tier to last; adjacent rates show whether the
    line is straight, which is what tells a per-line cost from a fixed one.
    """
    points = sorted((p for p in points if p.get("lines")), key=lambda p: p["lines"])
    out = {"points": points, "pairs": []}

    def rate(a, b, key):
        delta = b["lines"] - a["lines"]
        # A missing measurement is not a zero: an endpoint the sampler never
        # priced leaves that rate unavailable, while the others still report.
        if not delta or a.get(key) is None or b.get(key) is None:
            return None
        return round((b[key] - a[key]) / delta, 6)

    for a, b in zip(points, points[1:]):
        out["pairs"].append({
            "from": a["tier"], "to": b["tier"],
            "lines": b["lines"] - a["lines"],
            "bytes_per_line": rate(a, b, "bytes"),
            "rss_kb_per_line": rate(a, b, "rss_kb"),
            "pss_kb_per_line": rate(a, b, "pss_kb"),
        })
    if len(points) >= 2:
        first, last = points[0], points[-1]
        overall = {"from": first["tier"], "to": last["tier"],
                   "lines": last["lines"] - first["lines"],
                   "bytes_per_line": rate(first, last, "bytes"),
                   "rss_kb_per_line": rate(first, last, "rss_kb"),
                   "pss_kb_per_line": rate(first, last, "pss_kb")}
        out["overall"] = overall
        rate_kb = overall["rss_kb_per_line"]
        out["floor_kb"] = floor_kb
        out["floor_cross_lines"] = (round(floor_kb / rate_kb)
                                    if floor_kb and rate_kb and rate_kb > 0 else None)
    return out
