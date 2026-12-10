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
_HWM = re.compile(r"^VmHWM:\s+(\d+) kB", re.MULTILINE)

DEFAULT_INTERVAL_S = 0.010
# One process's own high-water mark. `VmHWM` is monotone, so the *value* does not
# depend on the cadence — a single reading at exit is the peak — which is why
# this can afford the tree sampler's interval and cost ~0.1% of a core on a lane
# that also times the run. The cadence buys two things: `peak_at_s`, and a
# reading the kernel may lower under reclaim (a peak is not permanent).
HWM_INTERVAL_S = 0.010


def children(pid: int) -> list:
    """Every child of `pid`, whichever thread forked it.

    `task/<tid>/children` lists only the children that thread forked, so the main
    thread's file misses a child spawned from a worker thread (bustc's `llc`, cargo's
    rustc). Each thread's file is read and the union returned, with no repeats.
    """
    try:
        tids = os.listdir(f"/proc/{pid}/task")
    except OSError:
        return []
    found = set()
    for tid in tids:
        try:
            with open(f"/proc/{pid}/task/{tid}/children") as f:
                found.update(int(word) for word in f.read().split())
        except (OSError, ValueError):
            continue
    return sorted(found)


def _vm_kb(pid: int, pattern: re.Pattern, name: str) -> int:
    try:
        with open(f"/proc/{pid}/{name}") as f:
            found = pattern.search(f.read())
        return int(found.group(1)) if found else 0
    except OSError:
        return 0


def rss_kb(pid: int) -> int:
    return _vm_kb(pid, _RSS, "status")


def hwm_kb(pid: int) -> int:
    """One process's own `VmHWM`, or 0 when it cannot be read.

    This is the kernel's post-`exec` high-water mark for *that* process. It is
    not `ru_maxrss`: that figure is initialised at `fork` to the caller's
    resident set and `exec` does not clear it, so a small child of a large
    harness reads the harness's size.
    """
    return _vm_kb(pid, _HWM, "status")


def exe_link(pid: int) -> str:
    try:
        return os.readlink(f"/proc/{pid}/exe")
    except OSError:
        return ""


def _same_program(link: str, expect: str) -> bool:
    if not link or not expect:
        return False
    link = link.removesuffix(" (deleted)")
    return link == expect or os.path.basename(link) == os.path.basename(expect)


def argv0(pid: int) -> str:
    """The first word of a process's cmdline, or "" when it cannot be read.

    `fork` gives the child the parent's memory *and* the parent's argv, so this
    is the parent's program until `execvpe` replaces it — which is the fact the
    exec gate needs when the child is the same binary as the harness.
    """
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as f:
            text = f.read(4096)
    except OSError:
        return ""
    return text.split(b"\0", 1)[0].decode("utf-8", "replace")


class HwmSampler(threading.Thread):
    """One process's own `VmHWM`, read until stopped, never in the fork->exec window.

    A reading taken between `fork` and `exec` reports the *parent's* address
    space, because that is what the child has until it execs: `/bin/true`
    forked from a 214 MB harness reads 210 MB that way, and a 24 MB compile
    launched from a 55 MB harness read 54 MB at t=0 until this gate existed.
    So nothing is counted until `/proc/<pid>/exe` names the program that was
    launched — `expect` when the caller could resolve it, otherwise any program
    other than the parent's own.

    `samples` counts the readings taken after the gate opened. Zero of them
    means the answer is null, not zero: a process that exited before the gate
    opened was not measured.
    """

    daemon = True

    def __init__(self, pid: int, expect: str = None, argv0_expected: str = None,
                 interval_s: float = HWM_INTERVAL_S, read=None):
        super().__init__()
        self.pid = pid
        self.expect = expect
        self.argv0_expected = argv0_expected
        self.interval_s = interval_s
        self.read = read or hwm_kb
        self.peak = 0
        self.peak_at_s = 0.0
        self.samples = 0
        self.opened = False
        self.opened_at = 0.0
        self.stop = threading.Event()
        self._t0 = time.perf_counter()
        self._parent_exe = exe_link(os.getpid())

    def _opened(self) -> bool:
        link = exe_link(self.pid)
        if not link:
            return False
        # A program that is not the harness's own means `exec` happened: the
        # child still shows the parent's exe until then. An `sh -c` that bash
        # optimises into an `exec` of its last command lands here too, which is
        # why this is not compared against the name we launched.
        if not _same_program(link, self._parent_exe):
            return True
        if _same_program(link, self.expect):
            # Same binary as the harness (a compiler invoked from a test that
            # links the same compiler): the argv is what changes at exec.
            return not self.argv0_expected or argv0(self.pid) == self.argv0_expected
        return False

    # A reading taken in the first fraction of a millisecond after the gate opens
    # is a process the loader has not finished mapping yet — `/bin/true` reads
    # 12 kB there against a real 1.7 MB — and `VmHWM` is monotone, so such a
    # reading is a floor that looks like a peak. Nothing is counted until the
    # program has had this long to start.
    SETTLE_S = 0.0005

    def sample(self) -> None:
        """Take one reading if the gate is open. Safe to call from the owner."""
        if not self.opened:
            self.opened = self._opened()
            if self.opened:
                self.opened_at = time.perf_counter()
        if not self.opened:
            return
        if time.perf_counter() - self.opened_at < self.SETTLE_S:
            return
        value = self.read(self.pid)
        if value:
            self.samples += 1
            at = round(time.perf_counter() - self._t0, 4)
            if value > self.peak:
                self.peak = value
                self.peak_at_s = at

    # A 1 ms cadence for the first 20 ms, like the tree sampler: a 1-3 ms
    # `/bin/true` is inside one 10 ms interval, and the window is the only chance
    # to read it at all.
    FAST_INTERVAL_S = 0.001
    FAST_WINDOW_S = 0.020

    def run(self):
        while not self.stop.is_set():
            self.sample()
            at = time.perf_counter() - self._t0
            self.stop.wait(self.FAST_INTERVAL_S if at < self.FAST_WINDOW_S else self.interval_s)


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
