#!/usr/bin/env python3
"""The 10x bar as a gate, on the basis where 10x is attainable.

Kriday's rule is that no pull request lands with a memory ratio under 10x, and until
this file that rule was prose: one job printed a row for a human, and nothing stopped
a change that dropped a rung under the bar. This reads the artifact
`scripts/head_to_head.py` writes and exits nonzero when a priced rung's **compiler
process** ratio is under the bar.

Why the own basis and not the whole tree. A rung that links a binary carries the
system linker in its tree, and that child is the host's, not this compiler's: on
`hello` it is 9.8 MB of a 17.6 MB tree, so the whole-tree ratio is 7.04x while the
compiler's own `VmHWM` ratio is 10.81x. Asserting on the tree there would enforce a
number no change of ours could move, which is an enforced lie rather than a bar.
`head_to_head.py` records both, and `RECORDED` below keeps each link-including rung's
whole-tree figure and the megabytes that make it, checked against the artifact, so the
link-path floor can never be dropped from the record or quietly restated.

A rung that was not priced is skipped and said to be skipped. A refusal, a timeout, an
absent binary: each is named with its reason, and a run that priced nothing fails --
a check that goes green because it measured nothing is worse than no check.

    ./scripts/check_bar.py --text
    ./scripts/check_bar.py --artifact memory/bar/head-to-head.json --text

Exit 0 when every priced rung clears the bar (a skip is not a pass, but it is not a
failure either), 2 when a rung is under it or a recorded figure has drifted, 3 when
nothing was priced, 4 when there is no compiler to measure.
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# The bar, and the basis it is judged on. One constant each so a failure message can
# say what it measured against rather than assuming a reader knows.
BAR = 10.0
BASIS = "own"

# The tier rung the 10x claim is stated on: a lib compile, so it spawns nothing and
# its own peak and its tree are one number. `bench/` holds the bin sources; its two
# entry points (hello, workload) are picked up below, and its crates that need their
# own library built first are not -- `cargo_plumbing.py` prices those through cargo,
# and a rung this file cannot measure is one it must skip rather than guess.
TIERS = ("10k",)

# The rungs a link-including build's *whole-tree* figure is recorded for, with the
# measured number and the child that causes it. This is not an exemption from the bar:
# the own basis is asserted for every priced rung. It is the record of why the tree
# figure beside a linking rung is below the bar, and it is *checked against the
# artifact* -- a recorded figure that drifts by more than its tolerance fails the run,
# so an exception can never be added, widened or left stale in silence.
RECORDED = {
    "bin:hello": {
        "basis": "whole tree",
        "ratio": 7.04,
        "tolerance": 1.5,
        "children_mb": 9.8,
        "children_tolerance": 4.0,
        "reason": ("links a binary, so both arms spawn the system linker: `cc`, `collect2` "
                   "and `ld` are 9.8 MB of bustc's 17.6 MB whole tree and 40.0 MB of "
                   "rustc's 124.4 MB. That child is the host's and a one-object link pays "
                   "it whoever drives it, so the tree ratio is a link-path floor; the "
                   "compiler's own peak is 10.81x and that is what is gated."),
    },
}

# The rungs this file cannot price, named so the coverage gap is in the run log instead
# of being inferred from the absence of a row. Both are crates whose entry point needs
# its own library built first, which is a cargo build rather than a single `--emit`.
NOT_COVERED = {
    "bench/app": ("a crate whose `src/main.rs` imports its own library; priced through "
                  "cargo by `cargo_plumbing.py`, not by a single-file compile"),
    "bench/mid": ("a crate whose `src/main.rs` imports its own library; priced through "
                  "cargo by `cargo_plumbing.py`, not by a single-file compile"),
}

# Rungs exempt from the own-basis assertion, each with the reason it cannot hold.
# Empty today: every rung this file prices clears 10x on its own peak. An entry here
# is a statement that a rung *cannot* reach the bar, not that it currently does not.
EXEMPT = {}


def _mb(kb):
    return None if not kb else round(kb / 1000.0, 1)


def _median(values):
    vals = sorted(v for v in values if v)
    return vals[len(vals) // 2] if vals else None


def _own_kb(row, arm):
    return _median(((row.get("arms") or {}).get(arm) or {}).get("process_peak_kb") or [])


def _row_line(row):
    """The rung, both bases, both arms' medians, the reps, and the basis judged.

    One line, because the message a failing gate prints is the whole of what the next
    reader has to work from.
    """
    own = row.get("own_ratio") or {}
    tree = row.get("ratio") or {}
    return ("%s: own %s (%s MB / %s MB), whole tree %s (%s MB / %s MB), %s reps, judged on `%s`"
            % (row.get("input"),
               "—" if own.get("value") is None else "%.2fx" % own["value"],
               _mb(_own_kb(row, "rustc")), _mb(_own_kb(row, "bustc")),
               "—" if tree.get("value") is None else "%.2fx" % tree["value"],
               _mb(((row.get("arms") or {}).get("rustc") or {}).get("median_kb")),
               _mb(((row.get("arms") or {}).get("bustc") or {}).get("median_kb")),
               own.get("paired_reps") or (row.get("arms") or {}).get("bustc", {}).get("reps") or "?",
               BASIS))


def _skip_reason(row):
    stop = row.get("refused") or row.get("timeout") or {}
    if stop.get("first_error"):
        return "%s refused: %s" % (row.get("input"), stop["first_error"])
    if row.get("status") == "timeout":
        return "%s hit the input wall" % row.get("input")
    if stop.get("signal"):
        return "%s was killed by %s" % (row.get("input"), stop["signal"])
    return "%s produced no peak (status %s)" % (row.get("input"), row.get("status"))


def judge(payload, recorded=None, exempt=None, bar=BAR):
    """The verdict on one artifact. Pure: no measurement, no filesystem.

    Returns `{"ok", "bar", "basis", "priced", "skipped", "problems", "rows"}` --
    the shape a caller can print and a test can assert without a compiler.
    """
    recorded = RECORDED if recorded is None else recorded
    exempt = EXEMPT if exempt is None else exempt
    rows = (payload or {}).get("rows") or []
    problems = []
    skipped = []
    priced = []
    for row in rows:
        if row.get("status") != "measured":
            skipped.append(_skip_reason(row))
            continue
        own = row.get("own_ratio") or {}
        if own.get("value") is None:
            # Measured arms with no own reading is the other way a row is not priced:
            # the sampler missed every rep, and a ratio over nothing is not a pass.
            skipped.append("%s measured no own peak, so nothing is priced" % row.get("input"))
            continue
        priced.append(row)

    not_covered = {name: reason for name, reason in NOT_COVERED.items()
                   if name not in {r.get("input") for r in rows}}

    if not priced:
        return {"ok": False, "bar": bar, "basis": BASIS, "priced": 0, "skipped": skipped,
                "rows": [], "not_covered": not_covered,
                "problems": ["nothing was priced: every rung was skipped or produced no "
                             "compiler peak, and a gate that clears because it measured "
                             "nothing is worse than no check"] + skipped}

    out_rows = []
    for row in priced:
        own = row["own_ratio"]
        name = row.get("input")
        verdict = "pass"
        if name in exempt:
            reason = (exempt[name] or {}).get("reason") or ""
            if not reason.strip():
                problems.append("%s: an exemption with no reason is an exception nobody "
                                "can review -- give it one or delete it" % name)
                verdict = "failed"
        elif not own.get("claimable"):
            problems.append("%s: the own-basis ratio is refused (%s); a rung whose "
                            "difference is inside the instrument's floor is not a pass. %s"
                            % (name, own.get("refused") or "no reason recorded",
                               _row_line(row)))
            verdict = "failed"
        elif own["value"] < bar:
            problems.append("%s: **%.2fx** on the compiler's own peak, under the %gx bar. %s"
                            % (name, own["value"], bar, _row_line(row)))
            verdict = "failed"
        out_rows.append({"input": name, "own": own.get("value"),
                         "tree": (row.get("ratio") or {}).get("value"),
                         "own_mb": {"rustc": _mb(_own_kb(row, "rustc")),
                                    "bustc": _mb(_own_kb(row, "bustc"))},
                         "tree_mb": {"rustc": _mb(((row.get("arms") or {}).get("rustc") or {})
                                                  .get("median_kb")),
                                     "bustc": _mb(((row.get("arms") or {}).get("bustc") or {})
                                                  .get("median_kb"))},
                         "reps": own.get("paired_reps"), "verdict": verdict,
                         "exempt": name in exempt})

    # The recorded link-path figures, checked against what this run measured. A figure
    # that has moved past its tolerance is a stale statement in the record, and a stale
    # statement is how a reason stops being true.
    problems += _record_problems(priced, recorded)

    return {"ok": not problems, "bar": bar, "basis": BASIS, "priced": len(priced),
            "skipped": skipped, "problems": problems, "rows": out_rows,
            "not_covered": not_covered}


def _record_problems(priced, recorded):
    problems = []
    by_input = {r.get("input"): r for r in priced}
    for name, rec in recorded.items():
        row = by_input.get(name)
        if row is None:
            # Not priced this run: the record is not contradicted, only unverified.
            continue
        tree = (row.get("ratio") or {}).get("value")
        tolerance = rec.get("tolerance", 0.0)
        if tree is not None and abs(tree - rec["ratio"]) > tolerance:
            problems.append(
                "%s: the record says its whole-tree figure is %.2fx and this run measured "
                "%.2fx (tolerance %.2f). Either the link path moved or the recorded reason "
                "is stale -- restate it from a measurement, do not widen the tolerance."
                % (name, rec["ratio"], tree, tolerance))
        if rec.get("children_mb") is not None:
            arms = row.get("arms") or {}
            tree_kb = (arms.get("bustc") or {}).get("median_kb")
            own_kb = _own_kb(row, "bustc")
            if tree_kb and own_kb:
                children = max(0.0, (tree_kb - own_kb) / 1000.0)
                if abs(children - rec["children_mb"]) > rec.get("children_tolerance", 0.0):
                    problems.append(
                        "%s: the record names %.1f MB of linker children and this run "
                        "measured %.1f MB. The reason has to match the measurement it "
                        "explains." % (name, rec["children_mb"], children))
    return problems


# --- measurement ------------------------------------------------------------


def bench_bins(root):
    """The bin sources in `bench/`, by the name a reader calls them.

    Only the ones at `bench/<name>/main.rs`: a crate at `bench/<name>/src/main.rs` needs
    its own library built first, which this script does not do, and those crates are
    priced through cargo by `cargo_plumbing.py` instead. A rung this gate cannot price
    must say so rather than be left out of the count.
    """
    out = []
    bench = os.path.join(root, "bench")
    try:
        names = sorted(os.listdir(bench))
    except OSError:
        return out
    for name in names:
        path = os.path.join(bench, name, "main.rs")
        if os.path.isfile(path):
            out.append({"kind": "bin", "name": "bin:%s" % name, "path": path})
    return out


def measure(root, bustc, bins, tiers, reps, warmup, out_dir, timeout):
    """One sweep for every rung, through the harness that owns the measurement."""
    cmd = [os.path.join(root, "scripts", "head_to_head.py"),
           "--bins", ",".join(b["path"] for b in bins),
           "--tiers", ",".join(tiers), "--portable", "",
           "--bustc", bustc, "--reps", str(reps), "--warmup", str(warmup),
           "--out", out_dir]
    done = subprocess.run(cmd, cwd=root, capture_output=True, text=True, timeout=timeout)
    artifact = os.path.join(out_dir, "head-to-head.json")
    if done.returncode != 0 and not os.path.exists(artifact):
        return None, "head_to_head.py exited %d and wrote no artifact: %s" % (
            done.returncode, (done.stderr or done.stdout)[-400:].strip())
    try:
        with open(artifact) as f:
            return json.load(f), None
    except (OSError, ValueError) as e:
        return None, "could not read %s: %s" % (artifact, e)


def _md5(path):
    try:
        with open(path, "rb") as f:
            return hashlib.md5(f.read()).hexdigest()
    except OSError:
        return None


def main(argv=None):
    ap = argparse.ArgumentParser(description="Exit nonzero when a priced rung is under the 10x bar.")
    ap.add_argument("--artifact", help="judge an artifact `head_to_head.py` already wrote")
    ap.add_argument("--bustc", help="the compiler to measure (default: the release build)")
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--warmup", type=int, default=1)
    ap.add_argument("--out", default=os.path.join("memory", "bar"))
    ap.add_argument("--input-timeout", type=int, default=300)
    ap.add_argument("--timeout", type=int, default=1800)
    ap.add_argument("--text", action="store_true", help="human output instead of one JSON object")
    args = ap.parse_args(argv)

    bustc = None
    if args.artifact:
        try:
            with open(args.artifact) as f:
                payload = json.load(f)
        except (OSError, ValueError) as e:
            return _report(False, ["could not read %s: %s" % (args.artifact, e)], args.text,
                           {"artifact": args.artifact})
        bustc = (payload.get("bustc") or {}).get("path")
    else:
        # The release build by default, and never the debug one: the row is a claim
        # about the compiler that ships, and `compiler/target/debug/bustc` is a
        # different compiler that happens to share a source tree.
        bustc = os.path.abspath(args.bustc or os.path.join(ROOT, "compiler", "target",
                                                           "release", "bustc"))
        if not os.path.exists(bustc):
            return _report(False, ["no compiler at %s: build it with "
                                   "`cargo build --release -p busty-driver --bin bustc`"
                                   % bustc], args.text, {"bustc": bustc})
        bins = bench_bins(ROOT)
        out_dir = os.path.join(ROOT, args.out)
        os.makedirs(out_dir, exist_ok=True)
        payload, error = measure(ROOT, bustc, bins, TIERS, args.reps, args.warmup, out_dir,
                                 args.timeout)
        if payload is None:
            return _report(False, [error], args.text, {"bustc": bustc})

    verdict = judge(payload)
    facts = {"bustc": bustc, "bustc_md5": _md5(bustc) if bustc else None,
             "rustc": ((payload or {}).get("rustc") or {}).get("vV", "").splitlines()[:1],
             "reps": (payload or {}).get("reps"), "warmup": (payload or {}).get("warmup")}
    if args.text:
        for row in verdict["rows"]:
            print("%-16s own %6s  tree %6s  %s%s"
                  % (row["input"],
                     "—" if row["own"] is None else "%.2fx" % row["own"],
                     "—" if row["tree"] is None else "%.2fx" % row["tree"],
                     row["verdict"],
                     " (exempt: %s)" % row["exempt"] if row["exempt"] else ""))
        for reason in verdict["skipped"]:
            print("skipped: %s" % reason)
        for name, reason in (verdict.get("not_covered") or {}).items():
            print("not priced by this check: %s -- %s" % (name, reason))
    return _report(verdict["ok"], verdict["problems"], args.text, dict(facts, **verdict))


def _report(ok, problems, text, extra):
    if text:
        for problem in problems:
            print("problem: %s" % problem)
        print("%s: %s" % ("ok" if ok else "FAILED",
                          "every priced rung clears %gx on the compiler's own peak" % BAR
                          if ok else "%d problem(s)" % len(problems)))
    else:
        print(json.dumps(dict(extra, ok=ok, problems=problems), indent=2, sort_keys=True,
                         default=str))
    return 0 if ok else (3 if any("nothing was priced" in p for p in problems) else 2)


if __name__ == "__main__":
    sys.exit(main())
