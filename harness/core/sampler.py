"""A whole-tree VmRSS sampler at 10 ms, and the GAP it reports.

M2 measured that at the 100k tier 57-60% of the peak (>=601 MB of 1117.7 MB) is
not reached by any `-Ztime-passes` row, and that `ru_maxrss` from `wait4` is a
per-process high-water that cannot see a child at all. This module is the
instrument that closes both holes: it sums `VmRSS` over the root process and
every descendant, and it keeps the peak, the process that held it, and when.

Eager polling matters more than the interval. A 6 ms `rustc --version` exits
inside a single 20 ms window, so the sampler reads every 1 ms for the first
20 ms and every 10 ms afterwards: a process too short for the slow cadence gets
a few readings, and one too short for both says so, because `tree_pss_kb` is
null rather than a fabricated zero and `pss_samples` counts what was read.
`tree_samples` counts the readings that saw the tree alive at all, and
`pss_supported` records whether this host exposes `Pss`; both let the gate tell a
process too short to poll from a kernel that cannot report Pss. `pss_denied`
counts live processes that refused the read itself (dumpability or ownership),
so a target that hides its Pss is a broken measurement, never a short process.

Four numbers come out, and they are not the same number:

  tree_peak_kb     the whole-tree sampled peak, at 10 ms resolution
  process_peak_kb  `ru_maxrss`, the exact kernel high-water for one process
  outside_kb       tree_peak_kb - process_peak_kb: memory held outside the
                   measured process, which `ru_maxrss` cannot report
  gap_kb           tree_peak_kb - accounted_kb: the part of the peak no counter
                   this run has reaches, which at 100k M2 priced at 57-60%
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


def _pss_read(pid: int) -> tuple:
    """(Pss kB, failure) for one process.

    failure is "" when the read succeeded, "gone" when the process vanished
    before it (a process too short to observe), "denied" when the kernel
    refused the read for a live process (dumpability or ownership), or
    "empty" for a transient read with no Pss line, such as a process mid-exec.
    Only "denied" is a target refusing measurement; the others are a process
    the poller could not catch in time, which the gate treats as unmeasured.
    """
    try:
        with open(f"/proc/{pid}/smaps_rollup") as f:
            text = f.read()
    except FileNotFoundError:
        return 0, "gone"
    except PermissionError:
        return 0, "denied"
    except OSError:
        return 0, "empty"
    found = _PSS.search(text)
    return (int(found.group(1)) if found else 0), ("" if found else "empty")


def pss_kb(pid: int) -> int:
    # smaps_rollup exists since Linux 4.14; an unreadable or absent file is
    # zero, which the caller reports as "not sampled" rather than a false 0.
    return _pss_read(pid)[0]


def _tree_walk(root_pid: int, rss=None, pss=None) -> tuple:
    """(summed VmRSS kB, summed Pss kB, Pss read failures) over the tree.

    The two readers are injected, never looked up here: a caller that owns a
    row's units also owns its reader, so patching the reader where the row is
    read is patching the one the sampler calls.
    """
    read_rss = rss or rss_kb
    read_pss = pss or _pss_read
    rss, pss, seen, stack, failures = 0, 0, set(), [root_pid], {}
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        rss += read_rss(pid)
        value, why = read_pss(pid)
        pss += value
        if why:
            failures[why] = failures.get(why, 0) + 1
        stack.extend(children(pid))
    return rss, pss, failures


def tree(root_pid: int, rss=None, pss=None) -> tuple:
    """(summed VmRSS kB, summed Pss kB) over root_pid and every descendant."""
    rss, pss, _ = _tree_walk(root_pid, rss, pss)
    return rss, pss


def tree_rss_kb(root_pid: int) -> int:
    return tree(root_pid)[0]


def tree_pss_kb(root_pid: int) -> int:
    return tree(root_pid)[1]


def gap(tree_peak_kb: int, process_peak_kb: int, accounted_kb: int = None) -> dict:
    """The GAP, kept as its own arithmetic so no two readings are confused.

    `accounted_kb` is the highest number the run's own instrument reaches — the
    top `-Ztime-passes` row, or a store's byte counters — in kB, the project's
    unit. Without it the GAP is what the per-process figure cannot see, which is
    still not zero.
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
    """Sample the whole tree eagerly, then every `interval_s`, until stopped."""

    daemon = True

    # A 6 ms `rustc --version` exits inside one slow interval. A 1 ms cadence for
    # the first 20 ms gets a short process a few readings; the slow cadence takes
    # over after that, and it is 10 ms because that is the resolution M2 asked for.
    FAST_INTERVAL_S = 0.001
    FAST_WINDOW_S = 0.020

    def __init__(self, pid: int, interval_s: float = DEFAULT_INTERVAL_S, keep: int = 0,
                 rss=None, pss=None):
        super().__init__()
        self.pid = pid
        self.rss = rss or rss_kb
        self.pss = pss or _pss_read
        self.interval_s = interval_s
        self.keep = keep
        self.peak = 0
        self.peak_pid = pid
        self.peak_at_s = 0.0
        self.peak_pss = 0
        # A tree smaller than a page of PSS is still a real peak; only "never
        # sampled" is reported, so a tiny process does not look unmeasured.
        self.pss_seen = False
        # How many readings actually carried a Pss, so a run the poller missed is
        # evidence instead of a zero that impersonates a measurement.
        self.pss_samples = 0
        # How many readings saw the tree alive at all. A row with zero of these
        # finished inside one poll interval; a row with samples but no Pss was
        # seen and the kernel still reported nothing, which is a read failure.
        self.tree_samples = 0
        # How many live processes refused the Pss read itself (dumpability or
        # ownership). That is a broken measurement and must not be excused as a
        # process too short to poll; a transient empty read is not a denial.
        self.pss_denied = 0
        self.series = []
        self.stop = threading.Event()
        # `_started` belongs to threading.Thread; this clock is ours.
        self._t0 = time.perf_counter()

    def run(self):
        while not self.stop.is_set():
            rss, pss, failures = _tree_walk(self.pid, self.rss, self.pss)
            at = time.perf_counter() - self._t0
            if rss:
                self.tree_samples += 1
                # Only a permission denial is a target refusing measurement; a
                # vanished or mid-exec child reports "gone" or "empty" and is the
                # short-process case the exemption exists for.
                self.pss_denied += failures.get("denied", 0)
            if rss > self.peak:
                self.peak = rss
                self.peak_at_s = round(at, 4)
                self.peak_pid = self._heaviest(self.pid)
            if pss:
                self.pss_seen = True
                self.pss_samples += 1
            self.peak_pss = max(self.peak_pss, pss)
            if self.keep and len(self.series) < self.keep:
                self.series.append((round(at, 4), rss, pss))
            fast = at < self.FAST_WINDOW_S
            self.stop.wait(self.FAST_INTERVAL_S if fast else self.interval_s)

    def _heaviest(self, root_pid: int) -> int:
        """The pid inside the tree holding the most, so a peak names its owner."""
        best, heaviest, seen, stack = 0, root_pid, set(), [root_pid]
        while stack:
            pid = stack.pop()
            if pid in seen:
                continue
            seen.add(pid)
            here = self.rss(pid)
            if here > best:
                best, heaviest = here, pid
            stack.extend(children(pid))
        return heaviest

    def write_series(self, path: str) -> None:
        with open(path, "w") as f:
            f.write("t_s,tree_rss_kb,tree_pss_kb\n")
            for at, rss, pss in self.series:
                f.write(f"{at},{rss},{pss}\n")
