#!/usr/bin/env python3
"""Peak memory as a line: `peak = floor + slope * lines`, and what the ratio does.

Two compilers compiling the same crate cost a fixed amount to start and a marginal
amount per line of source. Writing that down turns "we use N times less memory" into
an arithmetic object with three numbers, and the third is the one that decides
whether a claim survives a bigger crate:

  floor_ratio   F_rustc / F_bustc at zero lines  -- what a small program sees
  asymptote     s_rustc / s_bustc as lines grow  -- the ceiling a slope cut reaches
  crossing(N)   the size at which the ratio equals N, when one exists

A ratio that falls with size is not a defect and not a bug in the instrument: it is
what a floor gap looks like beside a slope parity. The asymptote is the bar that can
be funded, because a target that only holds below 1,400 lines is a claim about small
programs.

Everything here is MB and MB per 1,000 lines. Inputs are the kB values the harness
records, so `from_kb` is the only unit conversion in the module.
"""

KB_PER_MB = 1024.0


def from_kb(floor_kb, slope_kb_per_1k):
    return floor_kb / KB_PER_MB, slope_kb_per_1k / KB_PER_MB


def peak(floor_mb, slope_mb_per_1k, lines):
    return floor_mb + slope_mb_per_1k * lines / 1000.0


def ratio(fit_rustc, fit_bustc, lines):
    """The measured claim: rustc's peak divided by bustc's, at `lines`."""
    return (peak(*fit_rustc, lines) / peak(*fit_bustc, lines))


def fit(points):
    """Least squares `y = floor + slope*x` over [(lines, kB)], with the model's own error.

    `held_out_pct` is the fit on every point but the largest, scored on that largest
    point: an interpolation's error says nothing about an extrapolation, and every
    row a reader cares about past the ladder is an extrapolation.
    """
    n = len(points)
    if n < 2:
        raise ValueError("a line needs two points, got %d" % n)
    mx = sum(x for x, _ in points) / n
    my = sum(y for _, y in points) / n
    sxx = sum((x - mx) ** 2 for x, _ in points)
    sxy = sum((x - mx) * (y - my) for x, y in points)
    if sxx == 0:
        raise ValueError("every point has the same line count")
    slope = sxy / sxx
    floor = my - slope * mx
    ss_tot = sum((y - my) ** 2 for _, y in points)
    ss_res = sum((y - (floor + slope * x)) ** 2 for x, y in points)
    held = None
    if n > 2:
        keep = fit(points[:-1])
        predicted = keep["floor_kb"] + keep["slope_kb_per_line"] * points[-1][0]
        held = round(100.0 * (points[-1][1] - predicted) / points[-1][1], 2)
    return {"floor_kb": floor, "slope_kb_per_line": slope,
            "slope_kb_per_1k_lines": slope * 1000.0,
            "r2": None if ss_tot == 0 else round(1 - ss_res / ss_tot, 6),
            "points": len(points), "held_out_pct": held}


def asymptote(fit_rustc, fit_bustc):
    """`s_rustc / s_bustc`: the ratio as lines go to infinity. The floor cancels."""
    return fit_rustc[1] / fit_bustc[1]


def floor_ratio(fit_rustc, fit_bustc):
    return fit_rustc[0] / fit_bustc[0]


def crossing(fit_rustc, fit_bustc, n):
    """The line count at which the ratio equals `n`, or None when no positive size does.

    Solving  F_r + s_r L = n (F_b + s_b L)  gives  L = (F_r - n F_b)/(n s_b - s_r).
    A negative solution means the ratio is already through `n` at zero lines and falls
    from there; a denominator of zero means it never moves at all.
    """
    fr, sr = fit_rustc
    fb, sb = fit_bustc
    num, den = fr - n * fb, n * sb - sr
    if abs(den) < 1e-12:
        return None
    lines = num / den * 1000.0
    return lines if lines > 0 else None


def slope_budget(fit_rustc, floor_bustc, lines, n):
    """The slope bustc may have at `lines` and still hit ratio `n`; MB per 1,000 lines.

    Negative means the target peak is below bustc's own floor, i.e. no slope reaches
    it: the floor has to move too.
    """
    fr, sr = fit_rustc
    target = peak(fr, sr, lines) / n
    return (target - floor_bustc) / (lines / 1000.0), target


def summary(fit_rustc, fit_bustc, sizes=(), bars=(10, 5, 3, 2)):
    """One object with every derived number a report needs, so none is recomputed by hand."""
    out = {"floor_ratio": round(floor_ratio(fit_rustc, fit_bustc), 3),
           "asymptote": round(asymptote(fit_rustc, fit_bustc), 3),
           "crossing_lines": {}, "slope_needed_mb_per_1k": {},
           "cut_needed_pct": {}, "ratio_at": {}, "tenx_budget": []}
    for n in bars:
        out["crossing_lines"]["%dx" % n] = crossing(fit_rustc, fit_bustc, n)
        needed = fit_rustc[1] / n
        out["slope_needed_mb_per_1k"]["%dx" % n] = round(needed, 3)
        out["cut_needed_pct"]["%dx" % n] = round(100.0 * (1 - needed / fit_bustc[1]), 1)
    for lines in sizes:
        out["ratio_at"][str(lines)] = round(ratio(fit_rustc, fit_bustc, lines), 3)
        budget, target = slope_budget(fit_rustc, fit_bustc[0], lines, 10)
        out["tenx_budget"].append({
            "lines": lines, "target_mb": round(target, 1),
            "slope_budget_mb_per_1k": round(budget, 3),
            "cut_needed_pct": (round(100.0 * (1 - budget / fit_bustc[1]), 1)
                               if budget > 0 else None)})
    return out
