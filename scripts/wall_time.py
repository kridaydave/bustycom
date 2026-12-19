#!/usr/bin/env python3
"""The wall-time ratchet: a compile that got slower fails, and nothing else does.

Compile speed is the project's second claim and until this file it had **no merge
instrument at all**: `busty.yml`'s `benchmark` job summarized a plan, its noise step was
`continue-on-error`, and it ran on a schedule. A 43% regression to `tier:10k` landed as a
side effect of a correctness fix and survived three days, because no lane measured a wall
against anything and no artifact compared one to a recorded value the way `check_bar.py`
compares a peak (`handoffs/scope/g-speed.md` §0 and §5.1 are the reading).

What a ratchet can and cannot be here. A wall is a property of the compiler **and** the
host, and the crew's rules forbid quoting one across host classes. So a floor is recorded
per host class (CPU model and kernel), a rung with no floor on the class it was measured
on is a **skip with a reason**, never a pass, and the comparing is done against a number
taken on the same class with the same argv.

What is measured. `tier:10k` and `tier:100k` -- the two rungs the claim is about, and the
two where the regression lived. One rung's rep is `perf_counter` around a plain
`subprocess` run: no sampler, no `/proc` walk of the target, because freezing a child to
read its page tables costs it about 150 ms and the harness's clock is then a measurement
of the harness (`head_to_head.py` refuses to publish a wall ratio for exactly that
reason). Warm page cache: one discarded rep per rung before the timed ones.

How it is judged. The median of the timed reps against the recorded floor, with one
tolerance for the whole record. A median above `floor x tolerance` is a **regression** and
exits 2, naming the rung, the milliseconds, the floor and the percentage. A spread wider
than the tolerance band means this session cannot resolve a regression of the size the
ratchet is set to catch: that is exit 5, not a pass and not a failure, because a reading
that cannot decide is not evidence either way.

How a floor is written. `--write --as-writer` re-records every measured rung from the
session that ran it. It **lowers** a floor freely -- a faster tree is the ratchet working
-- and refuses to raise one unless `--raise --why <sentence>` says what paid for the
slower compile, so a budget cannot be widened by accident. `check_derived.py` owns the
generated files; this one is written by its own instrument only, on a branch that says
why.

Exit 0 every priced rung is within its floor, 2 a rung regressed, 3 nothing was measured,
4 no compiler at the path, 5 not decision-grade (no floor on this class, or a spread the
band cannot resolve), 6 the host was too busy for a wall to be claimed.

  ./scripts/wall_time.py --bustc compiler/target/release/bustc --text
  ./scripts/wall_time.py --bustc <path> --rungs tier:10k --reps 5
  ./scripts/wall_time.py --bustc <path> --against <base bustc> --text    # paired, who did it
  ./scripts/wall_time.py --bustc <path> --write --as-writer             # re-record
  ./scripts/wall_time.py --bustc <path> --raise --why "the fix needs a second pass" --write --as-writer
"""

import argparse
import hashlib
import json
import os
import shutil
import statistics
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.join(ROOT, "scripts"))

# The rungs the claim is stated on, and the only ones this file measures by default: the
# 10k crate where the regression was measured at 420-450 ms of 1,122 (43%), and the 100k
# one where it was 6.4 s of 13.6 s. A rung this file does not measure is one it cannot
# ratchet, and the run says so rather than reporting a smaller set as a verdict.
RUNGS = ("tier:10k", "tier:100k")

# The record. Not under `conformance/` and not one of `check_derived.py`'s generated
# files: it is written by this instrument alone, and only by `--write --as-writer`.
FLOOR = os.path.join("bench", "wall-floor.json")

# What a regression has to be before this ratchet calls it one. The 43% that motivated
# this file is 1.43x, so this is three times the smallest thing it must catch; a 10%
# change is inside one session's own rep-to-rep spread on a shared runner, and a ratchet
# set below its instrument's noise is a coin, not a gate.
TOLERANCE = 1.15

# The band for the class-independent reading, and it is wider than the millisecond band
# because the measurement says it has to be. This tree's `tier:100k` wall over rustc's on
# one rung, measured on three classes: 1.555 on the cloud box (`AMD EPYC`, kernel 6.1.158+),
# 1.564 on the CI runner's `AMD EPYC 9V45`, and **1.821 on the CI runner's `AMD EPYC 7763`**
# -- a 17.1% spread from the CPU alone, with `tier:10k` moving the same way (1.571, 1.617,
# 1.727) so it is the class and not the rung. The first version of this file used the
# millisecond band for this reading and read that 17.1% as a regression on a tree whose
# ratio was 1.568 on the box that recorded it.
#
# So: a foreign class is judged coarsely, and a class with its own recorded milliseconds is
# judged exactly. 25% still catches the 43% regression this lane exists for, which is the
# only size it has to catch. What it buys is that a lane which cannot see the difference
# between 1.56 and 1.82 across silicon does not claim one.
RATIO_TOLERANCE = 1.25

# The crew's absolute rule for anything with a millisecond in it: no number above a
# 1-minute load of 2.0. `host.noise()` states a stricter threshold (half the box's
# threads) for a *ratio* read on a shared runner; a wall on a whole box is asked the rule
# the crew wrote, and a reading over it is refused rather than explained.
LOAD_LIMIT = 2.0


def md5(path):
    try:
        with open(path, "rb") as f:
            return hashlib.md5(f.read()).hexdigest()
    except OSError:
        return None


def host_class():
    """The class a wall belongs to: the CPU model as the kernel spells it, and the kernel.

    Two classes are not one claim. The fleet carries at least an EPYC and a Xeon whose
    `hello` own-text differs by 1.5 MB, and a wall differs by more than that, so a floor
    is keyed by this pair and a run on another pair is refused with the name of what it
    was measured on.
    """
    cpu, kernel = "", ""
    try:
        with open("/proc/cpuinfo") as f:
            for line in f:
                if line.startswith("model name"):
                    cpu = line.split(":", 1)[1].strip()
                    break
    except OSError:
        pass
    try:
        kernel = os.uname().release
    except OSError:
        pass
    return {"cpu": cpu or "an unnamed CPU", "kernel": kernel or "unrecorded"}


def load_floor(path=None):
    path = path or FLOOR
    try:
        with open(os.path.join(ROOT, path) if not os.path.isabs(path) else path) as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def class_key(cls):
    return "%s; kernel %s" % (cls["cpu"], cls["kernel"])


def rung_argv(compiler, entry, out_path):
    """The one command line every arm of this rung is given."""
    return [compiler, "--edition", entry["edition"], "--crate-name",
            entry["name"].replace(":", "_"), "--crate-type", entry.get("crate_type", "lib"),
            entry["path"], "-o", out_path]


def one_rep(compiler, entry, out_path, timeout):
    """One timed compile: the wall from spawn to exit, and nothing about the target.

    `subprocess.run` with no monitor, so the number is the compiler's own elapsed time
    rather than the harness's sampling of it. A non-zero exit is recorded and returned,
    never timed as a measurement: a compiler that refuses instantly would otherwise read
    as the fastest tree in the record.
    """
    start = time.perf_counter()
    try:
        done = subprocess.run(rung_argv(compiler, entry, out_path), cwd=ROOT,
                              capture_output=True, text=True, timeout=timeout)
        ms = (time.perf_counter() - start) * 1000.0
        return {"ms": round(ms, 1), "exit": done.returncode,
                "stderr": (done.stderr or "").splitlines()[:3]}
    except subprocess.TimeoutExpired:
        return {"ms": None, "exit": "timeout", "stderr": ["timed out after %ss" % timeout]}


def measure(entries, compiler, reps, warmup, work, timeout, reference=None):
    """Every rung, both arms interleaved, one rep after another.

    The reference arm is not decoration. A wall in milliseconds belongs to a host class,
    so a floor keyed by class can only ratchet the class it was recorded on; the
    compiler's time *against rustc's time on the same rung in the same session* is the
    reading that survives the class, and both are recorded per rep so either can be
    judged. Interleaved and alternating, the order a busy box moves both arms together.
    """
    rows = []
    for entry in entries:
        out = os.path.join(work, entry["name"].replace(":", "-") + ".rlib")
        for _ in range(warmup):
            one_rep(compiler, entry, out, timeout)
            if reference:
                one_rep(reference, entry, out, timeout)
        reps_ms, ref_ms, ratios, exits, problems = [], [], [], [], []
        for index in range(reps):
            order = [(compiler, "bustc"), (reference, "rustc")] if reference else [(compiler, "bustc")]
            if index % 2 and reference:
                order.reverse()
            head = ref = None
            for exe, arm in order:
                rec = one_rep(exe, entry, out, timeout)
                if rec["ms"] is None or rec["exit"] != 0:
                    problems.append("%s exit %s: %s"
                                    % (arm, rec["exit"], "; ".join(rec["stderr"])))
                    exits.append(rec["exit"])
                    continue
                exits.append(0)
                if arm == "bustc":
                    head = rec["ms"]
                else:
                    ref = rec["ms"]
            if head is not None:
                reps_ms.append(head)
            if ref is not None:
                ref_ms.append(ref)
            if head is not None and ref:
                ratios.append(round(head / ref, 4))
        rows.append({"input": entry["name"], "lines": entry["lines"],
                     "sha256": entry["sha256"], "reps": len(reps_ms),
                     "wall_ms": reps_ms,
                     "median_ms": statistics.median(reps_ms) if reps_ms else None,
                     "spread_ms": (max(reps_ms) - min(reps_ms)) if len(reps_ms) > 1 else 0.0,
                     "reference_ms": ref_ms,
                     "reference_median_ms": statistics.median(ref_ms) if ref_ms else None,
                     "ratio": statistics.median(ratios) if ratios else None,
                     "ratios": ratios,
                     "exits": exits,
                     "status": "measured" if reps_ms else "unmeasured",
                     "problems": problems})
    return rows


def paired(base_peaks, head_peaks):
    """The median of the paired head/base ratios, interleaved rep to rep.

    The per-rung attribution a regression needs: a head slower than the base on the same
    host in the same session is this tree's cost, and a head as fast as its base means
    the number lands with the tree it is built on.
    """
    ratios = [h / b for b, h in zip(base_peaks, head_peaks) if b and h]
    if not ratios:
        return None
    ratios.sort()
    mid = len(ratios) // 2
    median = ratios[mid] if len(ratios) % 2 else (ratios[mid - 1] + ratios[mid]) / 2.0
    return {"value": round(median, 4), "reps": len(ratios),
            "range": [round(ratios[0], 4), round(ratios[-1], 4)]}


def judge(rows, floor, cls, tolerance=TOLERANCE, against=None, ratio_tolerance=RATIO_TOLERANCE):
    """The verdict on one session. Pure: a record, a class and rows in, a verdict out.

    A rung is priced only when it measured: a refusal is data, and a refuted rung cannot
    be compared with a floor taken on a tree that compiled. A rung with no floor on this
    class is `undecided` -- the session measured it and has nothing to compare it with --
    which is a skip with a name, never a pass.
    """
    floor = floor or {}
    classes = floor.get("classes") or {}
    key = class_key(cls)
    recorded = (classes.get(key) or {}).get("rungs") or {}
    # A class this record has never seen can still be judged, if any class recorded this
    # rung's time against rustc's: that quotient is the reading the host class cancels
    # out of, and it is what a shared fleet needs. The class's own milliseconds are
    # preferred when they exist, because they are the tighter reading of the two.
    ratio_recorded = {}
    for entry in classes.values():
        for rung, row in (entry.get("rungs") or {}).items():
            if row.get("ratio") is not None:
                ratio_recorded.setdefault(rung, row["ratio"])
    verdicts, problems, undecided = [], [], []
    for row in rows:
        name = row["input"]
        row["floor_ms"] = (recorded.get(name) or {}).get("ms")
        row["spread_pct"] = round((row["spread_ms"] / row["median_ms"]) * 100.0, 1) \
            if row.get("median_ms") else 0.0
        row["band_pct"] = round((tolerance - 1.0) * 100.0, 1)
        if row["status"] != "measured":
            row["verdict"] = "unmeasured"
            problems.append("%s: no timed rep -- %s" % (name, "; ".join(row["problems"]) or "nothing ran"))
            verdicts.append(row)
            continue
        if row["floor_ms"] is None and name in ratio_recorded and row.get("ratio"):
            # The class-independent reading: this tree's wall over rustc's on the same
            # rung, against the same quotient recorded on another class.
            row["floor_ratio"] = ratio_recorded[name]
            row["ratio_delta_pct"] = round((row["ratio"] / row["floor_ratio"] - 1.0) * 100.0, 1)
            row["band_pct"] = round((ratio_tolerance - 1.0) * 100.0, 1)
            row["band"] = "ratio between host classes"
            if row["ratio"] > row["floor_ratio"] * ratio_tolerance:
                row["verdict"] = "failed"
                problems.append(
                    "%s: **%.3fx of rustc** against a recorded **%.3fx** (%+.1f%%, the band "
                    "between host classes is %.1f%%). The wall belongs to a host class, so this "
                    "is judged against the compiler on the same rung in the same session; %s "
                    "measures %.0f ms here."
                    % (name, row["ratio"], row["floor_ratio"], row["ratio_delta_pct"],
                       row["band_pct"], "%s" % key, row["median_ms"]))
            else:
                row["verdict"] = "passed"
            verdicts.append(row)
            continue
        if row["floor_ms"] is None:
            row["verdict"] = "undecided"
            undecided.append("%s: no floor recorded for `%s`, and no class recorded this "
                             "rung's time against rustc's, so there is nothing to compare it "
                             "with" % (name, key))
            verdicts.append(row)
            continue
        limit = row["floor_ms"] * tolerance
        row["limit_ms"] = round(limit, 1)
        row["delta_pct"] = round((row["median_ms"] / row["floor_ms"] - 1.0) * 100.0, 1)
        pair = (against or {}).get(name)
        if pair:
            row["against"] = pair
        if row["median_ms"] > limit:
            row["verdict"] = "failed"
            row["band"] = "this host class"
            problems.append(
                "%s: **%.0f ms** against a recorded **%.0f ms** floor (%+.1f%%, the band on "
                "this class is %.1f%%). A compile that got slower than the tree it is measured "
                "against, on this host class%s."
                % (name, row["median_ms"], row["floor_ms"], row["delta_pct"], row["band_pct"],
                   ("; against its own base this session read %.2fx over %d paired reps"
                    % (pair["value"], pair["reps"])) if pair else ""))
        elif row["spread_pct"] > row["band_pct"]:
            row["verdict"] = "undecided"
            undecided.append(
                "%s: this session's own spread is %.1f%% of its median and the band is %.1f%%, "
                "so it cannot resolve a regression of the size it is set to catch"
                % (name, row["spread_pct"], row["band_pct"]))
        else:
            row["verdict"] = "passed"
        verdicts.append(row)
    return {"ok": not problems and not undecided, "rows": verdicts, "problems": problems,
            "undecided": undecided, "class": cls, "class_key": key,
            "tolerance": tolerance}


def write_floor(payload, measured_rows, cls, raise_allowed, why, path=None, md5_sum=None):
    """Re-record the floors this session measured, refusing a quiet widening.

    A faster tree lowers the floor without ceremony -- that is the ratchet tightening.
    A slower one raises it, and that is a decision: the record keeps the evidence next to
    the number so a reader can see what paid for it.
    """
    classes = payload.setdefault("classes", {})
    entry = classes.setdefault(class_key(cls), {"cpu": cls["cpu"], "kernel": cls["kernel"],
                                                "rungs": {}})
    written, refused = [], []
    for row in measured_rows:
        if row["status"] != "measured":
            continue
        # A floor taken from a session that cannot resolve the band is a lock on noise:
        # the next run inherits a number this one never settled on. The rung is reported
        # as not recorded rather than stored, and the run's caller sees why.
        spread_pct = round((row["spread_ms"] / row["median_ms"]) * 100.0, 1) \
            if row.get("median_ms") else 0.0
        if spread_pct > round((TOLERANCE - 1.0) * 100.0, 1):
            refused.append("%s: this session's spread is %.1f%% against a %.1f%% band, so it "
                           "cannot resolve a regression the ratchet is set to catch and the "
                           "number is not one a later run could be judged against"
                           % (row["input"], spread_pct, round((TOLERANCE - 1.0) * 100.0, 1)))
            continue
        old = (entry["rungs"].get(row["input"]) or {}).get("ms")
        if old is not None and row["median_ms"] > old and not raise_allowed:
            raise SystemExit(
                "wall_time: %s reads %.0f ms against a recorded %.0f ms; a ratchet may not be "
                "widened without a reason. Re-run with `--raise --why <sentence>` if the "
                "slower compile is paid for." % (row["input"], row["median_ms"], old))
        entry["rungs"][row["input"]] = {
            "ms": round(row["median_ms"], 1),
            "spread_ms": round(row["spread_ms"], 1),
            # Against rustc on the same rung, in the same session: the reading another
            # host class can be judged by, and the one this file ratchets where no
            # milliseconds were recorded for the class it is running on.
            "ratio": row.get("ratio"),
            "reference_ms": (round(row["reference_median_ms"], 1)
                             if row.get("reference_median_ms") else None),
            "reps": row["reps"],
            "measured_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "binary_md5": md5_sum,
            "why": why or "recorded from this session",
        }
        written.append(row["input"])
    out = path or os.path.join(ROOT, FLOOR)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w") as f:
        json.dump(payload, f, indent=2, sort_keys=True)
        f.write("\n")
    return written, refused


def main(argv=None):
    ap = argparse.ArgumentParser(description="Fail when a compile is slower than the recorded floor.")
    ap.add_argument("--bustc", required=False,
                    default=os.path.join(ROOT, "compiler", "target", "release", "bustc"))
    ap.add_argument("--rungs", default=",".join(RUNGS),
                    help="comma-separated rung names (default: %s)" % ",".join(RUNGS))
    # Two reps resolve nothing: a median of two is the midpoint of one gap. Three is the
    # smallest count that can say which of its own readings is the odd one, and the 100k
    # rung at ~13 s makes ten of them a 130 s lane.
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--warmup", type=int, default=1)
    ap.add_argument("--timeout", type=int, default=1800)
    ap.add_argument("--reference", default="rustc",
                    help="the compiler each rung is also timed against (default: rustc), so "
                         "the floor survives a host class it was not recorded on; empty to skip")
    ap.add_argument("--against", help="a base bustc to pair against, interleaved, for attribution")
    ap.add_argument("--floor", default=FLOOR, help="the recorded floors (default: %s)" % FLOOR)
    ap.add_argument("--write", action="store_true", help="re-record the measured rungs")
    ap.add_argument("--as-writer", action="store_true",
                    help="required with --write: the writer's door")
    ap.add_argument("--raise", dest="allow_raise", action="store_true",
                    help="allow --write to raise a floor")
    ap.add_argument("--why", help="what paid for a raised floor; required with --raise")
    ap.add_argument("--work", default=os.path.join(ROOT, "memory", "wall"),
                    help="where the reps' artifacts and the generator's crate live")
    ap.add_argument("--text", action="store_true")
    args = ap.parse_args(argv)

    import head_to_head as h2h

    compiler = os.path.abspath(args.bustc)
    if not os.path.exists(compiler):
        print(json.dumps({"error": "no compiler at %s" % compiler}))
        return 4
    if args.write and not args.as_writer:
        print(json.dumps({"error": "--write refuses to run without --as-writer"}))
        return 2
    if args.allow_raise and not (args.why or "").strip():
        print(json.dumps({"error": "--raise needs --why: a widened ratchet is a decision"}))
        return 2

    wanted = [r for r in args.rungs.split(",") if r]
    entries = []
    for name in wanted:
        kind, _, label = name.partition(":")
        if kind == "tier":
            entries.extend(h2h.tier_inputs([label]))
        elif kind == "bin":
            entries.extend(h2h.bin_inputs([os.path.join(ROOT, "bench", label, "main.rs")]))
        else:
            print(json.dumps({"error": "unknown rung %s: expected tier:<n> or bin:<name>" % name}))
            return 2

    cls = host_class()
    payload_floor = load_floor(args.floor)

    from harness.core import host as host_mod
    before = host_mod.noise()
    # A wall is the one reading a busy host moves in the direction that looks like a
    # regression. The crew's rule is absolute: no number above a 1-minute load of 2.0,
    # and `noise()` is where this harness states it. The run says that instead of
    # measuring, because a lane that reports the box's queue as the tree's fault is the
    # instrument blaming the wrong actor.
    load1 = (before.get("load") or {}).get("load1") or 0.0
    if load1 > LOAD_LIMIT:
        payload = {"error": "the host is too busy for a wall: 1-minute load %.2f is over the "
                            "%.1f this lane refuses a millisecond above" % (load1, LOAD_LIMIT),
                   "host": {"class": cls, "noise": before},
                   "bustc": {"path": compiler, "md5": md5(compiler)}}
        print(json.dumps(payload) if not args.text else
              "not measured: %s" % payload["error"])
        return 6
    os.makedirs(args.work, exist_ok=True)
    reference = shutil.which(args.reference) if args.reference else None
    if args.reference and not reference:
        print(json.dumps({"error": "no reference compiler named %r on PATH" % args.reference}))
        return 4
    rows = measure(entries, compiler, args.reps, args.warmup, args.work, args.timeout,
                   reference=reference)
    after = host_mod.noise()

    against = {}
    if args.against:
        base = os.path.abspath(args.against)
        for entry in entries:
            out = os.path.join(args.work, entry["name"].replace(":", "-") + ".base.rlib")
            base_ms, head_ms = [], []
            for index in range(args.reps):
                order = [(base, base_ms), (compiler, head_ms)]
                if index % 2:
                    order.reverse()
                for exe, into in order:
                    rec = one_rep(exe, entry, out, args.timeout)
                    if rec["ms"] is not None and rec["exit"] == 0:
                        into.append(rec["ms"])
            pair = paired(base_ms, head_ms)
            if pair:
                against[entry["name"]] = pair

    verdict = judge(rows, payload_floor, cls, against=against)
    payload = {"bustc": {"path": compiler, "md5": md5(compiler)},
               "host": {"class": cls, "noise_before": before, "noise_after": after},
               "basis": ("median wall, ms, of %d timed reps after %d warmup, one argv, `-o` into "
                         "the session's own directory, no /proc sampling of the target; and the "
                         "median of this tree's wall over the reference's on the same rung, "
                         "interleaved rep to rep, which is the reading a host class cancels out of"
                         % (args.reps, args.warmup)),
               "tolerance": TOLERANCE,
               "rows": verdict["rows"], "ok": verdict["ok"],
               "problems": verdict["problems"], "undecided": verdict["undecided"]}

    if args.write:
        payload_floor = payload_floor or {"schema": 1, "rungs_known": list(RUNGS)}
        written, refused = write_floor(payload_floor, rows, cls, args.allow_raise, args.why,
                                       args.floor, payload["bustc"]["md5"])
        payload["written"] = written
        payload["not_recorded"] = refused
        payload["ok"] = True

    if args.text:
        print("class: %s" % class_key(cls))
        print("binary: %s (md5 %s)" % (compiler, payload["bustc"]["md5"]))
        for row in verdict["rows"]:
            if row["status"] != "measured":
                print("%-12s unmeasured: %s" % (row["input"], "; ".join(row["problems"])))
                continue
            print("%-12s %8.1f ms  floor %s  %+6.1f%%  spread %4.1f%%  ratio %s  %s"
                  % (row["input"], row["median_ms"],
                     "—" if row["floor_ms"] is None else "%.1f" % row["floor_ms"],
                     row.get("delta_pct") or 0.0, row["spread_pct"],
                     "—" if row.get("ratio") is None else "%.3fx" % row["ratio"],
                     row["verdict"]))
        for problem in verdict["problems"]:
            print("problem: %s" % problem)
        for line in verdict["undecided"]:
            print("not decision-grade: %s" % line)
        for line in payload.get("not_recorded") or []:
            print("not recorded: %s" % line)
        print("%s: %d of %d rungs within their floor"
              % ("ok" if payload["ok"] else "FAILED",
                 sum(1 for r in verdict["rows"] if r["verdict"] == "passed"),
                 len(verdict["rows"])))
    else:
        print(json.dumps(payload, indent=2))

    if args.write:
        return 0
    if verdict["problems"]:
        return 2
    if verdict["undecided"]:
        return 5
    return 0


if __name__ == "__main__":
    sys.exit(main())
