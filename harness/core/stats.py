"""Numbers on samples. Pure functions, no io.

Every function that feeds a verdict is deterministic: the stats command seeds
its bootstrap from the run id so two calls on the same data agree.
"""

import math
import random


def quantile(sorted_vals, q):
    if not sorted_vals:
        return None
    if len(sorted_vals) == 1:
        return sorted_vals[0]
    pos = (len(sorted_vals) - 1) * q
    lo = math.floor(pos)
    hi = min(lo + 1, len(sorted_vals) - 1)
    return sorted_vals[lo] + (sorted_vals[hi] - sorted_vals[lo]) * (pos - lo)


def describe(values) -> dict | None:
    vals = sorted(v for v in values if v is not None)
    if not vals:
        return None
    n = len(vals)
    med = quantile(vals, 0.5)
    deviations = sorted(abs(v - med) for v in vals)
    iqr = quantile(vals, 0.75) - quantile(vals, 0.25)
    spread = max(vals) - min(vals)
    return {
        "n": n,
        "min": round(vals[0], 4),
        "p25": round(quantile(vals, 0.25), 4),
        "median": round(med, 4),
        "p75": round(quantile(vals, 0.75), 4),
        "max": round(vals[-1], 4),
        "mean": round(sum(vals) / n, 4),
        "sd": round(math.sqrt(sum((v - sum(vals) / n) ** 2 for v in vals) / (n - 1)), 4) if n > 1 else 0.0,
        "mad": round(quantile(deviations, 0.5), 4),
        "iqr": round(iqr, 4),
        # Run-to-run noise relative to the level: this is the floor a claim must clear.
        "cv": round((math.sqrt(sum((v - sum(vals) / n) ** 2 for v in vals) / (n - 1)) / (sum(vals) / n)), 4) if n > 1 and sum(vals) else 0.0,
        "range_pct": round(100.0 * spread / med, 2) if med else None,
    }


def bootstrap_median_ci(values, resamples=2000, alpha=0.05, seed=0):
    vals = [v for v in values if v is not None]
    if len(vals) < 3:
        return None
    rng = random.Random(seed)
    n = len(vals)
    meds = sorted(quantile(sorted(rng.choices(vals, k=n)), 0.5) for _ in range(resamples))
    return {
        "lo": round(quantile(meds, alpha / 2), 4),
        "hi": round(quantile(meds, 1 - alpha / 2), 4),
        "resamples": resamples,
        "level": 1 - alpha,
    }


def drift(values):
    """Slope of the sample index vs value, as a fraction of the median per
    sample. Schott and Scheer say to look for trends: a steady climb or fall
    across one group means environment noise, not the work."""
    vals = [v for v in values if v is not None]
    n = len(vals)
    if n < 4:
        return None
    med = quantile(sorted(vals), 0.5)
    if not med:
        return None
    xs = list(range(n))
    mx, my = sum(xs) / n, sum(vals) / n
    denom = sum((x - mx) ** 2 for x in xs)
    slope = sum((x - mx) * (y - my) for x, y in zip(xs, vals)) / denom
    return round(100.0 * slope * (n - 1) / med, 2)  # percent of median across the whole group


def detect_outliers(values, k: float = 3.5) -> list[int]:
    """Indices whose value is past median + k * MAD (scaled), both directions."""
    vals = [v for v in values if v is not None]
    if len(vals) < 4:
        return []
    med = quantile(sorted(vals), 0.5)
    mad = quantile(sorted(abs(v - med) for v in vals), 0.5)
    if mad <= 0:
        return []
    scale = 1.4826 * mad
    return [i for i, v in enumerate(values)
            if v is not None and abs(v - med) / scale > k]


def _median_diff(a, b):
    return quantile(sorted(a), 0.5) - quantile(sorted(b), 0.5)


def compare(a, b, seed=0, resamples=2000) -> dict:
    """Compare two sample sets. Verdict is one of faster, slower, no_measurable_difference.

    Paired when the two series are interleaved one-to-one (same length), because
    pairing cancels drift. Otherwise a bootstrapped difference of medians.
    """
    a = [x for x in a if x is not None]
    b = [x for x in b if x is not None]
    out = {"n_a": len(a), "n_b": len(b), "paired": False}
    if not a or not b:
        out.update(verdict="inconclusive", reason="one side has no samples")
        return out
    rng = random.Random(seed)
    if len(a) == len(b) and len(a) >= 3:
        pairs = [(x, y) for x, y in zip(a, b) if x is not None and y is not None]
        diffs = [y - x for x, y in pairs]
        boots = sorted(quantile(sorted(rng.choices(diffs, k=len(diffs))), 0.5) for _ in range(resamples))
        out["paired"] = True
        key = "median_paired_delta"
    else:
        diffs = None
        boots = sorted(_median_diff(rng.choices(a, k=len(a)), rng.choices(b, k=len(b))) for _ in range(resamples))
        key = "median_delta"
    lo, hi = quantile(boots, 0.025), quantile(boots, 0.975)
    delta = quantile(sorted(diffs), 0.5) if diffs is not None else _median_diff(a, b)
    med_a = quantile(sorted(a), 0.5)
    # the noise floor: how much the samples disagree with themselves
    noise = max(quantile(sorted(abs(x - quantile(sorted(a), 0.5)) for x in a), 0.5),
                quantile(sorted(abs(x - quantile(sorted(b), 0.5)) for x in b), 0.5)) * 1.4826
    out.update({
        key: round(delta, 4),
        "delta_pct": round(100.0 * delta / med_a, 2) if med_a else None,
        "ci95": [round(lo, 4), round(hi, 4)],
        "noise_floor_abs": round(noise, 4),
        "excludes_zero": lo > 0 or hi < 0,
    })
    if lo > 0 or hi < 0:
        out["verdict"] = "slower" if delta > 0 else "faster"
    else:
        out["verdict"] = "no_measurable_difference"
    if lo > 0 or hi < 0:
        if abs(delta) < noise:
            out["caution"] = ("significant but smaller than the run-to-run spread; "
                              "rerun with more reps before shipping the claim")
    return out


def mde(sd, n, z=1.96) -> float:
    """Smallest median shift this n of samples could resolve, 95% c."""
    if not n or not sd:
        return 0.0
    return z * sd / math.sqrt(n)