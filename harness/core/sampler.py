"""A 10 ms whole-tree VmRSS sampler, and the GAP it reports.

M2 measured that at the 100k tier 57-60% of the peak (>=601 MB of 1117.7 MB) is
not reached by any `-Ztime-passes` row, and that `ru_maxrss` from `wait4` is a
per-process high-water that cannot see a child at all. This module is the
instrument that closes both holes: every 10 ms it sums `VmRSS` over the root
process and every descendant, and it keeps the peak, the process that held it,
and when.

Three numbers come out, and they are not the same number:

  tree_peak_kb     the whole-tree sampled peak, at 10 ms resolution
  process_peak_kb  `ru_maxrss`, the exact kernel high-water for one process
  outside_kb       tree_peak_kb - process_peak_kb: memory held outside the
                   measured process, which `ru_maxrss` cannot report
  gap_kb           tree_peak_kb - accounted_kb: the part of the peak no counter
                   this run has reaches, which at 100k is the 57-60% M2 named

A sample is a `u32` of kB, so a tree under 1 MB still counts as sampled; only a
sampler that never got a reading reports zero, and `samples` says which it was.
"""

import os
import re
import threading
import time

_RSS = re.compile(r"^VmRSS:\s+(\d+) kB", re.MULTILINE)
_PSS = re.compile(r"^Pss:\s+(\d+) kB", re.MULTILINE)

DEFAULT_INTERVAL_S = 0.010


def children(pid: int) -> list:
    try:
        with open(f"/proc/{pid}/task/{pid}/children") as f:
            return [int(word) for word in f.read().split()]
    except (OSError, ValueError):
        return []


def _vm_kb(pid: int, pattern: re.Pattern, name: str) -> int:
    try:
        with open(f"/proc/{pid}/{name}") as f:
            found = pattern.search(f.read())
        return int(found.group(1)) if found else 0
    except OSError:
        return 0


def rss_kb(pid: int) -> int:
    return _vm_kb(pid, _RSS, "status")


def pss_kb(pid: int) -> int:
    # smaps_rollup exists since Linux 4.14; an unreadable or absent file is zero,
    # which the caller reports as "not sampled" rather than a false 0.
    return _vm_kb(pid, _PSS, "smaps_rollup")


def tree(root_pid: int) -> tuple:
    """(summed VmRSS kB, summed Pss kB) over root_pid and every descendant."""
    rss, pss, seen, stack = 0, 0, set(), [root_pid]
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        rss += rss_kb(pid)
        pss += pss_kb(pid)
        stack.extend(children(pid))
    return rss, pss


def tree_rss_kb(root_pid: int) -> int:
    return tree(root_pid)[0]


def tree_pss_kb(root_pid: int) -> int:
    return tree(root_pid)[1]


def gap(tree_peak_kb: int, process_peak_kb: int, accounted_kb: int = None) -> dict:
    """The GAP, kept as its own arithmetic so no two readings are confused.

    `accounted_kb` is the highest number the run's own instrument reaches — the
    top `-Ztime-passes` row, or a store's byte counters. Without it the GAP is
    what the per-process figure cannot see, which is still not zero.
    """
    out = {
        "tree_peak_kb": tree_peak_kb,
        "process_peak_kb": process_peak_kb,
        "outside_kb": max(0, (tree_peak_kb or 0) - (process_peak_kb or 0)),
    }
    if accounted_kb is None:
        out["gap_kb"] = out["outside_kb"]
    else:
        out["accounted_kb"] = accounted_kb
        out["gap_kb"] = max(0, (tree_peak_kb or 0) - accounted_kb)
    out["gap_mb"] = round(out["gap_kb"] / 1024, 3)
    return out


class TreeSampler(threading.Thread):
    """Sample the whole tree every `interval_s` until `stop` is set."""

    daemon = True

    def __init__(self, pid: int, interval_s: float = DEFAULT_INTERVAL_S, keep: int = 0):
        super().__init__()
        self.pid = pid
        self.interval_s = interval_s
        self.keep = keep
        self.peak = 0
        self.peak_pid = pid
        self.peak_at_s = 0.0
        self.peak_pss = 0
        self.pss_seen = False
        self.samples = 0
        self.series = []
        self.stop = threading.Event()
        # `_started` belongs to threading.Thread; this clock is ours.
        self._t0 = time.perf_counter()

    def run(self):
        while not self.stop.is_set():
            rss, pss = tree(self.pid)
            at = time.perf_counter() - self._t0
            self.samples += 1
            if rss > self.peak:
                self.peak = rss
                self.peak_at_s = round(at, 4)
                self.peak_pid = self._heaviest(self.pid)
            if pss:
                self.pss_seen = True
            self.peak_pss = max(self.peak_pss, pss)
            if self.keep and len(self.series) < self.keep:
                self.series.append((round(at, 4), rss, pss))
            self.stop.wait(self.interval_s)

    def _heaviest(self, root_pid: int) -> int:
        """The pid inside the tree holding the most, so a peak names its owner."""
        best, heaviest, seen, stack = 0, root_pid, set(), [root_pid]
        while stack:
            pid = stack.pop()
            if pid in seen:
                continue
            seen.add(pid)
            here = rss_kb(pid)
            if here > best:
                best, heaviest = here, pid
            stack.extend(children(pid))
        return heaviest

    def write_series(self, path: str) -> None:
        with open(path, "w") as f:
            f.write("t_s,tree_rss_kb,tree_pss_kb\n")
            for at, rss, pss in self.series:
                f.write(f"{at},{rss},{pss}\n")
