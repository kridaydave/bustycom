#!/usr/bin/env python3
"""Wait for the host to be quiet enough that the bar sweep can be judged.

`scripts/check_bar.py` refuses a row whose host read `busy` before its sweep started
(exit 6), and the `memory` lane has spent a 46-minute re-run on that refusal when its own
predecessor steps were the load: the base-tree `cargo build --release` it makes for the
paired reading, and the sweeps above it. The measurements were never in doubt -- the lane
produced no verdict at all.

The threshold this waits for is not a number typed here. It is
`harness.core.host.noise()`'s, the same call `head_to_head.py` records as `noise.before`
and the exact dict `check_bar.py` reads to decide whether a ratio can be claimed at all.
Polling a second, differently-chosen load would be a gate written twice, and the two
would eventually disagree.

  ./scripts/settle_host.py                       # one JSON object; exit 8 if it never settles
  ./scripts/settle_host.py --cap-seconds 240 --interval 10 --text
  ./scripts/settle_host.py --summary "$GITHUB_STEP_SUMMARY"

Exit 0 once the host reads `quiet`, 8 when the cap is reached with the host still busy.
8 is the gate's own code for "the host was too busy for a bar reading" in `check_bar.py`,
and it means the same thing here, one step earlier: nothing was measured, and the honest
answer is a re-run on a quiet host rather than a reading of this one.
"""

import argparse
import json
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)

from harness.core import host  # noqa: E402

BUSY_EXIT = 8


def probe():
    """The gate's own reading of the host, unchanged and unwrapped."""
    return host.noise()


def _reading(noise):
    """The four numbers a reader needs from one `host.noise()` dict."""
    load = noise.get("load") or {}
    return {"level": noise.get("level"), "claimable": noise.get("claimable"),
            "load1": load.get("load1"), "load5": load.get("load5"),
            "threads": load.get("threads"), "normalized": load.get("normalized"),
            "threshold": noise.get("threshold"), "flags": noise.get("flags") or []}


def wait_for_quiet(read=probe, cap_seconds=300.0, interval=10.0,
                   sleep=time.sleep, clock=time.monotonic):
    """Poll `read()` until it says `quiet`, or until `cap_seconds` have gone.

    Quiet is the gate's own predicate -- `level == "quiet"` and a claimable difference --
    because `check_bar.py` asks both of the same dict. The first reading is taken before
    any sleep, so a host that is already quiet costs one sample and no wall.
    """
    started = clock()
    readings = []
    while True:
        now = read()
        readings.append(_reading(now))
        quiet = now.get("level") == "quiet" and now.get("claimable") is not False
        waited = round(clock() - started, 1)
        if quiet:
            return {"ok": True, "settled": True, "waited_s": waited,
                    "attempts": len(readings), "observed": readings[0],
                    "proceeded": readings[-1], "readings": readings,
                    "load_bar": _load_bar(readings[0])}
        if waited >= cap_seconds:
            return {"ok": False, "settled": False, "waited_s": waited,
                    "attempts": len(readings), "observed": readings[0],
                    "proceeded": None, "readings": readings,
                    "load_bar": _load_bar(readings[0]),
                    "cap_seconds": cap_seconds,
                    "error": busy_sentence(readings, cap_seconds)}
        sleep(min(interval, max(0.0, cap_seconds - waited)))


def _load_bar(reading):
    """The 1-minute load the gate stops calling busy at, from its own threshold.

    `noise()` calls a host busy when `load1 / threads > threshold`, so the load it is
    quiet at is `threshold * threads` -- 2.0 on a 4-thread runner. Printed rather than
    polled: the poll is the dict, this is the number a reader can compare against a log.
    """
    threshold, threads = reading.get("threshold"), reading.get("threads")
    if threshold is None or not threads:
        return None
    return round(threshold * threads, 2)


def _where(reading):
    return ("load %s on %s threads (%sx)" % (reading.get("load1"), reading.get("threads"),
                                             reading.get("normalized")))


def _load_of(reading):
    return "%s on %s threads (%sx)" % (reading.get("load1"), reading.get("threads"),
                                       reading.get("normalized"))


def busy_sentence(readings, cap_seconds):
    """Why a lane that waited did not get a verdict, in the words that keep it honest."""
    first, last = readings[0], readings[-1]
    return ("the host was busy: the 1-minute load was %s when this lane reached the bar "
            "sweep and %s after waiting %g s in %d readings, and the gate calls a host quiet "
            "only at or under %s on %s threads (load1/threads <= %g, from "
            "`harness.core.host.noise`, the dict `check_bar.py` itself reads). Nothing was "
            "measured and no ratio was judged, so this is not a memory regression and the "
            "peaks the lane would have taken are not in doubt. Something outside this job is "
            "loading the runner: re-run this lane on a quiet host, and if a re-run lands here "
            "again take the row elsewhere rather than reading this one."
            % (_load_of(first), _load_of(last), cap_seconds, len(readings),
               _load_bar(first), first.get("threads"), first.get("threshold") or 0.5))


def summary_markdown(result):
    """The block the job summary carries, so the row's host is readable without a log."""
    first = result["observed"]
    lines = ["### Host settle, immediately before the bar sweep", ""]
    lines.append("- first reading: `%s` at %s" % (first.get("level"), _where(first)))
    if result["settled"]:
        last = result["proceeded"]
        lines.append("- waited %g s in %d readings" % (result["waited_s"], result["attempts"]))
        lines.append("- proceeded at `%s`, %s" % (last.get("level"), _where(last)))
    else:
        lines.append("- **never settled**: waited %g s in %d readings and the load stayed above "
                     "the gate's bar" % (result["waited_s"], result["attempts"]))
        last = result["readings"][-1]
        lines.append("- last reading: `%s` at %s" % (last.get("level"), _where(last)))
    bar = result.get("load_bar")
    if bar is not None:
        lines.append("- the gate's own threshold: `harness.core.host.noise()` calls a host busy "
                     "above load1/threads of %g, so quiet is %s on %s threads -- the number "
                     "`check_bar.py` judges, not a second one"
                     % (first.get("threshold") or 0.5, bar, first.get("threads")))
    flags = [f for f in (first.get("flags") or []) if "load" not in f]
    if flags:
        lines.append("- other host flags, unchanged by this wait: %s" % "; ".join(flags))
    return "\n".join(lines) + "\n"


def main(argv=None):
    ap = argparse.ArgumentParser(description="Wait until the host is quiet enough to judge a bar ratio.")
    ap.add_argument("--cap-seconds", type=float, default=300.0,
                    help="how long to wait before failing (default: 300)")
    ap.add_argument("--interval", type=float, default=10.0,
                    help="seconds between readings (default: 10)")
    ap.add_argument("--summary", help="append the reading to this file, e.g. $GITHUB_STEP_SUMMARY")
    ap.add_argument("--text", action="store_true", help="human output instead of one JSON object")
    args = ap.parse_args(argv)

    result = wait_for_quiet(cap_seconds=args.cap_seconds, interval=args.interval)
    if args.summary:
        try:
            with open(args.summary, "a") as f:
                f.write(summary_markdown(result))
        except OSError as e:
            print("could not write %s: %s" % (args.summary, e), file=sys.stderr)

    if args.text:
        print(summary_markdown(result), end="")
        if not result["settled"]:
            print("settle_host: %s" % result["error"])
    else:
        print(json.dumps(result, sort_keys=True))
    return 0 if result["settled"] else BUSY_EXIT


if __name__ == "__main__":
    sys.exit(main())
