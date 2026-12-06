#!/usr/bin/env python3
"""Render the syn-cost README block from the artifact.

One function, `block(artifact)`, owns every figure and every sentence in the
block; `measure.py` writes what it returns and `check_render.py` requires the
README to carry it character for character. Nothing here measures anything.
"""

MIB = 1048576.0
MB = 1e6


def mib(n):
    return "%.3f" % (n / MIB)


def mb(n):
    return "%.2f" % (n / MB)


def slope(rows, key, x="lines"):
    """Least squares through the origin over (x, key)."""
    num = sum(r[x] * r[key] for r in rows)
    den = sum(r[x] ** 2 for r in rows)
    return num / den if den else 0.0


def block(a):
    rows = a["rows"]
    hold = [r for r in rows if r["arm"] == "hold"]
    stream = [r for r in rows if r["arm"] == "stream"]
    hold.sort(key=lambda r: r["lines"])
    stream.sort(key=lambda r: r["lines"])

    bpl = slope(hold, "peak_live_bytes")
    bpi = slope(hold, "peak_live_bytes", x="items")
    per_line = [r["peak_live_bytes"] / r["lines"] for r in hold]
    spread = (max(per_line) - min(per_line)) / min(per_line) * 100.0
    at_1m = bpl * 1000000.0
    target = a["target_mb"] * MB

    lines = []
    lines.append("| type | bytes |")
    lines.append("|---|---:|")
    for s in a["sizes"]:
        lines.append("| `%s` | %d |" % (s["type"], s["bytes"]))
    lines.append("")
    lines.append("| arm | rung | lines | files | source bytes | items | occupied peak (MiB) "
                 "| one file (MiB) | VmHWM (MiB) | B/line | B/item |")
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for r in stream + hold:
        lines.append("| %s | %s | %d | %d | %d | %d | %s | %s | %s | %.1f | %d |" % (
            r["arm"], r["tier"], r["lines"], r["files"], r["source_bytes"], r["items"],
            mib(r["peak_live_bytes"]), mib(r["max_file_growth_bytes"]),
            mib(r["vmhwm_kb"] * 1024),
            r["peak_live_bytes"] / r["lines"], r["peak_live_bytes"] / r["items"]))
    lines.append("")
    lines.append("Holding a parsed crate costs **%.1f B per source line** and **%.1f kB per "
                 "top-level item** (least squares through the origin over %d rungs; the per-line "
                 "readings differ by %.2f%%, so the rungs are the same shape and the number is not "
                 "a fit's accident). Carried to 1,000,000 lines that is **%s MB, %.0f%% of the "
                 "150 MB target and %.1fx over it**; that 1M cell is **extrapolated**, not measured."
                 % (bpl, bpi / 1000.0, len(hold), spread, mb(at_1m),
                    at_1m / target * 100.0, at_1m / target))
    lines.append("")
    worst = a["real"]["worst"][0]
    lines.append("One file at a time instead, and each figure with its own subject: over "
                 "`%s`'s %d files and %s MB of source the streaming arm peaks at **%s MiB** of "
                 "live allocation, its largest single file being %d B of source; over the %s "
                 "tier's %d files and %s MB it peaks at **%s MiB**, and the worst single file "
                 "there adds **%s MiB** above the run's previous high-water mark."
                 % (a["real"]["crate"], a["real"]["files"], mb(a["real"]["source_bytes"]),
                    mib(a["real"]["peak_live_bytes"]), worst["source_bytes"],
                    stream[-1]["tier"], stream[-1]["files"], mb(stream[-1]["source_bytes"]),
                    mib(stream[-1]["peak_live_bytes"]), mib(stream[-1]["max_file_growth_bytes"])))
    return "\n".join(lines) + "\n"


def verdict(art):
    """The gates the numbers must pass before the block may be published."""
    problems = []
    rows = art["rows"]
    for r in rows:
        if not r["files"] or not r["items"]:
            problems.append("arm %s at %s consumed nothing" % (r["arm"], r["tier"]))
    hold = sorted((r for r in rows if r["arm"] == "hold"), key=lambda r: r["lines"])
    stream = sorted((r for r in rows if r["arm"] == "stream"), key=lambda r: r["lines"])
    if len(hold) < 2:
        problems.append("fewer than two hold rungs, so no slope exists")
        return {"ok": False, "problems": problems}
    if not all(later["peak_live_bytes"] > earlier["peak_live_bytes"]
               for earlier, later in zip(hold, hold[1:])):
        problems.append("the held crate does not grow with the rung")
    per_line = [r["peak_live_bytes"] / r["lines"] for r in hold]
    if (max(per_line) - min(per_line)) / min(per_line) > 0.02:
        problems.append("the hold arm's bytes per line move by more than 2%% between rungs "
                        "(%.1f%%)" % ((max(per_line) - min(per_line)) / min(per_line) * 100.0))
    for s, h in zip(stream, hold):
        if s["peak_live_bytes"] >= h["peak_live_bytes"]:
            problems.append("the streaming arm peaks at or above the holding arm at %s, so the "
                            "two are mislabelled" % s["tier"])
    if len(stream) > 1 and stream[-1]["peak_live_bytes"] > 2 * stream[0]["peak_live_bytes"]:
        problems.append("the streaming arm's peak grows with the crate")
    return {"ok": not problems, "problems": problems}
