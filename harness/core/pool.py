"""The per-worker cost of one codegen pool, and the crossover `n* = W(1+K)`.

#10's falsifier is one number wide: `K`, the per-worker memory a real backend
pool holds as a multiple of one codegen unit's MIR share. `n* = W(1+K)` is the
module count where the streaming feed's peak equals the frontend `X` it
replaces, so against rustc's default 16 codegen units the feed pays when
`n* < 16` and saves nothing when `n* > 16`.

The per-worker cost is read two ways, and they are not the same number:

  marginal    (peak at four workers − peak at one) / 3. A difference between
              two peaks of the same process, so the fork floor and the shared
              frontend cancel exactly. This is what an added worker costs.
  standalone  peak at four workers / 4 − pool floor. The average per worker of
              a peak that already contains the frontend once. At tier scale the
              frontend is hundreds of MB, so a quarter of it is charged to every
              worker; it is an upper bound, not a marginal.

`K` takes the unit's MIR share as its denominator: `(X − floor) / 16`, where `X`
is the process RSS when `codegen_crate` starts and the floor is the empty
`rustc --version` process. Both peaks and `X` come from the same tier shape.

A pool whose peak sits inside the instrument floor's band is the instrument
rather than the arm; `floor_band_kb` carries that band so a caller can say so.
"""

WORKERS = 4
CGUS = 16

# M2's mid/opt3 codegen increment: the whole `Y` the feed removes when `P_b < X`.
Y_MB = 46.7

# #10 measured `/bin/true` through the same fork+wait4 path moving inside this
# band, on the device, in one session. A peak inside it is the instrument rather
# than the arm. Both ends are carried, not only the low one: the top is what a
# reader needs to know a number cleared.
FLOOR_BAND_KB = (6963, 13107)  # 6.8-12.8 MB, MB = kB/1024


def _mb(kb):
    return None if kb is None else round(kb / 1024, 3)


def per_worker(peaks_kb, pool_floor_kb, instrument_floor_kb=None, workers=WORKERS,
               spreads_kb=None):
    """The two per-worker readings from the peaks at 1, 2 and 4 workers.

    `peaks_kb` is {worker count: exact ru_maxrss kB}. `pool_floor_kb` is the
    empty pool (`rustc --version`): the standalone reading subtracts it.
    `instrument_floor_kb` is `/bin/true` through the same fork+wait4 path; it is
    reported, never subtracted, because it is the orchestrator's resident set.
    `spreads_kb` is {worker count: (min, max)} over the reps: a marginal smaller
    than the widest peak's own spread is inside the noise and is not claimed.
    """
    p1, p2, p4 = peaks_kb.get(1), peaks_kb.get(2), peaks_kb.get(4)
    spreads_kb = spreads_kb or {}
    out = {"peaks_kb": {str(w): peaks_kb.get(w) for w in (1, 2, 4)},
           "peaks_mb": {str(w): _mb(peaks_kb.get(w)) for w in (1, 2, 4)},
           "spreads_kb": {str(w): list(v) for w, v in spreads_kb.items()},
           "pool_floor_kb": pool_floor_kb,
           "instrument_floor_kb": instrument_floor_kb,
           "instrument_floor_mb": _mb(instrument_floor_kb),
           "floor_band_kb": list(FLOOR_BAND_KB),
           "floor_band_mb": [_mb(lo) for lo in FLOOR_BAND_KB],
           "marginal_kb": None, "standalone_kb": None,
           "marginal_mb": None, "standalone_mb": None,
           "largest_spread_kb": None, "marginal_claimable": None}
    if p1 is not None and p4 is not None and workers > 1:
        marginal = (p4 - p1) / (workers - 1)
        out["marginal_kb"] = round(marginal)
        out["marginal_mb"] = _mb(marginal)
    if p4 is not None and pool_floor_kb is not None:
        standalone = p4 / workers - pool_floor_kb
        out["standalone_kb"] = round(standalone)
        out["standalone_mb"] = _mb(standalone)
    widest = max((hi - lo for lo, hi in spreads_kb.values()), default=None)
    out["largest_spread_kb"] = widest
    if out["marginal_kb"] is not None:
        # A pool's per-worker cost is non-negative; a marginal that is negative,
        # or no wider than the peaks' own spread, cannot carry the feed's verdict.
        out["marginal_claimable"] = out["marginal_kb"] > max(widest or 0, 0)
    # A peak inside the /bin/true band is the instrument, not the arm. The band
    # is a fact about this session, printed so a reader never has to guess.
    floor = instrument_floor_kb or 0
    out["peaks_inside_instrument_floor"] = {
        str(w): bool(peaks_kb.get(w) is not None and floor and peaks_kb[w] <= floor)
        for w in (1, 2, 4)}
    return out


def crossover(per_worker_kb, share_kb, *, workers=WORKERS, cgus=CGUS, y_mb=Y_MB,
              spread_kb=None):
    """`K`, `n* = W(1+K)`, and whether the feed saves anything at `cgus` units.

    `share_kb` is one codegen unit's MIR share, `(X − floor) / cgus` in kB. A
    missing per-worker or a zero share is unavailable, never a fabricated K.
    `spread_kb` rides beside the number: a K read off a marginal that is no
    wider than the peaks' own spread is a point without a width.
    """
    if not per_worker_kb or not share_kb or share_kb <= 0:
        return {"K": None, "one_plus_k": None, "n_star": None,
                "saves": None, "saving_mb": None, "spread_kb": spread_kb,
                "spread_mb": _mb(spread_kb),
                "verdict": "unavailable: no per-worker reading or no MIR share"}
    one_plus_k = per_worker_kb / share_kb
    n_star = workers * one_plus_k
    saves = n_star < cgus
    if saves:
        verdict = (f"n* {n_star:.1f} < {cgus}: the feed pays and removes the "
                   f"whole {y_mb:g} MB")
    elif n_star == cgus:
        verdict = f"n* {n_star:.1f} = {cgus}: the feed is exactly at the crossover"
    else:
        verdict = (f"n* {n_star:.1f} > {cgus}: the feed saves 0 at the default "
                   f"shape; C1 is the only lever left")
    return {"K": round(one_plus_k - 1, 3), "one_plus_k": round(one_plus_k, 3),
            "n_star": round(n_star, 2), "saves": saves,
            "saving_mb": y_mb if saves else 0.0,
            "spread_kb": spread_kb, "spread_mb": _mb(spread_kb),
            "verdict": verdict}


def report(peaks_kb, pool_floor_kb, frontend_kb, *,
           instrument_floor_kb=None, workers=WORKERS, cgus=CGUS, y_mb=Y_MB,
           spreads_kb=None):
    """The whole arithmetic: both per-worker readings, both K, both verdicts.

    `frontend_kb` is `X`, the process RSS when `codegen_crate` starts. The unit's
    MIR share is `(X − pool_floor) / cgus`; the empty pool is what X is net of,
    because the frontend state sits on top of the same process floor.
    """
    pw = per_worker(peaks_kb, pool_floor_kb, instrument_floor_kb, workers, spreads_kb)
    share = None
    if frontend_kb is not None and pool_floor_kb is not None and cgus:
        share = max(0, frontend_kb - pool_floor_kb) / cgus
    out = {"per_worker": pw, "frontend_kb": frontend_kb, "frontend_mb": _mb(frontend_kb),
           "share_kb": None if share is None else round(share),
           "share_mb": _mb(share), "workers": workers, "cgus": cgus,
           "readings": {}, "recommend": None,
           "why": ("the marginal reading is the one the plan must use: it is a "
                   "difference between two peaks of one process, so the shared "
                   "frontend and the fork floor cancel, while the standalone "
                   "average charges a quarter of the frontend to each worker at "
                   "tier scale. The standalone reading is reported as the upper "
                   "bound the falsifier must also clear.")}
    for name, key in (("marginal", "marginal_kb"), ("standalone", "standalone_kb")):
        out["readings"][name] = crossover(pw.get(key), share,
                                          workers=workers, cgus=cgus, y_mb=y_mb,
                                          spread_kb=pw.get("largest_spread_kb"))
    claimable = pw.get("marginal_claimable")
    if claimable is True:
        out["recommend"] = "marginal"
        out["decided"] = out["readings"]["marginal"]
    else:
        # A marginal that is negative, or smaller than the widest peak's own
        # spread, is not a number this instrument can claim: a pool's per-worker
        # cost is non-negative by construction, so the feed's arithmetic cannot
        # stand on a peak that shrank when workers were added. The plan falls
        # back to the standalone upper bound and says why.
        out["recommend"] = "standalone"
        out["decided"] = dict(out["readings"]["standalone"])
        out["decided"]["provisional"] = True
        spread = pw.get("largest_spread_kb")
        out["decided"]["caveat"] = (
            f"the marginal reading ({pw.get('marginal_mb')} MB per worker) is "
            f"{'negative' if (pw.get('marginal_kb') or 0) < 0 else 'inside the spread'}"
            + (f", against a {_mb(spread)} MB spread of the peaks" if spread else "")
            + "; the plan cannot decide on it and falls back to the standalone "
              "upper bound")
        out["why"] = (
            "the marginal reading is the one the plan would use, because it is a "
            "difference between two peaks of one process and the shared frontend "
            "cancels, but it came out negative: adding workers did not raise the "
            "peak above the run-to-run spread, so the instrument cannot resolve "
            "the pool's per-worker cost at this shape. The standalone upper "
            "bound is the only reading above noise, and it is the bound the "
            "falsifier must also clear.")
    return out
