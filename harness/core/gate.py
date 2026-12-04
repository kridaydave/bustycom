"""The memory gate: a run is only usable when every case carries its peaks.

Wall time is not gated here and never can be on a shared host; `ru_maxrss` is an
exact per-process high-water mark from `wait4` and `tree_pss_kb` is the sampled
sum of `Pss` over the process tree, so both survive a busy runner. A case fails
the gate when either peak is null, when a glob its plan asked for matched no
file, or when it failed for a reason that is not a declined metric.

A declined case is one the plan or the driver chose not to measure (a tier past
the runner's ceiling, for example). It is recorded with its reason and is not a
success: it never reaches a slope.
"""

PEAKS = ("maxrss_kb", "tree_pss_kb")

# A process that died asking the kernel for memory: the kernel's SIGKILL, or an
# abort whose stderr says so. A timeout is not one of these, and neither is a
# rustc panic (101) or an ordinary nonzero exit.
_ALLOC = ("memory allocation of", "cannot allocate memory", "out of memory")


def exhaustion(row) -> str:
    """Why this sample looks like a memory ceiling, or "" when it does not."""
    if row.get("timed_out"):
        return ""
    exit_code = row.get("exit")
    head = (row.get("err_head") or "").lower()
    if exit_code in (137, -9):
        return f"exit {exit_code} (killed)"
    for needle in _ALLOC:
        if needle in head:
            return f"{needle!r} in stderr"
    if exit_code in (134, -6):
        return f"exit {exit_code} (abort)"
    return ""


def exhausted_cases(rows) -> dict:
    """{case id: declined reason} for the cases that died asking for memory.

    The runner records `status: ok` for a compile that exited nonzero -- only a
    probe assertion changes the status -- so the exit code and stderr, never the
    status, decide this. A case that ran out of memory is a declined metric; any
    other failure must still fail the gate.
    """
    out = {}
    for row in rows:
        why = exhaustion(row)
        case = row.get("case")
        if why and case and case not in out:
            out[case] = f"declined: rustc died asking the kernel for memory ({why})"
    return out


def check(rows, *, expected=(), declined=None) -> dict:
    """Every measured row carries both peaks and the bytes its plan asked for."""
    declined = dict(declined or {})
    cases, failures, seen = [], [], set()
    counted = {"ok": 0, "failed": 0, "declined": 0}
    for row in rows:
        case = row.get("case")
        seen.add(case)
        if case in declined:
            continue
        reasons = []
        if row.get("status") != "ok" or row.get("exit") != 0:
            detail = row.get("fail") or f"exit={row.get('exit')}"
            reasons.append(f"failed: {row.get('status')} ({detail})")
        for peak in PEAKS:
            if not row.get(peak):
                reasons.append(f"{peak} is null")
        for pattern, size in (row.get("sizes") or {}).items():
            if not (size or {}).get("files"):
                reasons.append(f"sizes glob {pattern!r} matched nothing")
        entry = {"case": case, "status": row.get("status"), "rep": row.get("rep"),
                 "exit": row.get("exit"), "maxrss_kb": row.get("maxrss_kb"),
                 "tree_pss_kb": row.get("tree_pss_kb"),
                 "sizes": {p: (s or {}).get("files") for p, s in (row.get("sizes") or {}).items()},
                 "failures": reasons}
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
    counted["declined"] = len(declined)
    return {"ok": not failures, "cases": cases, "failed": failures,
            "declined": declined, "counts": counted}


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
        if not delta:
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
